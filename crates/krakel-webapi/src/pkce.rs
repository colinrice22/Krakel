use sha2::{Digest, Sha256};
use uuid::Uuid;

const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64url without padding (RFC 4648 §5), used by Spotify PKCE S256.
pub fn base64url_no_pad(bytes: &[u8]) -> String {
    let mut output = String::with_capacity((bytes.len() * 4).div_ceil(3));
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let n = ((bytes[index] as u32) << 16)
            | ((bytes[index + 1] as u32) << 8)
            | bytes[index + 2] as u32;
        output.push(B64URL[((n >> 18) & 0x3f) as usize] as char);
        output.push(B64URL[((n >> 12) & 0x3f) as usize] as char);
        output.push(B64URL[((n >> 6) & 0x3f) as usize] as char);
        output.push(B64URL[(n & 0x3f) as usize] as char);
        index += 3;
    }
    let remaining = bytes.len() - index;
    if remaining == 1 {
        let n = (bytes[index] as u32) << 16;
        output.push(B64URL[((n >> 18) & 0x3f) as usize] as char);
        output.push(B64URL[((n >> 12) & 0x3f) as usize] as char);
    } else if remaining == 2 {
        let n = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8);
        output.push(B64URL[((n >> 18) & 0x3f) as usize] as char);
        output.push(B64URL[((n >> 12) & 0x3f) as usize] as char);
        output.push(B64URL[((n >> 6) & 0x3f) as usize] as char);
    }
    output
}

pub fn code_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64url_no_pad(&digest)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PkcePair {
    pub verifier: String,
    pub challenge: String,
}

impl PkcePair {
    pub fn generate() -> Self {
        let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let challenge = code_challenge(&verifier);
        Self {
            verifier,
            challenge,
        }
    }
}

pub fn random_state() -> String {
    Uuid::new_v4().simple().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64url_matches_known_vectors() {
        assert_eq!(base64url_no_pad(b""), "");
        assert_eq!(base64url_no_pad(b"f"), "Zg");
        assert_eq!(base64url_no_pad(b"fo"), "Zm8");
        assert_eq!(base64url_no_pad(b"foo"), "Zm9v");
        assert_eq!(base64url_no_pad(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn rfc7636_s256_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            code_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn generated_pair_has_valid_verifier_and_challenge() {
        let pair = PkcePair::generate();
        assert_eq!(pair.verifier.len(), 64);
        assert_eq!(pair.challenge, code_challenge(&pair.verifier));
        assert!(pair
            .verifier
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert_ne!(pair.verifier, PkcePair::generate().verifier);
        assert_eq!(random_state().len(), 32);
    }
}
