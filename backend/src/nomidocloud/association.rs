use data_encoding::{BASE64, BASE64_NOPAD, BASE64URL, BASE64URL_NOPAD};
use serde_json::{Value, json};

pub const IOS_BUNDLE_ID: &str = "fr.volandd.nomidocloud.password";
const FORBIDDEN_APPLE_TEAM_IDS: &[&str] = &["LTZ2PFU5D6"];
const FORBIDDEN_ANDROID_HASHES: &[&str] = &["dUGFzUzf3pHNA0iVIgWguUrchkc"];

/// Validates an optional Apple Developer Team ID (`APPLE_TEAM_ID`).
pub fn validate_apple_team_id(raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if FORBIDDEN_APPLE_TEAM_IDS.contains(&trimmed) {
        return Err("`APPLE_TEAM_ID` cannot use a forbidden upstream Team ID".to_owned());
    }
    if trimmed.len() != 10
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return Err(
            "`APPLE_TEAM_ID` must be a 10-character uppercase alphanumeric Apple Developer Team ID"
                .to_owned(),
        );
    }
    Ok(())
}

/// Validates and normalizes an optional Android signing key SHA-256 hash (`ANDROID_APK_KEY_HASH`)
/// into unpadded URL-safe base64 (`BASE64URL_NOPAD`).
pub fn normalize_android_apk_key_hash(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let stripped = trimmed
        .strip_prefix("android:apk-key-hash:")
        .unwrap_or(trimmed)
        .trim();

    if FORBIDDEN_ANDROID_HASHES
        .iter()
        .any(|&forbidden| forbidden == raw || forbidden == trimmed || forbidden == stripped)
    {
        return Err(
            "`ANDROID_APK_KEY_HASH` cannot use a forbidden upstream signing key hash".to_owned(),
        );
    }

    if stripped.is_empty() {
        return Err(
            "`ANDROID_APK_KEY_HASH` must be a valid base64 or base64url encoded SHA-256 digest"
                .to_owned(),
        );
    }

    let bytes = [BASE64URL_NOPAD, BASE64URL, BASE64_NOPAD, BASE64]
        .into_iter()
        .find_map(|encoding| encoding.decode(stripped.as_bytes()).ok())
        .ok_or_else(|| {
            "`ANDROID_APK_KEY_HASH` must be a valid base64 or base64url encoded SHA-256 digest"
                .to_owned()
        })?;

    if bytes.len() != 32 {
        let len = bytes.len();
        return Err(format!(
            "`ANDROID_APK_KEY_HASH` must decode to 32 bytes (SHA-256), got {len} bytes"
        ));
    }

    Ok(Some(BASE64URL_NOPAD.encode(&bytes)))
}

/// Validates an optional Android signing key SHA-256 hash (`ANDROID_APK_KEY_HASH`).
pub fn validate_android_apk_key_hash(raw: &str) -> Result<(), String> {
    normalize_android_apk_key_hash(raw).map(|_| ())
}

/// Returns the Apple Universal Links / WebCredentials app identifiers for `team_id`.
#[must_use]
pub fn apple_app_ids(team_id: &str) -> Vec<String> {
    let id = team_id.trim();
    if id.is_empty() {
        Vec::new()
    } else {
        vec![format!("{id}.{IOS_BUNDLE_ID}"), format!("{id}.{IOS_BUNDLE_ID}.beta")]
    }
}

/// Builds the JSON payload for `/.well-known/apple-app-site-association`.
#[must_use]
pub fn apple_app_site_association_json(team_id: &str) -> Value {
    json!({
        "webcredentials": {
            "apps": apple_app_ids(team_id)
        }
    })
}

/// Builds the JSON payload for `/app-id.json`.
#[must_use]
pub fn fido_app_id_json(domain_origin: &str, android_apk_key_hash: &str) -> Value {
    let mut ids = vec![domain_origin.to_owned(), format!("ios:bundle-id:{IOS_BUNDLE_ID}")];
    if let Ok(Some(hash)) = normalize_android_apk_key_hash(android_apk_key_hash) {
        ids.push(format!("android:apk-key-hash:{hash}"));
    }

    json!({
        "trustedFacets": [
            {
                "version": { "major": 1, "minor": 0 },
                "ids": ids
            }
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_vault_defaults_false_and_association_routes_stay_mounted() {
        assert!(!crate::CONFIG.web_vault_enabled());
        assert_eq!(crate::CONFIG.apple_team_id(), "");
        assert_eq!(crate::CONFIG.android_apk_key_hash(), "");

        let routes = crate::api::web_routes();
        let has_path = |expected: &str| routes.iter().any(|route| route.uri.path() == expected);

        assert!(has_path("/app-id.json"));
        assert!(has_path("/.well-known/apple-app-site-association"));
        assert!(!has_path("/"));
        assert!(!has_path("/.well-known/assetlinks.json"));
    }

    #[test]
    fn association_payloads_render_empty_and_configured_ids() {
        let empty_aasa = apple_app_site_association_json("");
        assert_eq!(empty_aasa, json!({ "webcredentials": { "apps": [] } }));

        let configured_aasa = apple_app_site_association_json("A1B2C3D4E5");
        assert_eq!(
            configured_aasa,
            json!({
                "webcredentials": {
                    "apps": [
                        "A1B2C3D4E5.fr.volandd.nomidocloud.password",
                        "A1B2C3D4E5.fr.volandd.nomidocloud.password.beta"
                    ]
                }
            })
        );

        let empty_fido = fido_app_id_json("https://vault.example.test", "");
        assert_eq!(
            empty_fido,
            json!({
                "trustedFacets": [
                    {
                        "version": { "major": 1, "minor": 0 },
                        "ids": [
                            "https://vault.example.test",
                            "ios:bundle-id:fr.volandd.nomidocloud.password"
                        ]
                    }
                ]
            })
        );

        // 32 bytes with characters that exercise +, /, -, _, and padding across base64/base64url.
        let digest: [u8; 32] = [
            0xfb, 0xff, 0xbf, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa,
            0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x10,
            0x20, 0x30, 0x40, 0x50,
        ];
        let expected_b64url_nopad = BASE64URL_NOPAD.encode(&digest);
        let variants = [
            BASE64.encode(&digest),
            BASE64_NOPAD.encode(&digest),
            BASE64URL.encode(&digest),
            expected_b64url_nopad.clone(),
            format!("android:apk-key-hash:{}", BASE64.encode(&digest)),
            format!("android:apk-key-hash:{expected_b64url_nopad}"),
        ];

        let expected_android_facet = format!("android:apk-key-hash:{expected_b64url_nopad}");
        for variant in variants {
            let fido = fido_app_id_json("https://vault.example.test", &variant);
            assert_eq!(
                fido,
                json!({
                    "trustedFacets": [
                        {
                            "version": { "major": 1, "minor": 0 },
                            "ids": [
                                "https://vault.example.test",
                                "ios:bundle-id:fr.volandd.nomidocloud.password",
                                expected_android_facet
                            ]
                        }
                    ]
                })
            );
        }
    }

    #[test]
    fn association_validators_reject_invalid_and_bitwarden_ids() {
        assert!(validate_apple_team_id("").is_ok());
        assert!(validate_apple_team_id("   ").is_ok());
        assert!(validate_apple_team_id("A1B2C3D4E5").is_ok());
        assert!(validate_apple_team_id(" a1b2c3d4e5 ").is_err());
        assert!(validate_apple_team_id("A1B2C3D4E").is_err());
        assert!(validate_apple_team_id("A1B2C3D4E5F").is_err());
        assert!(validate_apple_team_id("A1B2C3D4E-").is_err());
        assert!(validate_apple_team_id("LTZ2PFU5D6").is_err());

        assert!(validate_android_apk_key_hash("").is_ok());
        assert!(validate_android_apk_key_hash(" \t\n ").is_ok());
        assert!(validate_android_apk_key_hash("dUGFzUzf3pHNA0iVIgWguUrchkc").is_err());
        assert!(
            validate_android_apk_key_hash("android:apk-key-hash:dUGFzUzf3pHNA0iVIgWguUrchkc")
                .is_err()
        );
        // 20-byte SHA-1 digest (not 32-byte SHA-256).
        let sha1_b64 = BASE64URL_NOPAD.encode(&[0x11_u8; 20]);
        assert!(validate_android_apk_key_hash(&sha1_b64).is_err());
        assert!(validate_android_apk_key_hash("not-valid-base64!!!").is_err());
        assert!(validate_android_apk_key_hash("android:apk-key-hash:").is_err());
    }
}
