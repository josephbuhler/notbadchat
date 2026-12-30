//! Takes network addresses out of what two call engines tell each other, for someone who hides theirs.
//!
//! What is left is the way over the chat connection (tunnel.rs), which each side adds for itself.
use serde_json::Value;

pub fn call_addresses(data: &mut Value) {
    if let Some(sdp) = data.get_mut("sdp") {
        *sdp = without_addresses(sdp.as_str().unwrap_or("")).into();
    }
}

fn without_addresses(sdp: &str) -> String {
    let mut out = String::with_capacity(sdp.len());
    for line in sdp.split(['\r', '\n']).filter(|l| !l.is_empty()) {
        if line.to_ascii_lowercase().contains("candidate") {
            continue;
        }
        // Other lines name an address only at their end, as in "c=IN IP4 203.0.113.7".
        match line.find("IN IP") {
            Some(at) => out.extend([&line[..at], "IN IP4 0.0.0.0"]),
            None => out.push_str(line),
        }
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn no_address_is_left_in_a_call() {
        let sdp = "v=0\r\no=- 46 2 IN IP4 203.0.113.7\r\ns=-\r\nm=audio 50000 UDP/TLS/RTP/SAVPF 111\r\nc=IN IP6 2001:db8::7\r\n\
            a=rtcp:50001 IN IP4 203.0.113.7\r\na=candidate:1 1 udp 2 203.0.113.7 50000 typ srflx raddr 192.168.1.4 rport 5\r\n\
            a=Candidate:2 1 udp 2 abc.local 50000 typ host\na=remote-candidates:1 203.0.113.7 5\ra=end-of-candidates\r\na=ice-ufrag:x\r\n";
        let mut data = json!({"sdp": sdp, "video": true});
        call_addresses(&mut data);
        let want = "v=0\r\no=- 46 2 IN IP4 0.0.0.0\r\ns=-\r\nm=audio 50000 UDP/TLS/RTP/SAVPF 111\r\nc=IN IP4 0.0.0.0\r\n\
            a=rtcp:50001 IN IP4 0.0.0.0\r\na=ice-ufrag:x\r\n";
        assert_eq!(data, json!({"sdp": want, "video": true}));
        let mut end = json!({"reason": "hangup"});
        call_addresses(&mut end);
        assert_eq!(end, json!({"reason": "hangup"}));
    }
}
