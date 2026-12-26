//! 256-bit investor link tokens. Only the SHA-256 hash is stored.

use crate::rbac::sha256_hex;
use getrandom::getrandom;

pub fn generate_token() -> Result<String, &'static str> {
    let mut bytes = [0u8; 32];
    getrandom(&mut bytes).map_err(|_| "rng")?;
    Ok(base64url_nopad(&bytes))
}

pub fn hash_token(token: &str) -> String {
    sha256_hex(token)
}

pub fn random_id(prefix: &str) -> Result<String, &'static str> {
    let mut bytes = [0u8; 16];
    getrandom(&mut bytes).map_err(|_| "rng")?;
    Ok(format!("{prefix}{}", hex::encode(bytes)))
}

fn base64url_nopad(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        }
        if i + 2 < bytes.len() {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        }
        i += 3;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_256_bit_base64url_and_hash_is_stable() {
        let token = generate_token().unwrap();
        assert_eq!(token.len(), 43);
        assert_eq!(hash_token(&token), hash_token(&token));
        assert_ne!(hash_token(&token), token);
    }
}
