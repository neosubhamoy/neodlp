//! Whether this computer is connected to a network that leads to the internet.

use std::net::UdpSocket;

/// Any addresses on the internet do, one for each version of IP.
const OUTSIDE: [(&str, &str); 2] = [("0.0.0.0:0", "1.1.1.1:53"), ("[::]:0", "[2606:4700:4700::1111]:53")];

/// Asks the system for a route, which it only has while it is connected. "Connecting" a UDP socket
/// sends nothing, so this costs nothing and tells nobody. It can't see that a router is offline.
pub fn is_connected() -> bool {
    OUTSIDE.iter().any(|(own, outside)| leads_to(own, outside))
}

fn leads_to(own: &str, outside: &str) -> bool {
    UdpSocket::bind(own).and_then(|socket| socket.connect(outside)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_enough() {
        // This computer always reaches itself, even if nothing listens there.
        assert!(leads_to("127.0.0.1:0", "127.0.0.1:9"));
        assert!(!leads_to("[::1]:0", "127.0.0.1:9"));
    }

    /// Run it with and without a network: `unshare -rn` has none.
    #[test]
    #[ignore]
    fn e2e_connected() {
        let expected = std::env::var("NEODLP_EXPECT_OFFLINE").is_err();
        assert_eq!(is_connected(), expected);
    }
}
