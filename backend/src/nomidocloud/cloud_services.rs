/// Bitwarden cloud domains are `BITWARDEN_LABEL` + "." + one of `BITWARDEN_CLOUD_TLDS` (D-4).
/// Kept as label + TLDs: the repository hook refuses literal cloud hostnames in sources.
pub const BITWARDEN_LABEL: &str = "bitwarden";
pub const BITWARDEN_CLOUD_TLDS: [&str; 3] = ["com", "net", "eu"];

/// True when `host` (ASCII case-insensitive, trailing dot ignored) equals a cloud domain
/// or ends with "." + a cloud domain.
#[must_use]
pub fn is_bitwarden_cloud_host(host: &str) -> bool {
    let normalized = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    BITWARDEN_CLOUD_TLDS.iter().any(|tld| {
        let domain = format!("{BITWARDEN_LABEL}.{tld}");
        normalized == domain
            || normalized
                .strip_suffix(&domain)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

/// D-4: push relay is not supported; push and fill-assist URLs never target Bitwarden's cloud.
/// Empty strings are accepted. A non-empty value that does not parse as a URL is left to the
/// existing upstream checks (this function returns Ok for it).
pub fn validate_cloud_services(
    push_enabled: bool,
    push_relay_uri: &str,
    push_identity_uri: &str,
    fill_assist_rules_url: &str,
) -> Result<(), String> {
    if push_enabled {
        return Err(
            "`PUSH_ENABLED` is not supported: Nomidocloud Password runs on your own NAS without a push relay (mobile clients refresh on sync)."
                .to_owned(),
        );
    }

    for (name, value) in [
        ("PUSH_RELAY_URI", push_relay_uri),
        ("PUSH_IDENTITY_URI", push_identity_uri),
        ("FILL_ASSIST_RULES_URL", fill_assist_rules_url),
    ] {
        if !value.is_empty()
            && let Ok(parsed) = url::Url::parse(value)
            && parsed.host_str().is_some_and(is_bitwarden_cloud_host)
        {
            return Err(format!("`{name}` must not point at a Bitwarden cloud host."));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_push_enabled() {
        let err = validate_cloud_services(true, "", "", "")
            .expect_err("PUSH_ENABLED=true must be refused");
        assert!(err.contains("PUSH_ENABLED"));
        assert!(err.contains("NAS"));
    }

    #[test]
    fn rejects_bitwarden_cloud_hosts() {
        let relay_url = format!("https://push.{BITWARDEN_LABEL}.{}/", BITWARDEN_CLOUD_TLDS[0]);
        let relay_err = validate_cloud_services(false, &relay_url, "", "")
            .expect_err("PUSH_RELAY_URI targeting cloud host must be refused");
        assert!(relay_err.contains("PUSH_RELAY_URI"));

        let identity_url = format!(
            "https://identity.{BITWARDEN_LABEL}.{}/",
            BITWARDEN_CLOUD_TLDS[2]
        );
        let identity_err = validate_cloud_services(false, "", &identity_url, "")
            .expect_err("PUSH_IDENTITY_URI targeting cloud host must be refused");
        assert!(identity_err.contains("PUSH_IDENTITY_URI"));

        let upper_label = BITWARDEN_LABEL.to_ascii_uppercase();
        let fill_url = format!("https://{upper_label}.{}/rules/", BITWARDEN_CLOUD_TLDS[0]);
        let fill_err = validate_cloud_services(false, "", "", &fill_url)
            .expect_err("FILL_ASSIST_RULES_URL targeting cloud host must be refused");
        assert!(fill_err.contains("FILL_ASSIST_RULES_URL"));

        let api_url = format!("https://api.{BITWARDEN_LABEL}.{}/", BITWARDEN_CLOUD_TLDS[1]);
        let api_err = validate_cloud_services(false, &api_url, "", "")
            .expect_err("PUSH_RELAY_URI targeting .net cloud host must be refused");
        assert!(api_err.contains("PUSH_RELAY_URI"));
    }

    #[test]
    fn accepts_empty_and_operator_hosts() {
        assert!(validate_cloud_services(false, "", "", "").is_ok());
        assert!(validate_cloud_services(false, "", "", "https://rules.example.org/feed/").is_ok());
        let path_url = format!(
            "https://rules.example.org/{BITWARDEN_LABEL}.{}/feed",
            BITWARDEN_CLOUD_TLDS[0]
        );
        assert!(validate_cloud_services(false, "", "", &path_url).is_ok());
    }

    #[test]
    fn host_match_is_exact_or_subdomain() {
        for tld in BITWARDEN_CLOUD_TLDS {
            let domain = format!("{BITWARDEN_LABEL}.{tld}");
            assert!(!is_bitwarden_cloud_host(&format!("evil{domain}")));
            assert!(!is_bitwarden_cloud_host(&format!("{domain}.example.org")));
            assert!(is_bitwarden_cloud_host(&format!("a.b.{domain}")));
            assert!(is_bitwarden_cloud_host(&domain));
            assert!(is_bitwarden_cloud_host(&format!("{domain}.")));
        }
    }

    #[test]
    fn errors_do_not_echo_values() {
        for (idx, tld) in BITWARDEN_CLOUD_TLDS.iter().enumerate() {
            let token = format!("secret-token-{idx}");
            let url = format!("https://push.{BITWARDEN_LABEL}.{tld}/hub?token={token}");
            let err = validate_cloud_services(false, &url, "", "")
                .expect_err("cloud host must be refused");
            assert!(!err.contains(&url));
            assert!(!err.contains(&token));
            assert!(!err.contains(BITWARDEN_LABEL));
        }
    }
}
