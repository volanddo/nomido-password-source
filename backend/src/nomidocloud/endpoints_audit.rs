use std::path::Path;

pub fn find_forbidden_matches(text: &str, patterns: &[&str]) -> Vec<(usize, String)> {
    let mut matches = Vec::new();
    for (line_idx, line) in text.lines().enumerate() {
        if patterns.iter().any(|&pat| line.contains(pat)) {
            matches.push((line_idx + 1, line.to_owned()));
        }
    }
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_sources_contain_no_forbidden_urls() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let source_files = [
            "src/api/admin.rs",
            "src/config.rs",
            "src/main.rs",
            "src/static/templates/admin/diagnostics.hbs",
            "src/static/templates/admin/settings.hbs",
            "src/static/scripts/admin_diagnostics.js",
            "src/static/templates/scss/user.vaultwarden.scss.hbs",
            ".env.template",
        ];

        let patterns = [
            "dani-garcia",
            "bw_web_builds",
            "help.bitwarden.com",
            "bitwarden.com/host",
            "github.com/bitwarden",
        ];

        for relative_path in source_files {
            let path = manifest_dir.join(relative_path);
            let content = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("Failed to read {}: {e}", path.display()));
            let matches = find_forbidden_matches(&content, &patterns);
            assert!(matches.is_empty(), "Found forbidden patterns in {relative_path}: {matches:?}");
        }

        let admin_source = std::fs::read_to_string(manifest_dir.join("src/api/admin.rs"))
            .expect("Failed to read src/api/admin.rs");
        assert!(
            admin_source.contains("https://cloudflare.com/cdn-cgi/trace"),
            "admin.rs must probe https://cloudflare.com/cdn-cgi/trace for HTTP access"
        );
        assert!(
            admin_source.contains("\"cloudflare.com\""),
            "admin.rs must probe cloudflare.com for DNS check"
        );
    }

    #[test]
    fn backend_metadata_uses_nomidocloud_targets() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let target_repo = "https://github.com/volanddo/nomido-password-source";
        let security_contact = "contact@nomidocloud.com";
        let forbidden = ["dani-garcia", "vaultwarden.org"];

        // 1. Cargo.toml
        let cargo_toml_path = manifest_dir.join("Cargo.toml");
        let cargo_content = std::fs::read_to_string(&cargo_toml_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", cargo_toml_path.display()));
        assert!(
            cargo_content.contains(&format!("repository = \"{target_repo}\"")),
            "Cargo.toml must define repository = \"{target_repo}\""
        );
        // Authors line is intentionally retained upstream attribution per Section 3.3; filter it out.
        let cargo_filtered: String = cargo_content
            .lines()
            .filter(|line| !line.trim_start().starts_with("authors ="))
            .collect::<Vec<_>>()
            .join("\n");
        let cargo_matches = find_forbidden_matches(&cargo_filtered, &forbidden);
        assert!(
            cargo_matches.is_empty(),
            "Cargo.toml (excluding authors) has forbidden matches: {cargo_matches:?}"
        );

        // 2. SECURITY.md
        let security_path = manifest_dir.join("SECURITY.md");
        let security_content = std::fs::read_to_string(&security_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", security_path.display()));
        assert!(
            security_content.contains(security_contact),
            "SECURITY.md must contain security contact {security_contact}"
        );
        assert!(
            security_content.contains(target_repo),
            "SECURITY.md must contain repo URL {target_repo}"
        );
        let sec_matches = find_forbidden_matches(&security_content, &forbidden);
        assert!(
            sec_matches.is_empty(),
            "SECURITY.md has forbidden matches: {sec_matches:?}"
        );

        // 3. docker/docker-bake.hcl
        let bake_path = manifest_dir.join("docker/docker-bake.hcl");
        let bake_content = std::fs::read_to_string(&bake_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", bake_path.display()));
        assert!(
            bake_content.contains(target_repo),
            "docker-bake.hcl must contain repo URL {target_repo}"
        );
        let bake_matches = find_forbidden_matches(&bake_content, &forbidden);
        assert!(
            bake_matches.is_empty(),
            "docker-bake.hcl has forbidden matches: {bake_matches:?}"
        );

        // 4. docker/podman-bake.sh
        let podman_path = manifest_dir.join("docker/podman-bake.sh");
        let podman_content = std::fs::read_to_string(&podman_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", podman_path.display()));
        assert!(
            podman_content.contains(target_repo),
            "podman-bake.sh must contain repo URL {target_repo}"
        );
        let podman_matches = find_forbidden_matches(&podman_content, &forbidden);
        assert!(
            podman_matches.is_empty(),
            "podman-bake.sh has forbidden matches: {podman_matches:?}"
        );
    }

    #[test]
    fn backend_config_defaults_stay_self_contained() {
        assert!(
            crate::CONFIG.push_relay_uri().is_empty(),
            "push_relay_uri default must be empty"
        );
        assert!(
            crate::CONFIG.push_identity_uri().is_empty(),
            "push_identity_uri default must be empty"
        );
        assert!(
            crate::CONFIG.fill_assist_rules_url().is_empty(),
            "fill_assist_rules_url default must be empty"
        );
        assert_eq!(
            crate::CONFIG.icon_service(),
            "internal",
            "icon_service default must be internal"
        );
        assert!(crate::nomidocloud::cloud_services::validate_cloud_services(
            crate::CONFIG.push_enabled(),
            &crate::CONFIG.push_relay_uri(),
            &crate::CONFIG.push_identity_uri(),
            &crate::CONFIG.fill_assist_rules_url(),
        )
        .is_ok());
    }

    #[test]
    fn audit_scanner_rejects_injected_forbidden_urls() {
        let patterns = [
            "dani-garcia",
            "vaultwarden.org",
            "bitwarden.com/host",
        ];
        let sample = r#"
            let check = "https://api.github.com/repos/dani-garcia/vaultwarden/releases/latest";
            let host = "https://bitwarden.com/host";
            let safe = "https://cloudflare.com/cdn-cgi/trace";
            let site = "https://vaultwarden.org/docs";
        "#;
        let matches = find_forbidden_matches(sample, &patterns);
        assert_eq!(matches.len(), 3, "expected 3 forbidden matches");
        assert!(
            matches.iter().any(|(_, line)| line.contains("https://api.github.com/repos/dani-garcia/vaultwarden/releases/latest")),
            "expected injected GitHub release endpoint to be flagged"
        );
        assert!(
            matches.iter().any(|(_, line)| line.contains("https://bitwarden.com/host")),
            "expected injected bitwarden.com/host to be flagged"
        );
        assert!(
            matches.iter().any(|(_, line)| line.contains("https://vaultwarden.org/docs")),
            "expected injected vaultwarden.org URL to be flagged"
        );
        assert!(
            !matches.iter().any(|(_, line)| line.contains("https://cloudflare.com/cdn-cgi/trace")),
            "safe cloudflare URL must not be flagged"
        );
    }

    #[test]
    fn home_wiring_is_present_in_upstream_entry_points() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |rel: &str| {
            std::fs::read_to_string(manifest_dir.join(rel)).unwrap_or_else(|e| panic!("Failed to read {rel}: {e}"))
        };
        let main_rs = read("src/main.rs");
        assert!(main_rs.contains("nomidocloud::home::routes()"), "main.rs must mount the Home internal routes");
        assert!(
            main_rs.contains("!CONFIG.is_home_mode() && !CONFIG.hub_entitlement_refresh_schedule()"),
            "entitlement refresh job must be skipped in Home mode"
        );
        let web_rs = read("src/api/web.rs");
        assert!(web_rs.contains("/__nomido/session\", rank = 0"), "session probe must outrank the web vault catch-all");
        for rel in ["src/api/core/ciphers.rs", "src/api/core/sends.rs"] {
            assert!(read(rel).contains("ensure_home_storage_writable"), "{rel} must enforce STORAGE_READ_ONLY");
        }
        let cipher_rs = read("src/db/models/cipher.rs");
        assert!(
            cipher_rs.contains("self.ensure_attachments_deletable(conn).await?;\n        self.update_users_revision"),
            "Cipher::delete must preflight read-only storage before the first mutation"
        );
        assert!(cipher_rs.contains("ensure_user_storage_deletable"), "user deletion must preflight read-only storage");
        assert!(
            read("src/db/models/user.rs").contains("Cipher::ensure_user_storage_deletable(&self.uuid, conn).await?;"),
            "User::delete must preflight before deleting Sends"
        );
        assert!(read("src/util.rs").contains("{home_frame_ancestors}"), "util.rs must extend frame-ancestors");
    }

    const PUBLISHED_FILES: [&str; 11] = [
        ".env.template",
        "Cargo.toml",
        "README.md",
        "SECURITY.md",
        "docker/README.md",
        "docker/docker-bake.hcl",
        "docker/podman-bake.sh",
        "src/config.rs",
        "src/main.rs",
        "src/static/templates/admin/diagnostics.hbs",
        "src/static/templates/admin/settings.hbs",
    ];

    fn private_repo_links(content: &str) -> Vec<usize> {
        const NEEDLE: &str = "github.com/volanddo/nomido-password";
        const PUBLIC_SUFFIX: &str = "-source";
        content
            .lines()
            .enumerate()
            .filter_map(|(idx, line)| {
                let has_private = line
                    .match_indices(NEEDLE)
                    .any(|(pos, _)| !line[pos + NEEDLE.len()..].starts_with(PUBLIC_SUFFIX));
                has_private.then_some(idx + 1)
            })
            .collect()
    }

    #[test]
    fn published_files_link_to_public_source_only() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        for relative_path in PUBLISHED_FILES {
            let path = manifest_dir.join(relative_path);
            let content = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("Failed to read {}: {e}", path.display()));
            let bad_lines = private_repo_links(&content);
            assert!(
                bad_lines.is_empty(),
                "Found private repo links in {relative_path} at lines: {bad_lines:?}"
            );
        }
    }

    #[test]
    fn private_repo_links_flags_old_url_only() {
        let sample = concat!(
            "https://github.com/volanddo/nomido-password\n",
            "https://github.com/volanddo/nomido-password/issues\n",
            "https://github.com/volanddo/nomido-password-source\n",
            "ghcr.io/volanddo/nomido-password-server:v1.0.3\n",
            "https://github.com/volanddo/nomido-password-source and https://github.com/volanddo/nomido-password\n",
        );
        assert_eq!(private_repo_links(sample), vec![1, 2, 5]);
    }

    #[test]
    fn public_readme_explains_licence_and_build() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let readme = std::fs::read_to_string(manifest_dir.join("README.md"))
            .expect("Failed to read README.md");
        for required in [
            "AGPL-3.0",
            "LICENSE.txt",
            "UPSTREAM.md",
            "Vaultwarden",
            "docker build -f backend/Dockerfile",
            "contact@nomidocloud.com",
        ] {
            assert!(readme.contains(required), "README.md must contain {required:?}");
        }
        assert!(
            !readme.contains("](../"),
            "README.md must not contain relative `](../` links"
        );
    }
}
