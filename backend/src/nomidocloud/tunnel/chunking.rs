//! Wire structs, signaling messages, and 16 KiB / 12 KiB UTF-8 chunking for
//! the Nomidocloud hub WebRTC tunnel (`TUNNEL_PROTOCOL.md` §§4, 6).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const WEBRTC_CHUNK_THRESHOLD_BYTES: usize = 16 * 1024;
pub const WEBRTC_CHUNK_PAYLOAD_BYTES: usize = 12 * 1024;
#[cfg_attr(not(test), allow(dead_code))]
pub const WEBRTC_MAX_CHUNKS: u32 = 8192;
pub const WEBRTC_CHUNK_TYPE: &str = "chunk";

fn generate_request_id() -> String {
    Uuid::new_v4().to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WebRtcRequest {
    #[serde(default = "generate_request_id")]
    pub id: String,
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_base64: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WebRtcResponse {
    pub id: String,
    pub status: u16,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base64_data: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl WebRtcResponse {
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub fn ok_json(
        id: impl Into<String>,
        status: u16,
        headers: HashMap<String, String>,
        body: serde_json::Value,
    ) -> Self {
        Self {
            id: id.into(),
            status,
            headers,
            body: Some(body),
            base64_data: None,
            error: None,
        }
    }

    #[must_use]
    pub fn binary(
        id: impl Into<String>,
        status: u16,
        headers: HashMap<String, String>,
        base64_data: String,
    ) -> Self {
        Self {
            id: id.into(),
            status,
            headers,
            body: None,
            base64_data: Some(base64_data),
            error: None,
        }
    }

    #[must_use]
    pub fn error(id: impl Into<String>, status: u16, message: impl Into<String>) -> Self {
        let msg = message.into();
        Self {
            id: id.into(),
            status,
            headers: HashMap::from([("content-type".to_owned(), "application/json".to_owned())]),
            body: Some(serde_json::json!({ "error": msg })),
            base64_data: None,
            error: Some(msg),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WebRtcChunkFrame {
    #[serde(rename = "type")]
    pub frame_type: String,
    pub id: String,
    pub seq: u32,
    pub total: u32,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HubSignalingMessage {
    Registered {
        username: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        product: Option<String>,
    },
    Connected {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        username: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_id: Option<Uuid>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        product: Option<String>,
    },
    ClientConnected {
        client_id: Uuid,
    },
    ClientDisconnected {
        client_id: Uuid,
    },
    NasDisconnected,
    Offer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_id: Option<Uuid>,
        sdp: String,
        #[serde(default)]
        is_guest_share: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        share_token: Option<String>,
    },
    Answer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_id: Option<Uuid>,
        sdp: String,
    },
    Candidate {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_id: Option<Uuid>,
        candidate: serde_json::Value,
    },
    Error {
        message: String,
    },
    SessionRevoked {
        message: String,
    },
    RevokeMember {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        user_id: Option<String>,
        email: String,
    },
    Ping,
    Pong,
}

/// Frames a serialized `WebRtcResponse` JSON string for data-channel transmission.
/// Payloads `<= 16384` bytes are returned as a single unchunked JSON frame;
/// larger payloads are split along UTF-8 boundaries into `<= 12288`-byte chunks.
#[must_use]
pub fn frame_response_json(id: &str, response_json: &str) -> Vec<String> {
    if response_json.len() <= WEBRTC_CHUNK_THRESHOLD_BYTES {
        return vec![response_json.to_owned()];
    }

    let mut slices = Vec::new();
    let mut start = 0;
    while start < response_json.len() {
        let mut end = (start + WEBRTC_CHUNK_PAYLOAD_BYTES).min(response_json.len());
        while end > start && !response_json.is_char_boundary(end) {
            end -= 1;
        }
        if end == start {
            break;
        }
        slices.push(&response_json[start..end]);
        start = end;
    }

    let total = u32::try_from(slices.len()).unwrap_or(u32::MAX);
    slices
        .into_iter()
        .enumerate()
        .map(|(seq, data)| {
            let frame = WebRtcChunkFrame {
                frame_type: WEBRTC_CHUNK_TYPE.to_owned(),
                id: id.to_owned(),
                seq: u32::try_from(seq).unwrap_or(u32::MAX),
                total,
                data: data.to_owned(),
            };
            serde_json::to_string(&frame).unwrap_or_default()
        })
        .collect()
}

/// Reassembles either a single non-chunked `WebRtcResponse` frame or a set of
/// `WebRtcChunkFrame` messages into a `WebRtcResponse`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn reassemble_frames(frames: &[String]) -> Result<WebRtcResponse, String> {
    if frames.is_empty() {
        return Err("cannot reassemble empty frame list".to_owned());
    }

    if frames.len() == 1
        && serde_json::from_str::<WebRtcChunkFrame>(&frames[0]).is_err()
        && let Ok(resp) = serde_json::from_str::<WebRtcResponse>(&frames[0])
    {
        return Ok(resp);
    }

    let mut expected_id: Option<String> = None;
    let mut expected_total: Option<u32> = None;
    let mut parts: Vec<Option<String>> = Vec::new();

    for raw in frames {
        let chunk: WebRtcChunkFrame =
            serde_json::from_str(raw).map_err(|e| format!("invalid chunk frame: {e}"))?;

        if chunk.frame_type != WEBRTC_CHUNK_TYPE {
            return Err(format!("unexpected chunk frame type: {}", chunk.frame_type));
        }
        if chunk.total < 2 || chunk.total > WEBRTC_MAX_CHUNKS {
            return Err(format!(
                "invalid chunk total {}: must be between 2 and {WEBRTC_MAX_CHUNKS}",
                chunk.total
            ));
        }
        if chunk.seq >= chunk.total {
            return Err(format!(
                "chunk sequence {} out of bounds for total {}",
                chunk.seq, chunk.total
            ));
        }

        match (&expected_id, expected_total) {
            (None, None) => {
                let total_usize = usize::try_from(chunk.total)
                    .map_err(|_| "chunk total overflows platform usize".to_owned())?;
                expected_id = Some(chunk.id);
                expected_total = Some(chunk.total);
                parts = vec![None; total_usize];
            }
            (Some(id), Some(total)) => {
                if chunk.id != *id {
                    return Err(format!("mismatched chunk id: expected {id}, got {}", chunk.id));
                }
                if chunk.total != total {
                    return Err(format!("mismatched chunk total: expected {total}, got {}", chunk.total));
                }
            }
            _ => unreachable!(),
        }

        let seq_usize = usize::try_from(chunk.seq)
            .map_err(|_| "chunk seq overflows platform usize".to_owned())?;
        if parts[seq_usize].is_some() {
            return Err(format!("duplicate chunk sequence {}", chunk.seq));
        }
        parts[seq_usize] = Some(chunk.data);
    }

    let mut assembled = String::new();
    for (idx, part) in parts.into_iter().enumerate() {
        let slice = part.ok_or_else(|| format!("missing chunk sequence {idx}"))?;
        assembled.push_str(&slice);
    }

    serde_json::from_str::<WebRtcResponse>(&assembled)
        .map_err(|e| format!("invalid reassembled response json: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_chunk_json(frame_type: &str, id: &str, seq: u32, total: u32, data: &str) -> String {
        serde_json::to_string(&WebRtcChunkFrame {
            frame_type: frame_type.to_owned(),
            id: id.to_owned(),
            seq,
            total,
            data: data.to_owned(),
        })
        .unwrap()
    }

    #[test]
    fn chunk_splits_at_16k_and_reassembles_utf8() {
        // Exactly at threshold (<= 16384 bytes) stays a single frame
        let small = WebRtcResponse::ok_json(
            "req-small",
            200,
            HashMap::new(),
            serde_json::json!({ "text": "a".repeat(16000) }),
        );
        let small_json = serde_json::to_string(&small).unwrap();
        assert!(small_json.len() <= WEBRTC_CHUNK_THRESHOLD_BYTES);
        let small_frames = frame_response_json(&small.id, &small_json);
        assert_eq!(small_frames.len(), 1);
        assert_eq!(small_frames[0], small_json);
        assert_eq!(reassemble_frames(&small_frames).unwrap(), small);

        // Exact 16384-byte payload stays a single frame
        let exact_header_overhead = serde_json::to_string(&WebRtcResponse::ok_json(
            "req-exact",
            200,
            HashMap::new(),
            serde_json::json!({ "text": "" }),
        ))
        .unwrap()
        .len();
        let pad_len = WEBRTC_CHUNK_THRESHOLD_BYTES - exact_header_overhead;
        let exact = WebRtcResponse::ok_json(
            "req-exact",
            200,
            HashMap::new(),
            serde_json::json!({ "text": "b".repeat(pad_len) }),
        );
        let exact_json = serde_json::to_string(&exact).unwrap();
        assert_eq!(exact_json.len(), WEBRTC_CHUNK_THRESHOLD_BYTES);
        assert_eq!(frame_response_json(&exact.id, &exact_json).len(), 1);

        // Multi-byte UTF-8 characters (> 16384 bytes) split along char boundaries <= 12288 bytes
        let utf8_payload = "é€🔑".repeat(4500);
        let large = WebRtcResponse::ok_json(
            "req-utf8",
            200,
            HashMap::from([("content-type".to_owned(), "application/json".to_owned())]),
            serde_json::json!({ "payload": utf8_payload }),
        );
        let large_json = serde_json::to_string(&large).unwrap();
        assert!(large_json.len() > WEBRTC_CHUNK_THRESHOLD_BYTES);

        let frames = frame_response_json(&large.id, &large_json);
        assert!(frames.len() >= 2);
        let expected_total = u32::try_from(frames.len()).unwrap();
        for (idx, raw) in frames.iter().enumerate() {
            let chunk: WebRtcChunkFrame = serde_json::from_str(raw).unwrap();
            assert_eq!(chunk.frame_type, WEBRTC_CHUNK_TYPE);
            assert_eq!(chunk.id, "req-utf8");
            assert_eq!(chunk.seq, u32::try_from(idx).unwrap());
            assert_eq!(chunk.total, expected_total);
            assert_ne!(chunk.data.len(), 0);
            assert!(chunk.data.len() <= WEBRTC_CHUNK_PAYLOAD_BYTES);
        }

        // Reassemble in order and out of order
        assert_eq!(reassemble_frames(&frames).unwrap(), large);
        let reversed: Vec<String> = frames.into_iter().rev().collect();
        assert_eq!(reassemble_frames(&reversed).unwrap(), large);

        // Binary response roundtrips cleanly
        let bin = WebRtcResponse::binary(
            "req-bin",
            200,
            HashMap::from([("content-type".to_owned(), "application/octet-stream".to_owned())]),
            "AQID".to_owned(),
        );
        let bin_frames = frame_response_json(&bin.id, &serde_json::to_string(&bin).unwrap());
        assert_eq!(reassemble_frames(&bin_frames).unwrap(), bin);
    }

    #[test]
    fn chunk_reassembly_enforces_8192_cap_and_sequence_bounds() {
        assert!(reassemble_frames(&[]).is_err());

        // Single chunk frame with total == 1 is rejected
        let single_chunk = vec![make_chunk_json("chunk", "r1", 0, 1, "{}")];
        assert!(reassemble_frames(&single_chunk).is_err());

        // Wrong frame type is rejected
        let wrong_type = vec![
            make_chunk_json("other", "r1", 0, 2, "{"),
            make_chunk_json("other", "r1", 1, 2, "}"),
        ];
        assert!(reassemble_frames(&wrong_type).is_err());

        // Exceeding WEBRTC_MAX_CHUNKS (8193) is rejected
        let over_cap = vec![
            make_chunk_json("chunk", "r1", 0, WEBRTC_MAX_CHUNKS + 1, "a"),
            make_chunk_json("chunk", "r1", 1, WEBRTC_MAX_CHUNKS + 1, "b"),
        ];
        assert!(reassemble_frames(&over_cap).is_err());

        // Sequence >= total is rejected
        let oob_seq = vec![
            make_chunk_json("chunk", "r1", 0, 2, "a"),
            make_chunk_json("chunk", "r1", 2, 2, "b"),
        ];
        assert!(reassemble_frames(&oob_seq).is_err());

        // Mismatched id is rejected
        let mismatch_id = vec![
            make_chunk_json("chunk", "r1", 0, 2, "a"),
            make_chunk_json("chunk", "r2", 1, 2, "b"),
        ];
        assert!(reassemble_frames(&mismatch_id).is_err());

        // Mismatched total is rejected
        let mismatch_total = vec![
            make_chunk_json("chunk", "r1", 0, 2, "a"),
            make_chunk_json("chunk", "r1", 1, 3, "b"),
        ];
        assert!(reassemble_frames(&mismatch_total).is_err());

        // Duplicate seq is rejected
        let dup_seq = vec![
            make_chunk_json("chunk", "r1", 0, 2, "a"),
            make_chunk_json("chunk", "r1", 0, 2, "b"),
        ];
        assert!(reassemble_frames(&dup_seq).is_err());

        // Missing seq is rejected
        let missing_seq = vec![
            make_chunk_json("chunk", "r1", 0, 3, "a"),
            make_chunk_json("chunk", "r1", 2, 3, "c"),
        ];
        assert!(reassemble_frames(&missing_seq).is_err());

        // Exact WEBRTC_MAX_CHUNKS (8192) succeeds when assembled JSON is valid
        let valid_resp = WebRtcResponse::error("r-max", 200, "ok");
        assert_eq!(
            valid_resp.headers.get("content-type").map(String::as_str),
            Some("application/json")
        );
        assert_eq!(valid_resp.body, Some(serde_json::json!({ "error": "ok" })));
        assert_eq!(valid_resp.error.as_deref(), Some("ok"));
        let valid_json = serde_json::to_string(&valid_resp).unwrap();
        let padded_json = format!("{valid_json}{}", " ".repeat(usize::try_from(WEBRTC_MAX_CHUNKS).unwrap() - valid_json.len()));
        let max_frames: Vec<String> = padded_json
            .as_bytes()
            .chunks(1)
            .enumerate()
            .map(|(seq, byte)| {
                make_chunk_json(
                    "chunk",
                    "r-max",
                    u32::try_from(seq).unwrap(),
                    WEBRTC_MAX_CHUNKS,
                    std::str::from_utf8(byte).unwrap(),
                )
            })
            .collect();
        assert_eq!(max_frames.len(), 8192);
        assert_eq!(reassemble_frames(&max_frames).unwrap(), valid_resp);
    }

    #[test]
    fn signaling_messages_roundtrip_with_product_dimension() {
        let client_id = Uuid::new_v4();
        let messages = vec![
            HubSignalingMessage::Registered {
                username: "nas-1".to_owned(),
                product: Some("password".to_owned()),
            },
            HubSignalingMessage::Connected {
                username: Some("nas-1".to_owned()),
                client_id: Some(client_id),
                target: Some("nas".to_owned()),
                product: Some("password".to_owned()),
            },
            HubSignalingMessage::ClientConnected { client_id },
            HubSignalingMessage::ClientDisconnected { client_id },
            HubSignalingMessage::NasDisconnected,
            HubSignalingMessage::Offer {
                client_id: Some(client_id),
                sdp: "v=0\r\n...".to_owned(),
                is_guest_share: false,
                share_token: None,
            },
            HubSignalingMessage::Offer {
                client_id: None,
                sdp: "v=0\r\nguest".to_owned(),
                is_guest_share: true,
                share_token: Some("tok-123".to_owned()),
            },
            HubSignalingMessage::Answer {
                client_id: Some(client_id),
                sdp: "v=0\r\nans".to_owned(),
            },
            HubSignalingMessage::Candidate {
                client_id: Some(client_id),
                candidate: serde_json::json!({ "candidate": "candidate:1 1 UDP 2122252543 127.0.0.1 12345 typ host" }),
            },
            HubSignalingMessage::Error {
                message: "boom".to_owned(),
            },
            HubSignalingMessage::SessionRevoked {
                message: "revoked".to_owned(),
            },
            HubSignalingMessage::RevokeMember {
                user_id: Some("hub-u-1".to_owned()),
                email: "alice@example.com".to_owned(),
            },
            HubSignalingMessage::Ping,
            HubSignalingMessage::Pong,
        ];

        for msg in &messages {
            let json = serde_json::to_string(msg).unwrap();
            let decoded: HubSignalingMessage = serde_json::from_str(&json).unwrap();
            assert_eq!(&decoded, msg);
        }

        let reg_json = serde_json::to_string(&messages[0]).unwrap();
        assert!(reg_json.contains(r#""type":"registered""#));
        assert!(reg_json.contains(r#""product":"password""#));

        assert_eq!(serde_json::to_string(&HubSignalingMessage::Ping).unwrap(), r#"{"type":"ping"}"#);
        assert_eq!(serde_json::to_string(&HubSignalingMessage::Pong).unwrap(), r#"{"type":"pong"}"#);

        // WebRtcRequest generates a UUID id if omitted
        let req: WebRtcRequest = serde_json::from_str(r#"{"method":"GET","path":"/alive"}"#).unwrap();
        assert!(Uuid::parse_str(&req.id).is_ok());
    }
}
