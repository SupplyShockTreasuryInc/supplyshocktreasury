// Username/password login, sessions, WebAuthn passkeys, and Team Accounts.
// Included from runtime.rs.

use super::*;
use crate::portal_auth as pa;

#[wasm_bindgen::prelude::wasm_bindgen(inline_js = r#"
export async function sst_verify_signature(alg, spki, sig, data) {
  try {
    const a = alg === -7
      ? { name: "ECDSA", namedCurve: "P-256" }
      : { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" };
    const key = await crypto.subtle.importKey("spki", spki, a, false, ["verify"]);
    const p = alg === -7 ? { name: "ECDSA", hash: "SHA-256" } : { name: "RSASSA-PKCS1-v1_5" };
    return await crypto.subtle.verify(p, key, sig, data);
  } catch (e) {
    return false;
  }
}
export function sst_now_iso() { return new Date().toISOString(); }
export function sst_iso_after(ms) { return new Date(Date.now() + ms).toISOString(); }
"#)]
extern "C" {
    #[wasm_bindgen::prelude::wasm_bindgen(catch)]
    async fn sst_verify_signature(alg: i32, spki: &[u8], sig: &[u8], data: &[u8]) -> std::result::Result<JsValue, JsValue>;
    fn sst_now_iso() -> String;
    fn sst_iso_after(ms: f64) -> String;
}

pub(super) fn iso_now() -> String {
    sst_now_iso()
}

pub(super) fn iso_after(ms: i64) -> String {
    sst_iso_after(ms as f64)
}

pub(super) fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).map_err(|_| Error::RustError("rng".into()))?;
    Ok(b)
}

#[derive(Debug, Clone)]
pub(super) struct Principal {
    pub(super) role: Role,
    user_id: Option<String>,
    username: String,
    display_name: String,
    email: String,
    can_use_terminal: bool,
    can_customize: bool,
    session_hash: Option<String>,
}

impl Principal {
    fn anonymous() -> Self {
        Principal {
            role: Role::Anonymous,
            user_id: None,
            username: String::new(),
            display_name: String::new(),
            email: String::new(),
            can_use_terminal: false,
            can_customize: false,
            session_hash: None,
        }
    }
    fn signed_in(&self) -> bool {
        matches!(self.role, Role::Owner | Role::Cfo | Role::Staff)
    }
    fn user_json(&self) -> Value {
        json!({
            "id": self.user_id,
            "username": self.username,
            "display_name": self.display_name,
            "email": self.email,
            "role": self.role.as_str(),
            "can_use_terminal": self.can_use_terminal,
            "can_customize": self.can_customize,
        })
    }
}

pub(super) fn role_from_str(s: &str) -> Role {
    match s {
        "owner" => Role::Owner,
        "cfo" => Role::Cfo,
        "staff" => Role::Staff,
        _ => Role::Anonymous,
    }
}

#[derive(Deserialize)]
struct SessionUserRow {
    user_id: String,
    username: String,
    display_name: String,
    email: Option<String>,
    role: String,
    can_use_terminal: i64,
    can_customize: i64,
    active: i64,
    expires_at: String,
}

#[derive(Deserialize, Clone)]
struct UserRow {
    id: String,
    username: String,
    display_name: String,
    email: Option<String>,
    role: String,
    can_use_terminal: i64,
    can_customize: i64,
    password_hash: Option<String>,
    password_salt: Option<String>,
    password_set: i64,
    active: i64,
}

impl UserRow {
    fn state(&self) -> pa::AccountState {
        pa::AccountState {
            username: self.username.clone(),
            role: self.role.clone(),
            active: self.active == 1,
            password_set: self.password_set == 1,
            can_use_terminal: self.can_use_terminal == 1,
            can_customize: self.can_customize == 1,
            password: None,
        }
    }
    fn principal(&self, session_hash: Option<String>) -> Principal {
        Principal {
            role: role_from_str(&self.role),
            user_id: Some(self.id.clone()),
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            email: self.email.clone().unwrap_or_default(),
            can_use_terminal: self.can_use_terminal == 1,
            can_customize: self.can_customize == 1,
            session_hash,
        }
    }
}

const USER_COLS: &str = "id, username, display_name, email, role, can_use_terminal, can_customize, password_hash, password_salt, password_set, active";

pub(super) async fn find_user(db: &crate::replica::Db, username: &str) -> Result<Option<UserRow>> {
    let n = pa::normalize_username(username);
    if n.is_empty() || n.len() > 80 {
        return Ok(None);
    }
    db.prepare(format!("SELECT {USER_COLS} FROM portal_users WHERE username = ?1"))
        .bind(&[n.into()])?
        .first::<UserRow>(None)
        .await
}

pub(super) fn bearer_of(req: &Request) -> Option<String> {
    let header = req.headers().get("Authorization").ok().flatten();
    parse_bearer(header.as_deref()).map(|s| s.to_string())
}

/// Resolve the caller: a portal session token first, then legacy break-glass role tokens.
pub(super) async fn resolve_principal(req: &Request, env: &Env, db: &crate::replica::Db) -> Result<Principal> {
    let Some(token) = bearer_of(req) else {
        return Ok(Principal::anonymous());
    };
    let hash = sha256_hex(&token);
    let row = db
        .prepare(
            "SELECT s.user_id AS user_id, u.username AS username, u.display_name AS display_name, u.email AS email, u.role AS role,              u.can_use_terminal AS can_use_terminal, u.can_customize AS can_customize, u.active AS active, s.expires_at AS expires_at              FROM portal_sessions s JOIN portal_users u ON u.id = s.user_id WHERE s.token_hash = ?1",
        )
        .bind(&[hash.clone().into()])?
        .first::<SessionUserRow>(None)
        .await
        .unwrap_or(None);
    if let Some(r) = row {
        let now = iso_now();
        if r.active == 1 && r.expires_at.as_str() > now.as_str() {
            // Rolling 30-day session.
            let _ = db
                .prepare("UPDATE portal_sessions SET last_seen_at = ?1, expires_at = ?2 WHERE token_hash = ?3")
                .bind(&[now.into(), iso_after(pa::SESSION_TTL_MS).into(), hash.clone().into()])?
                .run()
                .await;
            return Ok(Principal {
                role: role_from_str(&r.role),
                user_id: Some(r.user_id),
                username: r.username,
                display_name: r.display_name,
                email: r.email.unwrap_or_default(),
                can_use_terminal: r.can_use_terminal == 1,
                can_customize: r.can_customize == 1,
                session_hash: Some(hash),
            });
        }
        return Ok(Principal::anonymous());
    }
    let role = actor_role(req, env);
    if matches!(role, Role::Owner | Role::Cfo | Role::Staff) {
        return Ok(Principal {
            role,
            user_id: None,
            username: format!("legacy-{}", role.as_str()),
            display_name: role.display_name().to_string(),
            email: String::new(),
            can_use_terminal: pa::legacy_terminal(role.as_str()),
            can_customize: role == Role::Staff,
            session_hash: None,
        });
    }
    Ok(Principal::anonymous())
}

pub(super) async fn create_session(db: &crate::replica::Db, user_id: &str) -> Result<String> {
    let token = generate_token().map_err(|_| Error::RustError("rng".into()))?;
    let now = iso_now();
    db.prepare("DELETE FROM portal_sessions WHERE expires_at <= ?1")
        .bind(&[now.clone().into()])?
        .run()
        .await?;
    db.prepare("INSERT INTO portal_sessions (token_hash, user_id, expires_at, created_at, last_seen_at) VALUES (?1, ?2, ?3, ?4, ?5)")
        .bind(&[
            sha256_hex(&token).into(),
            user_id.into(),
            iso_after(pa::SESSION_TTL_MS).into(),
            now.clone().into(),
            now.into(),
        ])?
        .run()
        .await?;
    Ok(token)
}

pub(super) async fn audit_user(db: &crate::replica::Db, p: &Principal, action: &str, target: &str, summary: &str, ip: &str) -> Result<()> {
    let id = random_id("aud_").unwrap_or_else(|_| "aud_fallback".into());
    let actor = if p.username.is_empty() { p.role.display_name().to_string() } else { p.username.clone() };
    db.prepare(
        "INSERT INTO portal_audit_log (id, actor, role, action, target, summary, client_ip, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(&[
        id.into(),
        actor.into(),
        p.role.as_str().into(),
        action.into(),
        target.into(),
        summary.into(),
        ip.into(),
        now_iso().into(),
    ])?
    .run()
    .await?;
    Ok(())
}

pub(super) fn err(status: u16, code: &str) -> Result<Response> {
    json_response(status, json!({"error": code}), None)
}

// ------------------------------------------------------------ password auth

#[derive(Deserialize)]
struct UsernameBody {
    #[serde(default)]
    username: String,
}

pub(super) async fn auth_check_username(req: &mut Request, db: &crate::replica::Db) -> Result<Response> {
    let body = match read_json::<UsernameBody>(req, 4096).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let user = find_user(db, &body.username).await?;
    let state = user.as_ref().map(|u| u.state());
    let status = pa::check_username_status(state.as_ref());
    if status == "needs_password" {
        let display = user.map(|u| u.display_name).unwrap_or_default();
        json_response(200, json!({"status": status, "display_name": display}), None)
    } else {
        json_response(200, json!({"status": status}), None)
    }
}

#[derive(Deserialize)]
struct SetupBody {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    confirm_password: String,
}

pub(super) async fn set_password(db: &crate::replica::Db, user_id: &str, password: &str) -> Result<()> {
    let salt = random_bytes::<16>()?;
    let hash = pa::hash_password(password, &salt);
    db.prepare("UPDATE portal_users SET password_hash = ?1, password_salt = ?2, password_set = 1, updated_at = ?3 WHERE id = ?4")
        .bind(&[hash.into(), hex::encode(salt).into(), iso_now().into(), user_id.into()])?
        .run()
        .await?;
    Ok(())
}

pub(super) async fn auth_setup_password(req: &mut Request, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let body = match read_json::<SetupBody>(req, 4096).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let user = find_user(db, &body.username).await?;
    let state = user.as_ref().map(|u| u.state());
    if !pa::setup_allowed(state.as_ref()) {
        return err(400, "setup_not_available");
    }
    if let Err(code) = pa::check_new_password(&body.password, &body.confirm_password) {
        return err(400, code);
    }
    let user = user.unwrap();
    // Guard against a concurrent setup: only flip a still-pending account.
    let salt = random_bytes::<16>()?;
    let hash = pa::hash_password(&body.password, &salt);
    db.prepare("UPDATE portal_users SET password_hash = ?1, password_salt = ?2, password_set = 1, updated_at = ?3 WHERE id = ?4 AND password_set = 0")
        .bind(&[hash.into(), hex::encode(salt).into(), iso_now().into(), user.id.clone().into()])?
        .run()
        .await?;
    let fresh = find_user(db, &user.username).await?;
    let Some(fresh) = fresh else { return err(400, "setup_not_available") };
    if fresh.password_hash.as_deref() != Some(hex::encode(pa::pbkdf2_sha256(body.password.as_bytes(), &salt, pa::PBKDF2_ITERATIONS)).as_str()) {
        return err(400, "setup_not_available");
    }
    let token = create_session(db, &fresh.id).await?;
    let p = fresh.principal(None);
    audit_user(db, &p, "password_setup", &fresh.username, "first-time password set", ip).await?;
    json_response(200, json!({"ok": true, "token": token, "user": p.user_json()}), None)
}

#[derive(Deserialize)]
struct LoginBody {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
}

pub(super) async fn auth_login(req: &mut Request, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let body = match read_json::<LoginBody>(req, 4096).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let user = find_user(db, &body.username).await?;
    let ok = match &user {
        Some(u) if u.active == 1 && u.password_set == 1 => {
            let salt = u.password_salt.clone().unwrap_or_default();
            let hash = u.password_hash.clone().unwrap_or_default();
            !hash.is_empty() && pa::verify_password(&body.password, &salt, &hash)
        }
        _ => {
            // Spend similar time so timing does not reveal account state.
            let _ = pa::hash_password(&body.password, &[0u8; 16]);
            false
        }
    };
    if !ok {
        let anon = Principal::anonymous();
        let _ = audit_user(db, &anon, "login_failed", &pa::normalize_username(&body.username), "bad username or password", ip).await;
        return err(401, "invalid_credentials");
    }
    let user = user.unwrap();
    let token = create_session(db, &user.id).await?;
    let p = user.principal(None);
    audit_user(db, &p, "login", &user.username, "password sign-in", ip).await?;
    json_response(200, json!({"ok": true, "token": token, "user": p.user_json()}), None)
}

pub(super) async fn auth_logout(req: &Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let p = resolve_principal(req, env, db).await?;
    if let Some(h) = &p.session_hash {
        db.prepare("DELETE FROM portal_sessions WHERE token_hash = ?1")
            .bind(&[h.clone().into()])?
            .run()
            .await?;
        audit_user(db, &p, "logout", &p.username, "signed out", ip).await?;
    }
    json_response(200, json!({"ok": true}), None)
}

#[derive(Deserialize)]
struct ChangePasswordBody {
    #[serde(default)]
    current_password: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    confirm_password: String,
}

pub(super) async fn auth_change_password(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let p = resolve_principal(req, env, db).await?;
    let Some(uid) = p.user_id.clone() else { return err(401, "unauthorized") };
    let body = match read_json::<ChangePasswordBody>(req, 4096).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let user = find_user(db, &p.username).await?;
    let Some(user) = user else { return err(401, "unauthorized") };
    let salt = user.password_salt.clone().unwrap_or_default();
    let hash = user.password_hash.clone().unwrap_or_default();
    if !pa::verify_password(&body.current_password, &salt, &hash) {
        return err(401, "invalid_credentials");
    }
    if let Err(code) = pa::check_new_password(&body.password, &body.confirm_password) {
        return err(400, code);
    }
    set_password(db, &uid, &body.password).await?;
    // Revoke other sessions, keep the current one.
    if let Some(h) = &p.session_hash {
        db.prepare("DELETE FROM portal_sessions WHERE user_id = ?1 AND token_hash <> ?2")
            .bind(&[uid.clone().into(), h.clone().into()])?
            .run()
            .await?;
    }
    audit_user(db, &p, "password_change", &p.username, "password changed", ip).await?;
    json_response(200, json!({"ok": true}), None)
}

// ------------------------------------------------------------ passkeys

pub(super) async fn store_challenge(db: &crate::replica::Db, user_id: Option<&str>, kind: &str) -> Result<String> {
    let challenge = pa::b64url_encode(&random_bytes::<32>()?);
    let now = iso_now();
    db.prepare("DELETE FROM portal_webauthn_challenges WHERE expires_at <= ?1")
        .bind(&[now.clone().into()])?
        .run()
        .await?;
    db.prepare("INSERT INTO portal_webauthn_challenges (challenge, user_id, kind, expires_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5)")
        .bind(&[
            challenge.clone().into(),
            user_id.map(|s| JsValue::from_str(s)).unwrap_or(JsValue::NULL),
            kind.into(),
            iso_after(pa::CHALLENGE_TTL_MS).into(),
            now.into(),
        ])?
        .run()
        .await?;
    Ok(challenge)
}

#[derive(Deserialize)]
struct ChallengeRow {
    challenge: String,
    user_id: Option<String>,
    kind: String,
    expires_at: String,
}

/// Look up and consume a challenge (single use).
pub(super) async fn take_challenge(db: &crate::replica::Db, challenge: &str, kind: &str) -> Result<Option<ChallengeRow>> {
    let row = db
        .prepare("SELECT challenge, user_id, kind, expires_at FROM portal_webauthn_challenges WHERE challenge = ?1")
        .bind(&[challenge.into()])?
        .first::<ChallengeRow>(None)
        .await?;
    db.prepare("DELETE FROM portal_webauthn_challenges WHERE challenge = ?1")
        .bind(&[challenge.into()])?
        .run()
        .await?;
    Ok(row.filter(|r| r.kind == kind && r.expires_at.as_str() > iso_now().as_str()))
}

#[derive(Deserialize)]
struct PasskeyRow {
    credential_id: String,
    user_id: String,
    public_key_spki_b64: String,
    alg: i64,
    sign_count: i64,
    label: Option<String>,
    created_at: String,
}

pub(super) async fn user_passkeys(db: &crate::replica::Db, user_id: &str) -> Result<Vec<PasskeyRow>> {
    db.prepare("SELECT credential_id, user_id, public_key_spki_b64, alg, sign_count, label, created_at FROM portal_passkeys WHERE user_id = ?1 ORDER BY created_at")
        .bind(&[user_id.into()])?
        .all()
        .await?
        .results::<PasskeyRow>()
}

pub(super) async fn passkey_register_options(req: &Request, env: &Env, db: &crate::replica::Db) -> Result<Response> {
    let p = resolve_principal(req, env, db).await?;
    let Some(uid) = p.user_id.clone() else { return err(401, "unauthorized") };
    let origin = req.headers().get("Origin").ok().flatten();
    let rp_id = pa::rp_id_for_origin(origin.as_deref());
    let challenge = store_challenge(db, Some(&uid), "register").await?;
    let existing = user_passkeys(db, &uid).await?;
    let exclude: Vec<Value> = existing
        .iter()
        .map(|k| json!({"type": "public-key", "id": k.credential_id}))
        .collect();
    json_response(
        200,
        json!({
            "challenge": challenge,
            "rp": {"id": rp_id, "name": pa::RP_NAME},
            "user": {
                "id": pa::b64url_encode(uid.as_bytes()),
                "name": p.username,
                "displayName": p.display_name,
            },
            "pubKeyCredParams": [
                {"type": "public-key", "alg": -7},
                {"type": "public-key", "alg": -257}
            ],
            "timeout": 120000,
            "attestation": "none",
            "excludeCredentials": exclude,
            "authenticatorSelection": {
                "residentKey": "preferred",
                "requireResidentKey": false,
                "userVerification": "required"
            }
        }),
        None,
    )
}

#[derive(Deserialize)]
struct RegisterVerifyBody {
    #[serde(default)]
    credential_id: String,
    #[serde(default)]
    client_data_json: String,
    #[serde(default)]
    attestation_object: String,
    #[serde(default)]
    public_key: Option<String>,
    #[serde(default)]
    public_key_alg: Option<i64>,
    #[serde(default)]
    label: Option<String>,
}

pub(super) fn challenge_from_client_data(bytes: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    v.get("challenge")?.as_str().map(|s| s.to_string())
}

pub(super) async fn passkey_register_verify(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let p = resolve_principal(req, env, db).await?;
    let Some(uid) = p.user_id.clone() else { return err(401, "unauthorized") };
    let body = match read_json::<RegisterVerifyBody>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(client_data) = pa::b64_decode(&body.client_data_json) else { return err(400, "bad_client_data") };
    let Some(challenge) = challenge_from_client_data(&client_data) else { return err(400, "bad_client_data") };
    let Some(stored) = take_challenge(db, &challenge, "register").await? else { return err(400, "challenge_invalid") };
    if stored.user_id.as_deref() != Some(uid.as_str()) {
        return err(400, "challenge_invalid");
    }
    let origin = match pa::validate_client_data(&client_data, "webauthn.create", &stored.challenge) {
        Ok(o) => o,
        Err(code) => return err(400, code),
    };
    let rp_id = pa::rp_id_for_origin(Some(&origin));
    let Some(att) = pa::b64_decode(&body.attestation_object) else { return err(400, "bad_attestation") };
    let Some(auth_bytes) = pa::attestation_auth_data(&att) else { return err(400, "bad_attestation") };
    let Some(auth) = pa::parse_auth_data(&auth_bytes) else { return err(400, "bad_auth_data") };
    if auth.rp_id_hash != pa::sha256(rp_id.as_bytes()) {
        return err(400, "bad_rp_id");
    }
    if !auth.user_present() || !auth.user_verified() {
        return err(400, "user_verification_required");
    }
    // Prefer the key parsed from the attestation; fall back to the browser's getPublicKey().
    let (spki_b64, alg, cred_id) = match auth.attested {
        Some(a) => (pa::b64_encode(&a.spki), a.alg, pa::b64url_encode(&a.credential_id)),
        None => {
            let Some(pk) = body.public_key.clone() else { return err(400, "missing_public_key") };
            let Some(alg) = body.public_key_alg else { return err(400, "missing_public_key") };
            if alg != -7 && alg != -257 {
                return err(400, "unsupported_algorithm");
            }
            (pk, alg, body.credential_id.clone())
        }
    };
    if cred_id.is_empty() || (!body.credential_id.is_empty() && pa::b64_decode(&body.credential_id) != pa::b64_decode(&cred_id)) {
        return err(400, "credential_mismatch");
    }
    if pa::b64_decode(&spki_b64).map(|b| b.is_empty()).unwrap_or(true) {
        return err(400, "missing_public_key");
    }
    let label = body.label.clone().unwrap_or_else(|| "Passkey".into());
    let label: String = label.chars().take(60).collect();
    db.prepare(
        "INSERT OR REPLACE INTO portal_passkeys (credential_id, user_id, public_key_spki_b64, alg, sign_count, label, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(&[
        cred_id.clone().into(),
        uid.into(),
        spki_b64.into(),
        (alg as f64).into(),
        (auth.sign_count as f64).into(),
        label.into(),
        iso_now().into(),
    ])?
    .run()
    .await?;
    audit_user(db, &p, "passkey_register", &p.username, "passkey added", ip).await?;
    json_response(200, json!({"ok": true, "credential_id": cred_id}), None)
}

pub(super) async fn passkey_login_options(req: &mut Request, db: &crate::replica::Db) -> Result<Response> {
    let body = match read_json::<UsernameBody>(req, 4096).await? {
        Ok(v) => v,
        Err(_) => UsernameBody { username: String::new() },
    };
    let origin = req.headers().get("Origin").ok().flatten();
    let rp_id = pa::rp_id_for_origin(origin.as_deref());
    let mut allow: Vec<Value> = Vec::new();
    let mut uid: Option<String> = None;
    if !body.username.trim().is_empty() {
        if let Some(u) = find_user(db, &body.username).await? {
            if u.active == 1 {
                for k in user_passkeys(db, &u.id).await? {
                    allow.push(json!({"type": "public-key", "id": k.credential_id}));
                }
                uid = Some(u.id);
            }
        }
    }
    let challenge = store_challenge(db, uid.as_deref(), "login").await?;
    json_response(
        200,
        json!({
            "challenge": challenge,
            "rpId": rp_id,
            "timeout": 120000,
            "userVerification": "required",
            "allowCredentials": allow,
        }),
        None,
    )
}

#[derive(Deserialize)]
struct LoginVerifyBody {
    #[serde(default)]
    credential_id: String,
    #[serde(default)]
    client_data_json: String,
    #[serde(default)]
    authenticator_data: String,
    #[serde(default)]
    signature: String,
}

pub(super) async fn passkey_login_verify(req: &mut Request, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let body = match read_json::<LoginVerifyBody>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(client_data) = pa::b64_decode(&body.client_data_json) else { return err(400, "bad_client_data") };
    let Some(challenge) = challenge_from_client_data(&client_data) else { return err(400, "bad_client_data") };
    let Some(stored) = take_challenge(db, &challenge, "login").await? else { return err(401, "challenge_invalid") };
    let origin = match pa::validate_client_data(&client_data, "webauthn.get", &stored.challenge) {
        Ok(o) => o,
        Err(_) => return err(401, "passkey_rejected"),
    };
    let rp_id = pa::rp_id_for_origin(Some(&origin));
    let cred_id = pa::b64url_encode(&pa::b64_decode(&body.credential_id).unwrap_or_default());
    let key = db
        .prepare("SELECT credential_id, user_id, public_key_spki_b64, alg, sign_count, label, created_at FROM portal_passkeys WHERE credential_id = ?1")
        .bind(&[cred_id.clone().into()])?
        .first::<PasskeyRow>(None)
        .await?;
    let Some(key) = key else { return err(401, "passkey_rejected") };
    if let Some(expected_user) = &stored.user_id {
        if expected_user != &key.user_id {
            return err(401, "passkey_rejected");
        }
    }
    let Some(auth_bytes) = pa::b64_decode(&body.authenticator_data) else { return err(401, "passkey_rejected") };
    let Some(auth) = pa::parse_auth_data(&auth_bytes) else { return err(401, "passkey_rejected") };
    if auth.rp_id_hash != pa::sha256(rp_id.as_bytes()) || !auth.user_present() || !auth.user_verified() {
        return err(401, "passkey_rejected");
    }
    let Some(sig) = pa::b64_decode(&body.signature) else { return err(401, "passkey_rejected") };
    let Some(spki) = pa::b64_decode(&key.public_key_spki_b64) else { return err(401, "passkey_rejected") };
    let sig_for_verify = if key.alg == -7 {
        match pa::der_to_p1363(&sig) {
            Some(raw) => raw.to_vec(),
            None => return err(401, "passkey_rejected"),
        }
    } else {
        sig
    };
    let mut signed = auth_bytes.clone();
    signed.extend_from_slice(&pa::sha256(&client_data));
    let verified = sst_verify_signature(key.alg as i32, &spki, &sig_for_verify, &signed)
        .await
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !verified {
        return err(401, "passkey_rejected");
    }
    let new_count = auth.sign_count as i64;
    if key.sign_count > 0 && new_count > 0 && new_count <= key.sign_count {
        return err(401, "passkey_rejected");
    }
    let user = db
        .prepare(format!("SELECT {USER_COLS} FROM portal_users WHERE id = ?1"))
        .bind(&[key.user_id.clone().into()])?
        .first::<UserRow>(None)
        .await?;
    let Some(user) = user.filter(|u| u.active == 1) else { return err(401, "passkey_rejected") };
    db.prepare("UPDATE portal_passkeys SET sign_count = ?1 WHERE credential_id = ?2")
        .bind(&[(new_count as f64).into(), cred_id.into()])?
        .run()
        .await?;
    let token = create_session(db, &user.id).await?;
    let p = user.principal(None);
    audit_user(db, &p, "login_passkey", &user.username, "passkey sign-in", ip).await?;
    json_response(200, json!({"ok": true, "token": token, "user": p.user_json()}), None)
}

pub(super) async fn passkey_list(req: &Request, env: &Env, db: &crate::replica::Db) -> Result<Response> {
    let p = resolve_principal(req, env, db).await?;
    let Some(uid) = p.user_id.clone() else {
        if p.signed_in() {
            return json_response(200, json!({"ok": true, "passkeys": []}), None);
        }
        return err(401, "unauthorized");
    };
    let keys = user_passkeys(db, &uid).await?;
    let list: Vec<Value> = keys
        .iter()
        .map(|k| json!({"credential_id": k.credential_id, "label": k.label, "created_at": k.created_at}))
        .collect();
    json_response(200, json!({"ok": true, "passkeys": list}), None)
}

pub(super) async fn passkey_remove(req: &Request, env: &Env, db: &crate::replica::Db, ip: &str, id: &str) -> Result<Response> {
    let p = resolve_principal(req, env, db).await?;
    let Some(uid) = p.user_id.clone() else { return err(401, "unauthorized") };
    let cred = pa::b64url_encode(&pa::b64_decode(id).unwrap_or_default());
    db.prepare("DELETE FROM portal_passkeys WHERE credential_id = ?1 AND user_id = ?2")
        .bind(&[cred.into(), uid.into()])?
        .run()
        .await?;
    audit_user(db, &p, "passkey_remove", &p.username, "passkey removed", ip).await?;
    json_response(200, json!({"ok": true}), None)
}

// ------------------------------------------------------------ team accounts

pub(super) async fn require_owner(req: &Request, env: &Env, db: &crate::replica::Db) -> Result<std::result::Result<Principal, Response>> {
    let p = resolve_principal(req, env, db).await?;
    if p.role == Role::Owner {
        Ok(Ok(p))
    } else if p.signed_in() {
        Ok(Err(err(403, "forbidden")?))
    } else {
        Ok(Err(err(401, "unauthorized")?))
    }
}

#[derive(Deserialize)]
struct UserListRow {
    id: String,
    username: String,
    display_name: String,
    email: Option<String>,
    role: String,
    can_use_terminal: i64,
    can_customize: i64,
    password_set: i64,
    active: i64,
    created_at: String,
    passkey_count: i64,
}

pub(super) async fn users_list(req: &Request, env: &Env, db: &crate::replica::Db) -> Result<Response> {
    if let Err(resp) = require_owner(req, env, db).await? {
        return Ok(resp);
    }
    let rows: Vec<UserListRow> = db
        .prepare(
            "SELECT u.id, u.username, u.display_name, u.email, u.role, u.can_use_terminal, u.can_customize, u.password_set, u.active, u.created_at,              (SELECT COUNT(*) FROM portal_passkeys k WHERE k.user_id = u.id) AS passkey_count              FROM portal_users u ORDER BY u.created_at, u.username",
        )
        .all()
        .await?
        .results()?;
    let users: Vec<Value> = rows
        .iter()
        .map(|u| {
            json!({
                "id": u.id,
                "username": u.username,
                "display_name": u.display_name,
                "email": u.email,
                "role": u.role,
                "can_use_terminal": u.can_use_terminal == 1,
                "can_customize": u.can_customize == 1,
                "password_set": u.password_set == 1,
                "active": u.active == 1,
                "passkey_count": u.passkey_count,
                "created_at": u.created_at,
            })
        })
        .collect();
    json_response(200, json!({"ok": true, "users": users}), None)
}

#[derive(Deserialize)]
struct CreateUserBody {
    #[serde(default)]
    username: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    can_use_terminal: Option<bool>,
    #[serde(default)]
    can_customize: Option<bool>,
}

pub(super) async fn users_create(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let owner = match require_owner(req, env, db).await? {
        Ok(p) => p,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<CreateUserBody>(req, 4096).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let username = pa::normalize_username(&body.username);
    if !pa::valid_username(&username) {
        return err(400, "invalid_username");
    }
    let role = body.role.clone().unwrap_or_else(|| "staff".into()).to_ascii_lowercase();
    if !pa::valid_role(&role) {
        return err(400, "invalid_role");
    }
    if find_user(db, &username).await?.is_some() {
        return err(409, "username_taken");
    }
    let display = body
        .display_name
        .clone()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| body.username.trim().to_string());
    let display: String = display.chars().take(80).collect();
    let email = body.email.clone().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let id = random_id("usr_").map_err(|_| Error::RustError("rng".into()))?;
    let now = iso_now();
    db.prepare(
        "INSERT INTO portal_users (id, username, display_name, email, role, can_use_terminal, can_customize, password_hash, password_salt, password_set, active, created_at, updated_at)          VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, NULL, 0, 1, ?8, ?9)",
    )
    .bind(&[
        id.clone().into(),
        username.clone().into(),
        display.into(),
        email.map(|e| JsValue::from_str(&e)).unwrap_or(JsValue::NULL),
        role.into(),
        (if body.can_use_terminal.unwrap_or(false) { 1.0 } else { 0.0 }).into(),
        (if body.can_customize.unwrap_or(false) { 1.0 } else { 0.0 }).into(),
        now.clone().into(),
        now.into(),
    ])?
    .run()
    .await?;
    audit_user(db, &owner, "user_create", &username, "team account created (pending password setup)", ip).await?;
    json_response(201, json!({"ok": true, "id": id, "username": username, "password_set": false}), None)
}

#[derive(Deserialize)]
struct PatchUserBody {
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    can_use_terminal: Option<bool>,
    #[serde(default)]
    can_customize: Option<bool>,
    #[serde(default)]
    active: Option<bool>,
    #[serde(default)]
    reset_password: Option<bool>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
}

pub(super) async fn users_patch(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str, id: &str) -> Result<Response> {
    let owner = match require_owner(req, env, db).await? {
        Ok(p) => p,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<PatchUserBody>(req, 4096).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let target = db
        .prepare(format!("SELECT {USER_COLS} FROM portal_users WHERE id = ?1"))
        .bind(&[id.into()])?
        .first::<UserRow>(None)
        .await?;
    let Some(target) = target else { return err(404, "not_found") };
    let is_self = owner.user_id.as_deref() == Some(target.id.as_str());
    if let Some(role) = &body.role {
        let role = role.to_ascii_lowercase();
        if !pa::valid_role(&role) {
            return err(400, "invalid_role");
        }
        if is_self && role != "owner" {
            return err(400, "cannot_demote_self");
        }
        db.prepare("UPDATE portal_users SET role = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[role.into(), iso_now().into(), target.id.clone().into()])?
            .run()
            .await?;
    }
    if let Some(v) = body.can_use_terminal {
        db.prepare("UPDATE portal_users SET can_use_terminal = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[(if v { 1.0 } else { 0.0 }).into(), iso_now().into(), target.id.clone().into()])?
            .run()
            .await?;
    }
    if let Some(v) = body.can_customize {
        db.prepare("UPDATE portal_users SET can_customize = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[(if v { 1.0 } else { 0.0 }).into(), iso_now().into(), target.id.clone().into()])?
            .run()
            .await?;
    }
    if let Some(v) = body.active {
        if is_self && !v {
            return err(400, "cannot_disable_self");
        }
        db.prepare("UPDATE portal_users SET active = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[(if v { 1.0 } else { 0.0 }).into(), iso_now().into(), target.id.clone().into()])?
            .run()
            .await?;
        if !v {
            db.prepare("DELETE FROM portal_sessions WHERE user_id = ?1")
                .bind(&[target.id.clone().into()])?
                .run()
                .await?;
        }
    }
    if let Some(name) = body.display_name.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        db.prepare("UPDATE portal_users SET display_name = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[name.chars().take(80).collect::<String>().into(), iso_now().into(), target.id.clone().into()])?
            .run()
            .await?;
    }
    if let Some(email) = &body.email {
        let e = email.trim().to_string();
        db.prepare("UPDATE portal_users SET email = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[if e.is_empty() { JsValue::NULL } else { JsValue::from_str(&e) }, iso_now().into(), target.id.clone().into()])?
            .run()
            .await?;
    }
    if body.reset_password == Some(true) {
        db.prepare("UPDATE portal_users SET password_hash = NULL, password_salt = NULL, password_set = 0, updated_at = ?1 WHERE id = ?2")
            .bind(&[iso_now().into(), target.id.clone().into()])?
            .run()
            .await?;
        db.prepare("DELETE FROM portal_sessions WHERE user_id = ?1")
            .bind(&[target.id.clone().into()])?
            .run()
            .await?;
    }
    audit_user(db, &owner, "user_update", &target.username, "team account updated", ip).await?;
    json_response(200, json!({"ok": true}), None)
}

pub(super) async fn whoami_principal(req: &Request, env: &Env, db: &crate::replica::Db) -> Result<Response> {
    let p = resolve_principal(req, env, db).await?;
    if p.signed_in() {
        let passkeys = match &p.user_id {
            Some(uid) => user_passkeys(db, uid).await.map(|k| k.len()).unwrap_or(0),
            None => 0,
        };
        json_response(
            200,
            json!({
                "ok": true,
                "role": p.role.as_str(),
                "display_name": p.display_name,
                "title": p.role.title(),
                "username": p.username,
                "email": p.email,
                "user_id": p.user_id,
                "can_use_terminal": p.can_use_terminal,
                "can_customize": p.can_customize,
                "passkey_count": passkeys,
                "account": p.user_id.is_some(),
            }),
            None,
        )
    } else {
        err(401, "unauthorized")
    }
}
