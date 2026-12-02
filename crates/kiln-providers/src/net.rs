//! Private-network guard: providers may only reach loopback, LAN and link-local
//! addresses when the user turned on "Allow local network" for them.
//!
//! The host is resolved before each request. If it can't be resolved here (for
//! example behind a proxy that does DNS), the request goes ahead and the proxy
//! decides. Redirects are never followed, so a public endpoint can't bounce a
//! request into the local network.

use std::net::{IpAddr, Ipv4Addr};

use reqwest::Url;

use crate::ProviderError;

pub(crate) fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_private_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_private_v4(v4);
            }
            let seg0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || (seg0 & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (seg0 & 0xffc0) == 0xfe80 // link-local fe80::/10
        }
    }
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || (a == 100 && (64..128).contains(&b)) // CGNAT 100.64.0.0/10
        || a == 0
}

fn blocked(host: &str) -> ProviderError {
    ProviderError::PrivateNetworkBlocked(format!(
        "{host} is on this machine or a private network. Turn on \"Allow local network\" \
         for this provider to use it."
    ))
}

pub(crate) async fn check_url(url: &Url, allow_private: bool) -> Result<(), ProviderError> {
    if allow_private {
        return Ok(());
    }
    let Some(host) = url.host() else {
        return Err(ProviderError::Invalid("URL has no host".into()));
    };
    let name = match host {
        url::Host::Ipv4(ip) if is_private(ip.into()) => return Err(blocked(&ip.to_string())),
        url::Host::Ipv6(ip) if is_private(ip.into()) => return Err(blocked(&ip.to_string())),
        url::Host::Ipv4(_) | url::Host::Ipv6(_) => return Ok(()),
        url::Host::Domain(d) => d.to_ascii_lowercase(),
    };
    let name = name.trim_end_matches('.');
    if name == "localhost" || name.ends_with(".localhost") {
        return Err(blocked(name));
    }
    let port = url.port_or_known_default().unwrap_or(443);
    if let Ok(addrs) = tokio::net::lookup_host((name, port)).await {
        for a in addrs {
            if is_private(a.ip()) {
                return Err(blocked(name));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ranges() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "172.32.0.1", "100.128.0.1", "2606:4700::1111"] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn checks_urls() {
        let u = |s: &str| Url::parse(s).unwrap();
        assert!(
            check_url(&u("http://127.0.0.1:4000/v1"), false)
                .await
                .is_err()
        );
        assert!(check_url(&u("http://[::1]:4000/v1"), false).await.is_err());
        assert!(
            check_url(&u("http://localhost:4000/v1"), false)
                .await
                .is_err()
        );
        assert!(
            check_url(&u("http://localhost:4000/v1"), true)
                .await
                .is_ok()
        );
        assert!(check_url(&u("https://1.1.1.1/v1"), false).await.is_ok());
    }
}
