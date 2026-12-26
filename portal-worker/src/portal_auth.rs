//! Portal username/password accounts and WebAuthn passkey helpers.
//! Pure logic (hashing, encoding, CBOR/COSE parsing, signature conversion,
//! client-data validation) so it can be unit tested on the native target.

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

pub const PBKDF2_ITERATIONS: u32 = 100_000;
pub const MIN_PASSWORD_LEN: usize = 10;
pub const SESSION_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1000;
pub const CHALLENGE_TTL_MS: i64 = 5 * 60 * 1000;
pub const RP_ID: &str = "supplyshocktreasury.com";
pub const RP_NAME: &str = "Supply Shock Treasury, Inc.";

// ---------------------------------------------------------------- encoding

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn b64_decode(input: &str) -> Option<Vec<u8>> {
    let mut buf: u32 = 0;
    let mut bits = 0;
    let mut out = Vec::new();
    for c in input.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' => continue,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub fn b64url_encode(bytes: &[u8]) -> String {
    b64_encode(bytes).trim_end_matches('=').replace('+', "-").replace('/', "_")
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().into()
}

// ---------------------------------------------------------------- passwords

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner);
    outer.finalize().into()
}

/// PBKDF2-HMAC-SHA256, 32-byte output.
pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut block = Vec::with_capacity(salt.len() + 4);
    block.extend_from_slice(salt);
    block.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac_sha256(password, &block);
    let mut out = u;
    for _ in 1..iterations.max(1) {
        u = hmac_sha256(password, &u);
        for i in 0..32 {
            out[i] ^= u[i];
        }
    }
    out
}

pub fn hash_password(password: &str, salt: &[u8]) -> String {
    hex::encode(pbkdf2_sha256(password.as_bytes(), salt, PBKDF2_ITERATIONS))
}

pub fn verify_password(password: &str, salt_hex: &str, hash_hex: &str) -> bool {
    let Some(salt) = hex::decode(salt_hex).ok() else { return false };
    let candidate = hash_password(password, &salt);
    if candidate.len() != hash_hex.len() {
        return false;
    }
    candidate.as_bytes().ct_eq(hash_hex.as_bytes()).into()
}

pub fn normalize_username(username: &str) -> String {
    username.trim().to_ascii_lowercase()
}

pub fn valid_username(username: &str) -> bool {
    let n = username.chars().count();
    (2..=40).contains(&n)
        && username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))
}

pub fn valid_role(role: &str) -> bool {
    matches!(role, "owner" | "cfo" | "staff")
}

/// Returns an error code when the new password is not acceptable.
pub fn check_new_password(password: &str, confirm: &str) -> Result<(), &'static str> {
    if password != confirm {
        return Err("password_mismatch");
    }
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err("password_too_short");
    }
    if password.len() > 256 {
        return Err("password_too_long");
    }
    Ok(())
}

// ---------------------------------------------------------------- DER / COSE

/// Convert an ASN.1 DER ECDSA signature (SEQUENCE of two INTEGERs) into the
/// raw 64-byte r||s form WebCrypto expects for ECDSA P-256.
pub fn der_to_p1363(der: &[u8]) -> Option<[u8; 64]> {
    if der.len() == 64 {
        // Some authenticators already return raw signatures.
        return der.try_into().ok();
    }
    let mut i = 0;
    if *der.first()? != 0x30 {
        return None;
    }
    i += 1;
    let mut len = *der.get(i)? as usize;
    i += 1;
    if len & 0x80 != 0 {
        let n = len & 0x7f;
        if n == 0 || n > 2 {
            return None;
        }
        len = 0;
        for _ in 0..n {
            len = (len << 8) | *der.get(i)? as usize;
            i += 1;
        }
    }
    if i + len != der.len() {
        return None;
    }
    let mut out = [0u8; 64];
    for half in 0..2 {
        if *der.get(i)? != 0x02 {
            return None;
        }
        i += 1;
        let l = *der.get(i)? as usize;
        i += 1;
        if l == 0 || l & 0x80 != 0 || i + l > der.len() {
            return None;
        }
        let mut v = &der[i..i + l];
        i += l;
        while v.len() > 1 && v[0] == 0 {
            v = &v[1..];
        }
        if v.len() > 32 {
            return None;
        }
        out[half * 32 + (32 - v.len())..half * 32 + 32].copy_from_slice(v);
    }
    if i != der.len() {
        return None;
    }
    Some(out)
}

fn der_len(n: usize) -> Vec<u8> {
    if n < 0x80 {
        vec![n as u8]
    } else if n < 0x100 {
        vec![0x81, n as u8]
    } else {
        vec![0x82, (n >> 8) as u8, n as u8]
    }
}

fn der_tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![tag];
    v.extend(der_len(body.len()));
    v.extend_from_slice(body);
    v
}

fn der_uint(v: &[u8]) -> Vec<u8> {
    let mut s = v;
    while s.len() > 1 && s[0] == 0 {
        s = &s[1..];
    }
    let mut body = Vec::new();
    if s.first().map(|b| b & 0x80 != 0).unwrap_or(false) {
        body.push(0);
    }
    body.extend_from_slice(s);
    der_tlv(0x02, &body)
}

/// SubjectPublicKeyInfo for an uncompressed P-256 point.
pub fn spki_ec_p256(x: &[u8], y: &[u8]) -> Option<Vec<u8>> {
    if x.len() != 32 || y.len() != 32 {
        return None;
    }
    // SEQUENCE { SEQUENCE { ecPublicKey, prime256v1 }, BIT STRING point }
    let alg = [0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
    let mut point = vec![0x00, 0x04];
    point.extend_from_slice(x);
    point.extend_from_slice(y);
    let mut body = alg.to_vec();
    body.extend(der_tlv(0x03, &point));
    Some(der_tlv(0x30, &body))
}

/// SubjectPublicKeyInfo for an RSA public key (modulus, exponent).
pub fn spki_rsa(n: &[u8], e: &[u8]) -> Vec<u8> {
    let mut rsa = der_uint(n);
    rsa.extend(der_uint(e));
    let rsa = der_tlv(0x30, &rsa);
    let mut bits = vec![0x00];
    bits.extend(rsa);
    let alg = [0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00];
    let mut body = alg.to_vec();
    body.extend(der_tlv(0x03, &bits));
    der_tlv(0x30, &body)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cbor {
    Uint(u64),
    Nint(i64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Cbor>),
    Map(Vec<(Cbor, Cbor)>),
    Bool(bool),
    Null,
    Other,
}

impl Cbor {
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Cbor::Uint(v) => Some(*v as i64),
            Cbor::Nint(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Cbor::Bytes(b) => Some(b),
            _ => None,
        }
    }
    pub fn map_get_int(&self, key: i64) -> Option<&Cbor> {
        match self {
            Cbor::Map(entries) => entries.iter().find(|(k, _)| k.as_int() == Some(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn map_get_text(&self, key: &str) -> Option<&Cbor> {
        match self {
            Cbor::Map(entries) => entries
                .iter()
                .find(|(k, _)| matches!(k, Cbor::Text(t) if t == key))
                .map(|(_, v)| v),
            _ => None,
        }
    }
}

fn cbor_head(data: &[u8], i: &mut usize) -> Option<(u8, u64)> {
    let b = *data.get(*i)?;
    *i += 1;
    let major = b >> 5;
    let info = b & 0x1f;
    let val = match info {
        0..=23 => info as u64,
        24 => {
            let v = *data.get(*i)? as u64;
            *i += 1;
            v
        }
        25 => {
            let v = u16::from_be_bytes(data.get(*i..*i + 2)?.try_into().ok()?) as u64;
            *i += 2;
            v
        }
        26 => {
            let v = u32::from_be_bytes(data.get(*i..*i + 4)?.try_into().ok()?) as u64;
            *i += 4;
            v
        }
        27 => {
            let v = u64::from_be_bytes(data.get(*i..*i + 8)?.try_into().ok()?);
            *i += 8;
            v
        }
        _ => return None,
    };
    Some((major, val))
}

fn cbor_parse(data: &[u8], i: &mut usize, depth: usize) -> Option<Cbor> {
    if depth > 16 {
        return None;
    }
    let start = *i;
    let (major, val) = cbor_head(data, i)?;
    match major {
        0 => Some(Cbor::Uint(val)),
        1 => Some(Cbor::Nint(-1 - (val as i64))),
        2 => {
            let n = val as usize;
            let b = data.get(*i..*i + n)?.to_vec();
            *i += n;
            Some(Cbor::Bytes(b))
        }
        3 => {
            let n = val as usize;
            let s = std::str::from_utf8(data.get(*i..*i + n)?).ok()?.to_string();
            *i += n;
            Some(Cbor::Text(s))
        }
        4 => {
            let mut arr = Vec::new();
            for _ in 0..val {
                arr.push(cbor_parse(data, i, depth + 1)?);
            }
            Some(Cbor::Array(arr))
        }
        5 => {
            let mut entries = Vec::new();
            for _ in 0..val {
                let k = cbor_parse(data, i, depth + 1)?;
                let v = cbor_parse(data, i, depth + 1)?;
                entries.push((k, v));
            }
            Some(Cbor::Map(entries))
        }
        6 => cbor_parse(data, i, depth + 1),
        7 => match data.get(start)? & 0x1f {
            20 => Some(Cbor::Bool(false)),
            21 => Some(Cbor::Bool(true)),
            22 | 23 => Some(Cbor::Null),
            _ => Some(Cbor::Other),
        },
        _ => None,
    }
}

pub fn cbor_decode(data: &[u8]) -> Option<(Cbor, usize)> {
    let mut i = 0;
    let v = cbor_parse(data, &mut i, 0)?;
    Some((v, i))
}

pub struct AttestedCredential {
    pub credential_id: Vec<u8>,
    pub spki: Vec<u8>,
    pub alg: i64,
}

pub struct AuthData {
    pub rp_id_hash: [u8; 32],
    pub flags: u8,
    pub sign_count: u32,
    pub attested: Option<AttestedCredential>,
}

impl AuthData {
    pub fn user_present(&self) -> bool {
        self.flags & 0x01 != 0
    }
    pub fn user_verified(&self) -> bool {
        self.flags & 0x04 != 0
    }
}

pub fn parse_auth_data(data: &[u8]) -> Option<AuthData> {
    if data.len() < 37 {
        return None;
    }
    let rp_id_hash: [u8; 32] = data[..32].try_into().ok()?;
    let flags = data[32];
    let sign_count = u32::from_be_bytes(data[33..37].try_into().ok()?);
    let mut attested = None;
    if flags & 0x40 != 0 {
        if data.len() < 55 {
            return None;
        }
        let id_len = u16::from_be_bytes(data[53..55].try_into().ok()?) as usize;
        let credential_id = data.get(55..55 + id_len)?.to_vec();
        let (cose, _) = cbor_decode(data.get(55 + id_len..)?)?;
        let (spki, alg) = cose_to_spki(&cose)?;
        attested = Some(AttestedCredential { credential_id, spki, alg });
    }
    Some(AuthData { rp_id_hash, flags, sign_count, attested })
}

pub fn cose_to_spki(cose: &Cbor) -> Option<(Vec<u8>, i64)> {
    let kty = cose.map_get_int(1)?.as_int()?;
    let alg = cose.map_get_int(3)?.as_int()?;
    match (kty, alg) {
        (2, -7) => {
            let crv = cose.map_get_int(-1)?.as_int()?;
            if crv != 1 {
                return None;
            }
            let x = cose.map_get_int(-2)?.as_bytes()?;
            let y = cose.map_get_int(-3)?.as_bytes()?;
            Some((spki_ec_p256(x, y)?, alg))
        }
        (3, -257) => {
            let n = cose.map_get_int(-1)?.as_bytes()?;
            let e = cose.map_get_int(-2)?.as_bytes()?;
            Some((spki_rsa(n, e), alg))
        }
        _ => None,
    }
}

/// Extract authData from an attestationObject.
pub fn attestation_auth_data(att_obj: &[u8]) -> Option<Vec<u8>> {
    let (v, _) = cbor_decode(att_obj)?;
    v.map_get_text("authData")?.as_bytes().map(|b| b.to_vec())
}

// ---------------------------------------------------------------- client data

pub fn allowed_origin(origin: &str) -> bool {
    matches!(origin, "https://supplyshocktreasury.com" | "https://www.supplyshocktreasury.com")
        || origin == "http://localhost:8080"
        || origin == "http://127.0.0.1:8080"
        || origin.starts_with("http://localhost:")
        || origin.starts_with("http://127.0.0.1:")
}

/// rpId for a ceremony: localhost for local previews, otherwise the site domain.
pub fn rp_id_for_origin(origin: Option<&str>) -> String {
    match origin {
        Some(o) if o.starts_with("http://localhost") => "localhost".into(),
        Some(o) if o.starts_with("http://127.0.0.1") => "127.0.0.1".into(),
        _ => RP_ID.into(),
    }
}

pub fn validate_client_data(
    client_data_json: &[u8],
    expected_type: &str,
    expected_challenge: &str,
) -> Result<String, &'static str> {
    let v: serde_json::Value = serde_json::from_slice(client_data_json).map_err(|_| "bad_client_data")?;
    if v.get("type").and_then(|t| t.as_str()) != Some(expected_type) {
        return Err("bad_type");
    }
    let challenge = v.get("challenge").and_then(|t| t.as_str()).ok_or("missing_challenge")?;
    let a = b64_decode(challenge).ok_or("bad_challenge")?;
    let b = b64_decode(expected_challenge).ok_or("bad_challenge")?;
    if a.is_empty() || a != b {
        return Err("challenge_mismatch");
    }
    let origin = v.get("origin").and_then(|t| t.as_str()).ok_or("missing_origin")?;
    if !allowed_origin(origin) {
        return Err("bad_origin");
    }
    Ok(origin.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbkdf2_matches_known_vectors() {
        // RFC-style known answers for PBKDF2-HMAC-SHA256.
        assert_eq!(
            hex::encode(pbkdf2_sha256(b"password", b"salt", 1)),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        assert_eq!(
            hex::encode(pbkdf2_sha256(b"password", b"salt", 2)),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
        );
        assert_eq!(
            hex::encode(pbkdf2_sha256(b"password", b"salt", 4096)),
            "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
        );
    }

    #[test]
    fn password_hash_and_verify() {
        let salt = [7u8; 16];
        let h = hash_password("correct horse battery", &salt);
        assert!(verify_password("correct horse battery", &hex::encode(salt), &h));
        assert!(!verify_password("correct horse batteru", &hex::encode(salt), &h));
        assert!(!verify_password("correct horse battery", &hex::encode([8u8; 16]), &h));
    }

    #[test]
    fn username_is_case_insensitive_and_password_rules() {
        assert_eq!(normalize_username("  CFO "), "cfo");
        assert_eq!(normalize_username("Cfo"), "cfo");
        assert!(valid_username("cfo"));
        assert!(!valid_username("a"));
        assert!(!valid_username("bad name"));
        assert!(check_new_password("0123456789", "0123456789").is_ok());
        assert_eq!(check_new_password("short", "short"), Err("password_too_short"));
        assert_eq!(check_new_password("0123456789", "0123456788"), Err("password_mismatch"));
    }

    #[test]
    fn der_signature_converts_to_p1363() {
        // r has a leading 0x00 (high bit set), s is short.
        let mut der = vec![0x30, 0x27, 0x02, 0x21, 0x00];
        der.extend_from_slice(&[0x81; 32]);
        der.extend_from_slice(&[0x02, 0x02, 0x01, 0x02]);
        let raw = der_to_p1363(&der).unwrap();
        assert_eq!(&raw[..32], &[0x81; 32]);
        assert_eq!(&raw[32..62], &[0u8; 30]);
        assert_eq!(&raw[62..], &[0x01, 0x02]);
        // Plain 32/32
        let mut der2 = vec![0x30, 0x44, 0x02, 0x20];
        der2.extend_from_slice(&[0x11; 32]);
        der2.extend_from_slice(&[0x02, 0x20]);
        der2.extend_from_slice(&[0x22; 32]);
        let raw2 = der_to_p1363(&der2).unwrap();
        assert_eq!(&raw2[..32], &[0x11; 32]);
        assert_eq!(&raw2[32..], &[0x22; 32]);
        assert!(der_to_p1363(&[0x31, 0x00]).is_none());
        assert!(der_to_p1363(&der2[..der2.len() - 1]).is_none());
    }

    #[test]
    fn client_data_challenge_and_origin_validation() {
        let ch = b64url_encode(&[1, 2, 3, 4]);
        let ok = format!("{{\"type\":\"webauthn.get\",\"challenge\":\"{ch}\",\"origin\":\"https://supplyshocktreasury.com\"}}");
        assert!(validate_client_data(ok.as_bytes(), "webauthn.get", &ch).is_ok());
        assert_eq!(validate_client_data(ok.as_bytes(), "webauthn.create", &ch), Err("bad_type"));
        let other = b64url_encode(&[9, 9, 9]);
        assert_eq!(validate_client_data(ok.as_bytes(), "webauthn.get", &other), Err("challenge_mismatch"));
        let bad = format!("{{\"type\":\"webauthn.get\",\"challenge\":\"{ch}\",\"origin\":\"https://evil.example\"}}");
        assert_eq!(validate_client_data(bad.as_bytes(), "webauthn.get", &ch), Err("bad_origin"));
        assert_eq!(rp_id_for_origin(Some("https://supplyshocktreasury.com")), RP_ID);
        assert_eq!(rp_id_for_origin(Some("http://localhost:8080")), "localhost");
    }

    fn cbor_bstr(b: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        if b.len() < 24 {
            v.push(0x40 | b.len() as u8);
        } else if b.len() < 256 {
            v.push(0x58);
            v.push(b.len() as u8);
        } else {
            v.push(0x59);
            v.extend_from_slice(&(b.len() as u16).to_be_bytes());
        }
        v.extend_from_slice(b);
        v
    }

    #[test]
    fn parses_attestation_and_cose_es256_key() {
        // COSE_Key: {1: 2, 3: -7, -1: 1, -2: x, -3: y}
        let mut cose = vec![0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21];
        cose.extend(cbor_bstr(&[0xaa; 32]));
        cose.push(0x22);
        cose.extend(cbor_bstr(&[0xbb; 32]));
        let cred_id = [0x55u8; 16];
        let mut auth = sha256(RP_ID.as_bytes()).to_vec();
        auth.push(0x45); // UP | UV | AT
        auth.extend_from_slice(&3u32.to_be_bytes());
        auth.extend_from_slice(&[0u8; 16]);
        auth.extend_from_slice(&(cred_id.len() as u16).to_be_bytes());
        auth.extend_from_slice(&cred_id);
        auth.extend_from_slice(&cose);
        let mut att = vec![0xa3];
        att.extend(b"\x63fmt".iter());
        att.extend(b"\x64none");
        att.extend(b"\x67attStmt\xa0");
        att.extend(b"\x68authData");
        att.extend(cbor_bstr(&auth));
        let parsed_auth = attestation_auth_data(&att).unwrap();
        let ad = parse_auth_data(&parsed_auth).unwrap();
        assert!(ad.user_present() && ad.user_verified());
        assert_eq!(ad.sign_count, 3);
        assert_eq!(ad.rp_id_hash, sha256(RP_ID.as_bytes()));
        let att_cred = ad.attested.unwrap();
        assert_eq!(att_cred.credential_id, cred_id);
        assert_eq!(att_cred.alg, -7);
        assert_eq!(att_cred.spki, spki_ec_p256(&[0xaa; 32], &[0xbb; 32]).unwrap());
        // Known SPKI prefix for P-256.
        assert_eq!(&att_cred.spki[..26], &[0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00]);
    }

    #[test]
    fn base64_roundtrip() {
        for n in 0..20 {
            let data: Vec<u8> = (0..n).map(|i| (i * 37) as u8).collect();
            assert_eq!(b64_decode(&b64_encode(&data)).unwrap(), data);
            assert_eq!(b64_decode(&b64url_encode(&data)).unwrap(), data);
        }
    }
}

/// Account-state rules shared by the Worker handlers (kept pure for tests).
#[derive(Debug, Clone, PartialEq)]
pub struct AccountState {
    pub username: String,
    pub role: String,
    pub active: bool,
    pub password_set: bool,
    pub can_use_terminal: bool,
    pub can_customize: bool,
    pub password: Option<String>,
}

/// Public response for check-username. Never reveals whether an unknown or
/// already-configured username exists.
pub fn check_username_status(user: Option<&AccountState>) -> &'static str {
    match user {
        Some(u) if u.active && !u.password_set => "needs_password",
        _ => "password_required",
    }
}

pub fn setup_allowed(user: Option<&AccountState>) -> bool {
    matches!(user, Some(u) if u.active && !u.password_set)
}

pub fn login_allowed(user: Option<&AccountState>, password: &str) -> bool {
    match user {
        Some(u) if u.active && u.password_set => u.password.as_deref() == Some(password),
        _ => false,
    }
}

/// Legacy break-glass role tokens keep terminal access only for the owner token.
pub fn legacy_terminal(role: &str) -> bool {
    role == "owner"
}

#[cfg(test)]
mod flow_tests {
    use super::*;

    fn cfo() -> AccountState {
        AccountState {
            username: "cfo".into(),
            role: "owner".into(),
            active: true,
            password_set: false,
            can_use_terminal: true,
            can_customize: false,
            password: None,
        }
    }

    fn find<'a>(users: &'a [AccountState], typed: &str) -> Option<&'a AccountState> {
        let n = normalize_username(typed);
        users.iter().find(|u| u.username == n)
    }

    #[test]
    fn cfo_first_time_setup_then_login_case_insensitive() {
        let mut users = vec![cfo()];
        for typed in ["CFO", "cfo", "Cfo"] {
            assert_eq!(check_username_status(find(&users, typed)), "needs_password");
        }
        assert_eq!(check_username_status(find(&users, "nobody")), "password_required");
        assert!(setup_allowed(find(&users, "CFO")));
        assert!(check_new_password("first-password-1", "first-password-1").is_ok());
        users[0].password = Some("first-password-1".into());
        users[0].password_set = true;
        // Setup cannot be replayed once a password exists.
        assert!(!setup_allowed(find(&users, "cfo")));
        assert_eq!(check_username_status(find(&users, "CFO")), "password_required");
        assert!(login_allowed(find(&users, "CFO"), "first-password-1"));
        assert!(login_allowed(find(&users, "cfo"), "first-password-1"));
        assert!(!login_allowed(find(&users, "cfo"), "wrong-password"));
    }

    #[test]
    fn terminal_only_for_cfo_account() {
        let c = cfo();
        let staff = AccountState { username: "helper".into(), role: "staff".into(), active: true, password_set: false, can_use_terminal: false, can_customize: false, password: None };
        assert!(c.can_use_terminal);
        assert!(!staff.can_use_terminal);
        assert!(!c.can_customize);
        assert!(legacy_terminal("owner"));
        assert!(!legacy_terminal("staff"));
    }

    #[test]
    fn owner_creates_pending_member_who_sets_password() {
        let mut users = vec![cfo()];
        let owner = &users[0];
        assert_eq!(owner.role, "owner");
        // Owner onboards a member: created pending (password_set = 0), no terminal by default.
        let typed = "NewHire";
        assert!(valid_username(typed));
        users.push(AccountState { username: normalize_username(typed), role: "staff".into(), active: true, password_set: false, can_use_terminal: false, can_customize: false, password: None });
        assert_eq!(check_username_status(find(&users, "newhire")), "needs_password");
        assert!(!login_allowed(find(&users, "newhire"), "anything-here"));
        assert!(setup_allowed(find(&users, "NEWHIRE")));
        let idx = users.iter().position(|u| u.username == "newhire").unwrap();
        users[idx].password = Some("member-password".into());
        users[idx].password_set = true;
        assert!(login_allowed(find(&users, "NewHire"), "member-password"));
        assert!(!users[idx].can_use_terminal);
        // Reset password returns the member to pending and blocks the old password.
        users[idx].password = None;
        users[idx].password_set = false;
        assert!(!login_allowed(find(&users, "newhire"), "member-password"));
        assert_eq!(check_username_status(find(&users, "newhire")), "needs_password");
        // Disabled accounts cannot set up or sign in.
        users[idx].active = false;
        assert!(!setup_allowed(find(&users, "newhire")));
        assert_eq!(check_username_status(find(&users, "newhire")), "password_required");
    }
}
