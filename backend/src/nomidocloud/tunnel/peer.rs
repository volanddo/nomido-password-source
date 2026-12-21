//! WebRTC peer connection manager and data-channel request dispatcher for the
//! Nomidocloud hub tunnel (`TUNNEL_PROTOCOL.md` §§4–6).

use std::{
    collections::HashMap,
    sync::{Arc, OnceLock, Weak},
};

use tokio::sync::{Mutex, RwLock, mpsc};
use uuid::Uuid;
use webrtc::{
    data_channel::{DataChannel, DataChannelEvent},
    peer_connection::{
        PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCConfigurationBuilder,
        RTCIceCandidateInit, RTCIceServer, RTCIceTransportPolicy, RTCPeerConnectionIceEvent,
        RTCPeerConnectionState, RTCSessionDescription,
    },
};

use super::{
    chunking::HubSignalingMessage,
    ice_servers::{HubIceServerProvider, IceServerConfig},
    proxy::TunnelProxy,
};

pub const MAX_CONCURRENT_PEERS: usize = 64;

pub struct TunnelPeerManager {
    peer_connections: Arc<RwLock<HashMap<Uuid, Arc<dyn PeerConnection>>>>,
    proxy: Arc<TunnelProxy>,
    signaling_tx: mpsc::Sender<HubSignalingMessage>,
    static_ice_servers: Vec<IceServerConfig>,
    ice_provider: Option<Arc<HubIceServerProvider>>,
    max_peers: usize,
    udp_addrs: Vec<String>,
}

impl TunnelPeerManager {
    #[must_use]
    pub fn new(
        proxy: Arc<TunnelProxy>,
        signaling_tx: mpsc::Sender<HubSignalingMessage>,
        static_ice_servers: Vec<IceServerConfig>,
    ) -> Self {
        Self {
            peer_connections: Arc::new(RwLock::new(HashMap::new())),
            proxy,
            signaling_tx,
            static_ice_servers,
            ice_provider: None,
            max_peers: MAX_CONCURRENT_PEERS,
            udp_addrs: vec!["0.0.0.0:0".to_owned()],
        }
    }

    #[must_use]
    pub fn with_ice_provider(mut self, provider: Arc<HubIceServerProvider>) -> Self {
        self.ice_provider = Some(provider);
        self
    }

    #[must_use]
    pub fn with_max_peers(mut self, max_peers: usize) -> Self {
        self.max_peers = max_peers;
        self
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_udp_addrs(mut self, udp_addrs: Vec<String>) -> Self {
        self.udp_addrs = udp_addrs;
        self
    }

    pub async fn current_ice_servers(&self) -> Vec<IceServerConfig> {
        match &self.ice_provider {
            Some(provider) => provider.ice_servers().await,
            None => self.static_ice_servers.clone(),
        }
    }

    pub async fn active_peer_count(&self) -> usize {
        self.peer_connections.read().await.len()
    }

    pub async fn handle_offer(&self, client_id: Uuid, sdp: String) -> Result<String, String> {
        self.handle_client_disconnected(client_id).await;

        if self.active_peer_count().await >= self.max_peers {
            return Err("MAX_PEERS_REACHED".to_owned());
        }

        let ice_servers: Vec<RTCIceServer> = self
            .current_ice_servers()
            .await
            .iter()
            .map(IceServerConfig::to_rtc)
            .collect();
        let config = RTCConfigurationBuilder::default()
            .with_ice_servers(ice_servers)
            .with_ice_transport_policy(RTCIceTransportPolicy::All)
            .build();
        let self_pc = Arc::new(OnceLock::new());
        let handler = Arc::new(TunnelPeerHandler {
            client_id,
            proxy: Arc::clone(&self.proxy),
            signaling_tx: self.signaling_tx.clone(),
            peer_connections: Arc::clone(&self.peer_connections),
            self_pc: Arc::clone(&self_pc),
        });

        let pc: Arc<dyn PeerConnection> = Arc::new(
            PeerConnectionBuilder::new()
                .with_configuration(config)
                .with_handler(handler)
                .with_udp_addrs(self.udp_addrs.clone())
                .build()
                .await
                .map_err(|err| format!("failed to build peer connection: {err}"))?,
        );

        drop(self_pc.set(Arc::downgrade(&pc)));

        {
            let mut peers = self.peer_connections.write().await;
            if peers.len() >= self.max_peers {
                drop(peers);
                drop(pc.close().await);
                return Err("MAX_PEERS_REACHED".to_owned());
            }
            peers.insert(client_id, Arc::clone(&pc));
        }

        match negotiate_answer(&pc, sdp).await {
            Ok(answer_sdp) => Ok(answer_sdp),
            Err(err) => {
                self.remove_if_same(client_id, &pc).await;
                drop(pc.close().await);
                Err(err)
            }
        }
    }

    pub async fn handle_candidate(&self, client_id: Uuid, candidate_val: serde_json::Value) -> Result<(), String> {
        let Some(init) = parse_ice_candidate(&candidate_val)? else {
            return Ok(());
        };
        let pc = self.peer_connections.read().await.get(&client_id).map(Arc::clone);
        let Some(pc) = pc else {
            return Err(format!("unknown peer {client_id}"));
        };
        pc.add_ice_candidate(init)
            .await
            .map_err(|err| format!("add_ice_candidate failed: {err}"))
    }

    pub async fn handle_client_disconnected(&self, client_id: Uuid) {
        let removed = self.peer_connections.write().await.remove(&client_id);
        if let Some(pc) = removed
            && let Err(err) = pc.close().await
        {
            debug!("Error closing peer connection for {client_id}: {err}");
        }
    }

    pub async fn close_all(&self) {
        let peers: Vec<(Uuid, Arc<dyn PeerConnection>)> = {
            let mut guard = self.peer_connections.write().await;
            guard.drain().collect()
        };
        for (client_id, pc) in peers {
            if let Err(err) = pc.close().await {
                debug!("Error closing peer connection for {client_id}: {err}");
            }
        }
    }

    async fn remove_if_same(&self, client_id: Uuid, target: &Arc<dyn PeerConnection>) {
        let mut peers = self.peer_connections.write().await;
        if peers.get(&client_id).is_some_and(|current| Arc::ptr_eq(current, target)) {
            peers.remove(&client_id);
        }
    }
}

async fn negotiate_answer(pc: &Arc<dyn PeerConnection>, sdp: String) -> Result<String, String> {
    let offer = RTCSessionDescription::offer(sdp).map_err(|err| format!("invalid offer SDP: {err}"))?;
    pc.set_remote_description(offer)
        .await
        .map_err(|err| format!("set_remote_description failed: {err}"))?;
    let answer = pc
        .create_answer(None)
        .await
        .map_err(|err| format!("create_answer failed: {err}"))?;
    let answer_sdp = answer.sdp.clone();
    pc.set_local_description(answer)
        .await
        .map_err(|err| format!("set_local_description failed: {err}"))?;
    Ok(answer_sdp)
}

pub(crate) fn parse_ice_candidate(val: &serde_json::Value) -> Result<Option<RTCIceCandidateInit>, String> {
    if val.is_null() {
        return Ok(None);
    }
    if let Some(raw_str) = val.as_str() {
        if raw_str.trim().is_empty() {
            return Ok(None);
        }
        return Ok(Some(RTCIceCandidateInit {
            candidate: raw_str.to_owned(),
            sdp_mid: Some(String::new()),
            sdp_mline_index: Some(0),
            username_fragment: None,
            url: None,
        }));
    }
    let Some(obj) = val.as_object() else {
        return Err("ICE candidate payload must be a JSON object or null".to_owned());
    };
    let candidate = match obj.get("candidate") {
        None | Some(serde_json::Value::Null) => "",
        Some(v) => v
            .as_str()
            .ok_or_else(|| "ICE candidate 'candidate' field must be a string".to_owned())?,
    };
    if candidate.trim().is_empty() {
        return Ok(None);
    }
    let sdp_mid = optional_string_field(obj, &["sdpMid", "sdp_mid"], "sdpMid")?;
    let sdp_mline_index = optional_u16_field(obj, &["sdpMLineIndex", "sdp_mline_index"], "sdpMLineIndex")?;
    let username_fragment = optional_string_field(obj, &["usernameFragment", "username_fragment"], "usernameFragment")?;
    let url = optional_string_field(obj, &["url"], "url")?;

    Ok(Some(RTCIceCandidateInit {
        candidate: candidate.to_owned(),
        sdp_mid,
        sdp_mline_index,
        username_fragment,
        url,
    }))
}

fn optional_string_field(
    obj: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
    label: &str,
) -> Result<Option<String>, String> {
    for key in keys {
        if let Some(val) = obj.get(*key) {
            if val.is_null() {
                return Ok(None);
            }
            let s = val
                .as_str()
                .ok_or_else(|| format!("ICE candidate '{label}' field must be a string"))?;
            return Ok(Some(s.to_owned()));
        }
    }
    Ok(None)
}

fn optional_u16_field(
    obj: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
    label: &str,
) -> Result<Option<u16>, String> {
    for key in keys {
        if let Some(val) = obj.get(*key) {
            if val.is_null() {
                return Ok(None);
            }
            let num = val
                .as_u64()
                .ok_or_else(|| format!("ICE candidate '{label}' field must be an integer"))?;
            let idx = u16::try_from(num).map_err(|_| format!("ICE candidate '{label}' out of u16 range"))?;
            return Ok(Some(idx));
        }
    }
    Ok(None)
}

struct TunnelPeerHandler {
    client_id: Uuid,
    proxy: Arc<TunnelProxy>,
    signaling_tx: mpsc::Sender<HubSignalingMessage>,
    peer_connections: Arc<RwLock<HashMap<Uuid, Arc<dyn PeerConnection>>>>,
    self_pc: Arc<OnceLock<Weak<dyn PeerConnection>>>,
}

#[rocket::async_trait]
impl PeerConnectionEventHandler for TunnelPeerHandler {
    async fn on_ice_candidate(&self, event: RTCPeerConnectionIceEvent) {
        let init = match event.candidate.to_json() {
            Ok(init) => init,
            Err(err) => {
                warn!("Failed converting local ICE candidate to JSON for {}: {err}", self.client_id);
                return;
            }
        };
        let candidate = match serde_json::to_value(&init) {
            Ok(val) => val,
            Err(err) => {
                warn!("Failed serializing local ICE candidate for {}: {err}", self.client_id);
                return;
            }
        };
        let msg = HubSignalingMessage::Candidate {
            client_id: Some(self.client_id),
            candidate,
        };
        if let Err(err) = self.signaling_tx.send(msg).await {
            debug!("Dropping local ICE candidate for {} because signaling channel closed: {err}", self.client_id);
        }
    }

    async fn on_connection_state_change(&self, state: RTCPeerConnectionState) {
        debug!("WebRTC peer {} connection state -> {state:?}", self.client_id);
        if matches!(state, RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed) {
            let maybe_self = self.self_pc.get().and_then(Weak::upgrade);
            if let Some(ref me) = maybe_self {
                let mut peers = self.peer_connections.write().await;
                if peers.get(&self.client_id).is_some_and(|cur| Arc::ptr_eq(cur, me)) {
                    peers.remove(&self.client_id);
                }
            }
            if state == RTCPeerConnectionState::Failed
                && let Some(me) = maybe_self
            {
                drop(me.close().await);
            }
        }
    }

    async fn on_data_channel(&self, data_channel: Arc<dyn DataChannel>) {
        let client_id = self.client_id;
        let proxy = Arc::clone(&self.proxy);
        tokio::spawn(async move {
            let label = data_channel.label().await.unwrap_or_else(|_| "<unknown>".to_owned());
            if data_channel.ordered().await == Ok(false) {
                warn!("Closing unordered data channel '{label}' for peer {client_id}");
                drop(data_channel.close().await);
                return;
            }

            let semaphore = TunnelProxy::max_in_flight_semaphore();
            let send_lock = Arc::new(Mutex::new(()));
            debug!("WebRTC data channel '{label}' opened for peer {client_id}");

            while let Some(event) = data_channel.poll().await {
                match event {
                    DataChannelEvent::OnMessage(msg) => {
                        let Ok(text) = String::from_utf8(msg.data.to_vec()) else {
                            warn!("Ignoring non-UTF8 message on data channel '{label}' for peer {client_id}");
                            continue;
                        };
                        let Ok(permit) = Arc::clone(&semaphore).acquire_owned().await else {
                            break;
                        };
                        let proxy = Arc::clone(&proxy);
                        let dc = Arc::clone(&data_channel);
                        let send_lock = Arc::clone(&send_lock);
                        tokio::spawn(async move {
                            let frames = proxy.handle_raw_message_frames(&text, client_id).await;
                            let guard = send_lock.lock().await;
                            for frame in frames {
                                if let Err(err) = dc.send_text(&frame).await {
                                    warn!("Failed sending tunnel frame to peer {client_id}: {err}");
                                    break;
                                }
                            }
                            drop(guard);
                            drop(permit);
                        });
                    }
                    DataChannelEvent::OnClose => {
                        debug!("WebRTC data channel '{label}' closed for peer {client_id}");
                        break;
                    }
                    DataChannelEvent::OnError => {
                        warn!("WebRTC data channel '{label}' error for peer {client_id}");
                    }
                    _ => {}
                }
            }
        });
    }
}
