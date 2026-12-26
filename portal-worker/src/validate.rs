//! Strict field validators used by every portal endpoint.

use crate::dates::parse_iso_date;

const XRPL_ALPHABET: &str = "rpshnaf39wBUDNEGHJKLM4PQRST7VWXYZ2bcdeCg65jkm8oFqi1tuvAxyz";

pub fn trim_len(value: &str, min: usize, max: usize) -> Option<String> {
    let trimmed = value.trim();
    let len = trimmed.chars().count();
    if len < min || len > max {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn valid_email(value: &str) -> Option<String> {
    let email = value.trim().to_ascii_lowercase();
    if email.len() < 6 || email.len() > 254 {
        return None;
    }
    let (local, domain) = email.split_once('@')?;
    if local.is_empty() || domain.is_empty() || local.len() > 64 {
        return None;
    }
    if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
        return None;
    }
    if email.contains(' ') || email.contains("..") {
        return None;
    }
    let ok = email
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '_' | '%' | '+' | '-'));
    ok.then_some(email)
}

pub fn valid_iso_date(value: &str) -> Option<String> {
    parse_iso_date(value.trim()).map(|_| value.trim().to_string())
}

pub fn valid_sst_amount(value: &str) -> Option<String> {
    let amount = value.trim();
    if amount.is_empty() || amount.len() > 32 {
        return None;
    }
    if amount.starts_with('.') || amount.ends_with('.') || amount.starts_with('-') {
        return None;
    }
    let mut dots = 0;
    if !amount.chars().all(|c| {
        if c == '.' {
            dots += 1;
            dots <= 1
        } else {
            c.is_ascii_digit()
        }
    }) {
        return None;
    }
    let parsed: f64 = amount.parse().ok()?;
    if parsed <= 0.0 {
        return None;
    }
    Some(amount.to_string())
}

pub fn valid_xrpl_address(value: &str) -> Option<String> {
    let addr = value.trim();
    if !(25..=35).contains(&addr.len()) || !addr.starts_with('r') {
        return None;
    }
    if !addr.chars().all(|c| XRPL_ALPHABET.contains(c)) {
        return None;
    }
    Some(addr.to_string())
}

/// Wallet identifiers accepted by the sanctions hook: XRPL r-address or other
/// published crypto identifiers (BTC, ETH, etc.).
pub fn valid_wallet_identifier(value: &str) -> Option<String> {
    let addr = value.trim();
    if addr.len() < 20 || addr.len() > 128 {
        return None;
    }
    if valid_xrpl_address(addr).is_some() {
        return Some(addr.to_string());
    }
    let ok = addr.chars().all(|c| c.is_ascii_alphanumeric());
    ok.then_some(addr.to_string())
}

pub fn valid_tranche(value: Option<i64>) -> Result<Option<i64>, &'static str> {
    match value {
        None => Ok(None),
        Some(1 | 2 | 3) => Ok(value),
        Some(_) => Err("tranche"),
    }
}

pub fn valid_direction(value: &str) -> Option<&'static str> {
    match value.trim() {
        "inbound" => Some("inbound"),
        "outbound" => Some("outbound"),
        _ => None,
    }
}

pub fn valid_source_list(value: &str) -> Option<&'static str> {
    match value.trim() {
        "OFAC_SDN" => Some("OFAC_SDN"),
        "FBI_IC3" => Some("FBI_IC3"),
        "MANUAL_BLOCKLIST" => Some("MANUAL_BLOCKLIST"),
        _ => None,
    }
}

pub fn valid_token(value: &str) -> Option<String> {
    let token = value.trim();
    if token.len() < 40 || token.len() > 64 {
        return None;
    }
    if !token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    Some(token.to_string())
}

pub fn valid_id(value: &str) -> Option<String> {
    let id = value.trim();
    if id.len() < 4 || id.len() > 80 {
        return None;
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some(id.to_string())
}

pub fn valid_chat_body(value: &str) -> Option<String> {
    trim_len(value, 1, 2000)
}

pub fn valid_prompt(value: &str) -> Option<String> {
    trim_len(value, 1, 4000)
}

pub fn valid_payer_name(value: &str) -> Option<String> {
    trim_len(value, 1, 200)
}

pub fn normalize_address(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.starts_with("0x") || trimmed.starts_with("0X") {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xrpl_and_email_and_amount() {
        assert!(valid_xrpl_address("rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA").is_some());
        assert!(valid_xrpl_address("not-a-wallet").is_none());
        assert_eq!(
            valid_email(" Jane@Example.COM ").as_deref(),
            Some("jane@example.com")
        );
        assert!(valid_sst_amount("4000").is_some());
        assert!(valid_sst_amount("0").is_none());
        assert!(valid_sst_amount("-1").is_none());
    }
}
