//! Role-based access control. Tokens are compared as SHA-256 digests.

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Owner,
    Cfo,
    Staff,
    Investor,
    Anonymous,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Cfo => "cfo",
            Role::Staff => "staff",
            Role::Investor => "investor",
            Role::Anonymous => "anonymous",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Role::Owner => "Jonathan B. Roberts",
            Role::Cfo => "Chief Financial Officer",
            Role::Staff => "Operations Coordinator",
            Role::Investor => "Investor",
            Role::Anonymous => "Anonymous",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Role::Owner => "Founder & CEO",
            Role::Cfo => "CFO",
            Role::Staff => "Operations Coordinator",
            Role::Investor => "Investor",
            Role::Anonymous => "",
        }
    }
}

pub fn sha256_hex(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

pub fn constant_time_eq_hex(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

pub fn role_from_bearer(
    bearer: Option<&str>,
    owner_token: &str,
    cfo_token: &str,
    staff_token: &str,
) -> Role {
    let Some(token) = bearer else {
        return Role::Anonymous;
    };
    if token.is_empty() {
        return Role::Anonymous;
    }
    let presented = sha256_hex(token);
    if !owner_token.is_empty() && constant_time_eq_hex(&presented, &sha256_hex(owner_token)) {
        return Role::Owner;
    }
    if !cfo_token.is_empty() && constant_time_eq_hex(&presented, &sha256_hex(cfo_token)) {
        return Role::Cfo;
    }
    if !staff_token.is_empty() && constant_time_eq_hex(&presented, &sha256_hex(staff_token)) {
        return Role::Staff;
    }
    Role::Anonymous
}

pub fn parse_bearer(header: Option<&str>) -> Option<&str> {
    let value = header?.trim();
    value.strip_prefix("Bearer ").map(str::trim).filter(|s| !s.is_empty())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    InvestorWrite,
    InvestorReadAdmin,
    SanctionsAdmin,
    SanctionsClear,
    Documents,
    Chat,
    Timesheets,
    TimesheetEdit,
    SettingsWrite,
    Mercury,
    PayerLookup,
    Assistant,
    AuditRead,
}

pub fn allows(role: Role, permission: Permission) -> bool {
    match permission {
        Permission::SanctionsClear | Permission::SettingsWrite => role == Role::Owner,
        Permission::Mercury | Permission::PayerLookup => matches!(role, Role::Owner | Role::Cfo),
        Permission::InvestorWrite
        | Permission::InvestorReadAdmin
        | Permission::SanctionsAdmin
        | Permission::Documents
        | Permission::Chat
        | Permission::Timesheets
        | Permission::Assistant
        | Permission::AuditRead => matches!(role, Role::Owner | Role::Cfo | Role::Staff),
        Permission::TimesheetEdit => matches!(role, Role::Owner | Role::Cfo),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rbac_matrix() {
        assert!(allows(Role::Owner, Permission::SanctionsClear));
        assert!(!allows(Role::Cfo, Permission::SanctionsClear));
        assert!(!allows(Role::Staff, Permission::SanctionsClear));
        assert!(allows(Role::Cfo, Permission::Mercury));
        assert!(!allows(Role::Staff, Permission::Mercury));
        assert!(allows(Role::Staff, Permission::Chat));
        assert!(!allows(Role::Anonymous, Permission::Documents));
        assert!(allows(Role::Owner, Permission::TimesheetEdit));
        assert!(!allows(Role::Staff, Permission::TimesheetEdit));
    }

    #[test]
    fn bearer_maps_to_role() {
        let role = role_from_bearer(Some("owner-secret"), "owner-secret", "cfo-secret", "staff-secret");
        assert_eq!(role, Role::Owner);
        let role = role_from_bearer(Some("nope"), "owner-secret", "cfo-secret", "staff-secret");
        assert_eq!(role, Role::Anonymous);
    }
}
