use sha2::{Digest, Sha256};

pub const GENESIS_HASH: &str = "";

pub fn event_content(
    seq: i64,
    at_rfc3339: &str,
    actor: &str,
    kind: &str,
    subject: &str,
    detail: &str,
) -> String {
    format!("{seq}|{at_rfc3339}|{actor}|{kind}|{subject}|{detail}")
}

pub fn chain_hash(prev_hash: &str, content: &str) -> String {
    let mut h = Sha256::new();
    h.update(prev_hash.as_bytes());
    h.update(b"\x1f");
    h.update(content.as_bytes());
    hex::encode(h.finalize())
}

pub fn sha256_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chain_detects_any_change() {
        let h1 = chain_hash(
            GENESIS_HASH,
            &event_content(1, "t", "admin", "login", "-", ""),
        );
        let h2 = chain_hash(&h1, &event_content(2, "t", "admin", "post", "v1", ""));
        let h2_tampered = chain_hash(&h1, &event_content(2, "t", "admin", "post", "v2", ""));
        assert_ne!(h2, h2_tampered);
        assert_eq!(h1.len(), 64);
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
