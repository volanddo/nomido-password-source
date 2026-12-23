use rocket::http::ContentType;

#[derive(Debug, PartialEq, Eq)]
pub struct PngInfo {
    pub width: u32,
    pub height: u32,
    pub color_type: u8,
}

pub fn parse_png_header(bytes: &[u8]) -> Result<PngInfo, &'static str> {
    const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    const IEND_SIGNATURE: &[u8; 8] = b"IEND\xaeB`\x82";

    if bytes.len() < 33 {
        return Err("Payload too short for PNG header");
    }

    if &bytes[0..8] != PNG_SIGNATURE {
        return Err("Invalid PNG signature");
    }

    let ihdr_len = u32::from_be_bytes(
        bytes[8..12]
            .try_into()
            .map_err(|_| "Failed to parse IHDR length")?,
    );
    if ihdr_len != 13 {
        return Err("Invalid IHDR length");
    }

    if &bytes[12..16] != b"IHDR" {
        return Err("Missing IHDR chunk");
    }

    let width = u32::from_be_bytes(
        bytes[16..20]
            .try_into()
            .map_err(|_| "Failed to parse width")?,
    );
    let height = u32::from_be_bytes(
        bytes[20..24]
            .try_into()
            .map_err(|_| "Failed to parse height")?,
    );

    if width == 0 || height == 0 {
        return Err("Width and height must be non-zero");
    }

    let color_type = bytes[25];

    if bytes.len() < 8 || &bytes[bytes.len() - 8..] != IEND_SIGNATURE {
        return Err("Missing or invalid IEND trailer");
    }

    Ok(PngInfo {
        width,
        height,
        color_type,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::STATIC_FILES;

    #[test]
    fn nomidocloud_static_pngs_registered_with_expected_dimensions() {
        let expected = [
            ("app-icon.png", 64, 64),
            ("app-favicon.png", 32, 32),
            ("logo-gray.png", 190, 39),
        ];

        for (name, exp_w, exp_h) in expected {
            let file = STATIC_FILES
                .get(name)
                .unwrap_or_else(|| panic!("expected asset '{name}' in STATIC_FILES"));

            assert_eq!(file.content_type, ContentType::PNG);
            assert_eq!(
                file.etag.len(),
                64,
                "etag for '{name}' should be 64-char sha256 hex"
            );
            assert!(
                file.etag.chars().all(|c| c.is_ascii_hexdigit()),
                "etag for '{name}' should be hex characters"
            );

            let info = parse_png_header(file.bytes)
                .unwrap_or_else(|e| panic!("failed to parse PNG header for '{name}': {e}"));

            assert_eq!(info.width, exp_w, "width mismatch for '{name}'");
            assert_eq!(info.height, exp_h, "height mismatch for '{name}'");
            assert_eq!(
                info.color_type, 6,
                "expected RGBA color type (6) for '{name}'"
            );
        }
    }

    fn collect_svg_palette_hexes(svg: &str) -> std::collections::BTreeSet<String> {
        let mut hexes = std::collections::BTreeSet::new();
        for attr in ["fill=\"#", "stop-color=\"#"] {
            let mut rest = svg;
            while let Some(idx) = rest.find(attr) {
                let after = &rest[idx + attr.len()..];
                if let Some(end) = after.find('"') {
                    hexes.insert(format!("#{}", after[..end].to_ascii_uppercase()));
                    rest = &after[end + 1..];
                } else {
                    break;
                }
            }
        }
        hexes
    }

    #[test]
    fn nomidocloud_svg_sources_use_c1_palette() {
        let icon = include_str!("../../resources/nomidocloud-icon.svg");
        let favicon = include_str!("../../resources/nomidocloud-favicon.svg");
        let logo_gray = include_str!("../../resources/nomidocloud-logo-gray.svg");

        let allowed_full = ["#2454FC", "#07C5FD", "#FC3077", "#FFFFFF"];
        for (name, svg) in [("nomidocloud-icon.svg", icon), ("nomidocloud-favicon.svg", favicon)] {
            let hexes = collect_svg_palette_hexes(svg);
            assert!(!hexes.is_empty(), "{name} must have palette fills");
            for hex in &hexes {
                assert!(
                    allowed_full.contains(&hex.as_str()),
                    "{name} contains unexpected fill {hex}"
                );
            }
        }

        let gray_hexes = collect_svg_palette_hexes(logo_gray);
        for req_hex in ["#595959", "#939393", "#757575"] {
            assert!(
                gray_hexes.contains(req_hex),
                "nomidocloud-logo-gray.svg missing R-5 grey {req_hex}"
            );
        }

        let retired = ["#175DDC", "#2563EB", "#38BDF8", "#020F66", "#8B5CF6"];
        let unsafe_tokens = ["<image", "<script", "<foreignobject", "href=", "<!doctype", "<!entity"];
        for (name, svg) in [
            ("nomidocloud-icon.svg", icon),
            ("nomidocloud-favicon.svg", favicon),
            ("nomidocloud-logo-gray.svg", logo_gray),
        ] {
            let upper = svg.to_ascii_uppercase();
            for hex in retired {
                assert!(!upper.contains(hex), "{name} contains retired colour {hex}");
            }
            let lower = svg.to_ascii_lowercase();
            for tok in unsafe_tokens {
                assert!(!lower.contains(tok), "{name} contains forbidden token {tok}");
            }
        }
    }

    #[test]
    fn nomidocloud_mail_static_assets_present() {
        for key in ["logo-gray.png", "mail-github.png"] {
            let file = STATIC_FILES
                .get(key)
                .unwrap_or_else(|| panic!("expected '{key}' in STATIC_FILES"));
            assert!(
                !file.bytes.is_empty(),
                "asset '{key}' must have non-empty bytes"
            );
        }
    }

    #[test]
    fn nomidocloud_static_files_rejects_unknown_keys() {
        assert!(STATIC_FILES.get("nonexistent-asset.png").is_none());
        assert!(STATIC_FILES.get("../app-icon.png").is_none());
    }

    #[test]
    fn nomidocloud_png_parser_rejects_invalid_bytes() {
        // Empty slice
        assert!(parse_png_header(&[]).is_err());

        // GIF signature
        assert!(parse_png_header(b"GIF89a123456789012345678901234567890123456").is_err());

        // Truncated header (< 33 bytes)
        assert!(parse_png_header(b"\x89PNG\r\n\x1a\n").is_err());

        // Invalid chunk tag (e.g. "NOTH" instead of "IHDR")
        let mut corrupted_ihdr = vec![0u8; 40];
        corrupted_ihdr[0..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        corrupted_ihdr[8..12].copy_from_slice(&13u32.to_be_bytes());
        corrupted_ihdr[12..16].copy_from_slice(b"NOTH");
        assert!(parse_png_header(&corrupted_ihdr).is_err());

        // Zero dimension: width = 0
        let mut zero_dim = vec![0u8; 40];
        zero_dim[0..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        zero_dim[8..12].copy_from_slice(&13u32.to_be_bytes());
        zero_dim[12..16].copy_from_slice(b"IHDR");
        zero_dim[16..20].copy_from_slice(&0u32.to_be_bytes());
        zero_dim[20..24].copy_from_slice(&32u32.to_be_bytes());
        zero_dim[24] = 8;
        zero_dim[25] = 6;
        assert!(parse_png_header(&zero_dim).is_err());

        // Zero dimension: height = 0
        let mut zero_height = vec![0u8; 40];
        zero_height[0..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        zero_height[8..12].copy_from_slice(&13u32.to_be_bytes());
        zero_height[12..16].copy_from_slice(b"IHDR");
        zero_height[16..20].copy_from_slice(&32u32.to_be_bytes());
        zero_height[20..24].copy_from_slice(&0u32.to_be_bytes());
        zero_height[24] = 8;
        zero_height[25] = 6;
        assert!(parse_png_header(&zero_height).is_err());
    }
}
