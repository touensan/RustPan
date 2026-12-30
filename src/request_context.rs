use axum::http::HeaderMap;
use std::net::{IpAddr, SocketAddr};

/// Deployment's loopback reverse proxy overwrites X-Real-IP with its TCP peer.
/// Requests arriving directly from other addresses cannot supply trusted headers.
pub fn client_ip(peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
    if peer.ip().is_loopback() {
        headers.get("x-real-ip")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok())
            .unwrap_or(peer.ip())
    } else {
        peer.ip()
    }
}

pub async fn shutdown() {
    #[cfg(unix)]
    {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {},
                    _ = terminate.recv() => {},
                }
            }
            Err(_) => { let _ = tokio::signal::ctrl_c().await; }
        }
    }
    #[cfg(not(unix))]
    { let _ = tokio::signal::ctrl_c().await; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proxy_identity_requires_loopback_and_a_single_valid_ip() {
        let mut headers = HeaderMap::new();
        headers.insert("x-real-ip", "203.0.113.19".parse().unwrap());
        assert_eq!(client_ip("127.0.0.1:5579".parse().unwrap(), &headers).to_string(), "203.0.113.19");
        assert_eq!(client_ip("192.0.2.8:443".parse().unwrap(), &headers).to_string(), "192.0.2.8");
        headers.insert("x-real-ip", "203.0.113.19, 198.51.100.4".parse().unwrap());
        assert_eq!(client_ip("127.0.0.1:5579".parse().unwrap(), &headers).to_string(), "127.0.0.1");
        headers.insert("x-real-ip", "2001:db8::19".parse().unwrap());
        assert_eq!(client_ip("[::1]:5579".parse().unwrap(), &headers).to_string(), "2001:db8::19");
    }
}
