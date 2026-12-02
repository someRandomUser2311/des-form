//! The preview's content security policy.

use crate::AssetMode;

/// CSP for a previewed HTML page. Scripts only ever come from the project itself
/// (inline or files); remote images, fonts and styles depend on the asset mode.
/// The `sandbox` directive keeps the page sandboxed even if it is opened directly.
pub fn content_security_policy(origin: &str, mode: AssetMode) -> String {
    let remote = match mode {
        AssetMode::FullyLocal => "",
        AssetMode::AllowHttpsAssets => " https:",
    };
    [
        "default-src 'none'".to_string(),
        format!("script-src {origin} 'unsafe-inline'"),
        format!("style-src {origin} 'unsafe-inline'{remote}"),
        format!("img-src {origin} data: blob:{remote}"),
        format!("font-src {origin} data:{remote}"),
        format!("media-src {origin} data: blob:{remote}"),
        format!("connect-src {origin}"),
        format!("frame-src {origin}"),
        format!("base-uri {origin}"),
        "form-action 'none'".to_string(),
        "sandbox allow-scripts".to_string(),
    ]
    .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fully_local_blocks_remote_everything() {
        let csp = content_security_policy("kiln-preview://localhost", AssetMode::FullyLocal);
        assert!(!csp.contains("https:"));
        assert!(csp.contains("script-src kiln-preview://localhost 'unsafe-inline';"));
        assert!(csp.contains("connect-src kiln-preview://localhost;"));
    }

    #[test]
    fn https_mode_allows_assets_but_not_scripts() {
        let csp = content_security_policy("kiln-preview://localhost", AssetMode::AllowHttpsAssets);
        for d in ["img-src", "font-src", "style-src", "media-src"] {
            let directive = csp.split("; ").find(|p| p.starts_with(d)).unwrap();
            assert!(directive.ends_with(" https:"), "{directive}");
        }
        let script = csp
            .split("; ")
            .find(|p| p.starts_with("script-src"))
            .unwrap();
        assert!(!script.contains("https:"));
        let connect = csp
            .split("; ")
            .find(|p| p.starts_with("connect-src"))
            .unwrap();
        assert!(!connect.contains("https:"));
    }
}
