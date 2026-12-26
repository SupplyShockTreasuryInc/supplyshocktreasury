//! JSON request bodies. Every struct denies unknown fields.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewRequest {
    pub token: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInvestorRequest {
    pub full_name: String,
    pub email: String,
    pub closing_date: String,
    pub sst_amount: String,
    pub tranche: Option<i64>,
    pub wallet_address: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInvestorRequest {
    pub full_name: Option<String>,
    pub email: Option<String>,
    pub closing_date: Option<String>,
    pub sst_amount: Option<String>,
    pub tranche: Option<i64>,
    pub wallet_address: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmptyBody {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenRequest {
    pub wallet_address: String,
    pub direction: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WatchlistAddRequest {
    pub address: String,
    pub source_list: String,
    pub label: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WatchlistSyncRequest {
    pub source_list: String,
    pub addresses: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClearFreezeRequest {
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferRequest {
    pub investor_id: Option<String>,
    pub wallet_address: String,
    pub direction: String,
    pub amount: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatPostRequest {
    pub body: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClockInRequest {
    pub worker_name: String,
    pub worker_age: Option<i64>,
    pub school_in_session: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClockOutRequest {
    pub timesheet_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimesheetEditRequest {
    pub login_at: Option<String>,
    pub logout_at: Option<String>,
    pub worker_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsUpdateRequest {
    pub zoom_url: Option<String>,
    pub sheets_embed_url: Option<String>,
    pub owner_alert_email: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayerLookupRequest {
    pub payer_name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssistantRequest {
    pub prompt: String,
}

pub fn parse_json<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, &'static str> {
    serde_json::from_slice(bytes).map_err(|_| "invalid_json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deny_unknown_fields_on_create() {
        let raw = br#"{"full_name":"Jane","email":"jane@example.com","closing_date":"2027-03-15","sst_amount":"4000","extra":true}"#;
        assert!(parse_json::<CreateInvestorRequest>(raw).is_err());
    }

    #[test]
    fn accepts_known_create_fields() {
        let raw = br#"{"full_name":"Jane","email":"jane@example.com","closing_date":"2027-03-15","sst_amount":"4000","tranche":1}"#;
        let parsed: CreateInvestorRequest = parse_json(raw).unwrap();
        assert_eq!(parsed.full_name, "Jane");
    }

    #[test]
    fn malformed_json_rejected() {
        assert!(parse_json::<ViewRequest>(br#"{"token":"#).is_err());
    }
}
