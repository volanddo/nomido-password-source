use std::sync::Arc;

use tokio::sync::mpsc;

use crate::{CONFIG, db::DbPool, nomidocloud::hub::mode};

pub mod chunking;
pub mod hub_ws;
pub mod ice_servers;
pub mod peer;
pub mod proxy;

#[cfg(test)]
mod e2e_tests;
#[cfg(test)]
mod ice_servers_tests;

/// Spawns the background hub WebRTC tunnel loop when hub mode allows it and
/// `HUB_TUNNEL_ENABLED` is `true`.
pub fn spawn_tunnel_if_enabled(pool: DbPool, rocket_port: u16, shutdown: rocket::Shutdown) {
    if !mode::tunnel_active() {
        return;
    }

    let ws_url = CONFIG.hub_ws_url();
    let hub_url = CONFIG.hub_url();
    let api_key = CONFIG.hub_api_key();
    let (signaling_tx, signaling_rx) = mpsc::channel(256);
    let proxy = Arc::new(proxy::TunnelProxy::for_rocket_port(rocket_port, &CONFIG.domain_path()));
    let mut manager =
        peer::TunnelPeerManager::new(proxy, signaling_tx, Vec::new()).with_max_peers(peer::MAX_CONCURRENT_PEERS);
    match ice_servers::HubIceServerProvider::new(&hub_url, api_key.clone()) {
        Ok(provider) => {
            manager = manager.with_ice_provider(Arc::new(provider));
        }
        Err(err) => {
            warn!("Failed to initialize hub ICE server provider ({err}); tunnel will run without hub ICE servers");
        }
    }
    let peer_manager = Arc::new(manager);

    info!(
        "Starting Nomidocloud hub WebRTC tunnel toward {}",
        hub_ws::build_ws_url(&ws_url)
    );
    tokio::spawn(hub_ws::run_hub_ws_loop(
        ws_url,
        api_key,
        peer_manager,
        signaling_rx,
        shutdown,
        Some(pool),
    ));
}
