//! Cloudflare Worker fetch handler. Compiled only for wasm32.

use crate::alabama::evaluate_shift;
use crate::dates::{unlock_at_ct, unlock_at_utc, unlock_date_from_closing};
use crate::firewall::{match_route, param, BodyKind};
use crate::models::*;
use crate::rate_limit::{evaluate, limit_for};
use crate::rbac::{allows, parse_bearer, role_from_bearer, sha256_hex, Permission, Role};
use crate::sanctions::{can_clear, decide, load_seed, FreezeDecision, WatchIndex};
use crate::tokens::{generate_token, hash_token, random_id};
use crate::validate::*;
use crate::{ISSUER, PRIVATE_LINK_PREFIX, WATCHLIST_SEED};
use serde::Deserialize;
use serde_json::{json, Value};
use worker::*;
use wasm_bindgen::JsValue;

mod auth_routes;
use auth_routes::*;

const ALLOWED_ORIGIN: &str = "https://supplyshocktreasury.com";

#[event(start)]
fn start() {
    console_error_panic_hook::set_once();
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    match handle(req, env).await {
        Ok(resp) => Ok(resp),
        Err(_) => json_response(500, json!({"error": "unavailable"}), None),
    }
}

async fn handle(mut req: Request, env: Env) -> Result<Response> {
    let method = req.method().to_string();
    let path = req.path();
    let origin = req.headers().get("Origin").ok().flatten();

    let Some(matched) = match_route(&method, &path) else {
        return not_found(origin.as_deref());
    };

    if method.eq_ignore_ascii_case("OPTIONS") {
        return cors_preflight(origin.as_deref());
    }

    let ip = client_ip(&req);
    // If both databases are unavailable for the limiter, keep serving so reads
    // can still fall back to DB_BACKUP instead of failing the whole request.
    match enforce_rate_limit(&env, &ip, &method, &path).await {
        Ok(Some(resp)) => return with_cors(resp, origin.as_deref()),
        Ok(None) => {}
        Err(_) => {}
    }

    if matched.route.body != BodyKind::None {
        if let Some(len) = content_length(&req) {
            if len > matched.route.max_bytes {
                return with_cors(
                    json_response(413, json!({"error": "payload_too_large"}), None)?,
                    origin.as_deref(),
                );
            }
        }
    }

    let db = crate::replica::Db::open(&env)?;
    let _ = ensure_watchlist_seeded(&db).await;

    let resp = dispatch(&mut req, &env, &db, &matched.route.pattern, &matched.params, &ip).await?;
    with_cors(resp, origin.as_deref())
}

async fn dispatch(
    req: &mut Request,
    env: &Env,
    db: &crate::replica::Db,
    pattern: &str,
    params: &[(String, String)],
    ip: &str,
) -> Result<Response> {
    match (req.method().to_string().as_str(), pattern) {
        ("POST", "/api/portal/view") => view_investor(req, db).await,
        ("POST", "/api/portal/investors") => create_investor(req, env, db, ip).await,
        ("GET", "/api/portal/investors") => list_investors(req, env, db, ip).await,
        ("POST", "/api/portal/investors/:id/rotate") => {
            rotate_investor(req, env, db, ip, param(params, "id").unwrap_or("")).await
        }
        ("POST", "/api/portal/investors/:id/revoke") => {
            revoke_investor(req, env, db, ip, param(params, "id").unwrap_or("")).await
        }
        ("POST", "/api/portal/investors/:id/update") => {
            update_investor(req, env, db, ip, param(params, "id").unwrap_or("")).await
        }
        ("POST", "/api/portal/sanctions/screen") => screen_wallet(req, env, db, ip).await,
        ("GET", "/api/portal/sanctions/watchlist") => list_watchlist(req, env, db, ip).await,
        ("POST", "/api/portal/sanctions/watchlist") => add_watchlist(req, env, db, ip).await,
        ("POST", "/api/portal/sanctions/watchlist/remove") => remove_watchlist(req, env, db, ip).await,
        ("POST", "/api/portal/sanctions/watchlist/sync") => sync_watchlist(req, env, db, ip).await,
        ("GET", "/api/portal/sanctions/log") => list_sanctions_log(req, env, db, ip).await,
        ("GET", "/api/portal/sanctions/frozen") => list_frozen(req, env, db, ip).await,
        ("POST", "/api/portal/sanctions/:id/clear") => {
            clear_freeze(req, env, db, ip, param(params, "id").unwrap_or("")).await
        }
        ("POST", "/api/portal/transfers") => create_transfer(req, env, db, ip).await,
        ("GET", "/api/portal/documents") => list_documents(req, env, db, ip).await,
        ("POST", "/api/portal/documents") => upload_document(req, env, db, ip).await,
        ("GET", "/api/portal/documents/:id") => {
            get_document(req, env, db, ip, param(params, "id").unwrap_or("")).await
        }
        ("DELETE", "/api/portal/documents/:id") => {
            delete_document(req, env, db, ip, param(params, "id").unwrap_or("")).await
        }
        ("GET", "/api/portal/chat") => list_chat(req, env, db, ip).await,
        ("POST", "/api/portal/chat") => post_chat(req, env, db, ip).await,
        ("GET", "/api/portal/timesheets") => list_timesheets(req, env, db, ip).await,
        ("POST", "/api/portal/timesheets/clock-in") => clock_in(req, env, db, ip).await,
        ("POST", "/api/portal/timesheets/clock-out") => clock_out(req, env, db, ip).await,
        ("POST", "/api/portal/timesheets/:id/edit") => {
            edit_timesheet(req, env, db, ip, param(params, "id").unwrap_or("")).await
        }
        ("GET", "/api/portal/settings") => get_settings(req, env, db, ip).await,
        ("GET", "/api/portal/me") => whoami(req, env, db).await,
        ("POST", "/api/portal/settings") => update_settings(req, env, db, ip).await,
        ("GET", "/api/portal/mercury/accounts") => mercury_accounts(req, env, db, ip).await,
        ("GET", "/api/portal/mercury/transactions") => mercury_transactions(req, env, db, ip).await,
        ("POST", "/api/portal/payments/lookup") => payer_lookup(req, env, db, ip).await,
        ("POST", "/api/portal/assistant") => assistant(req, env, db, ip).await,
        ("GET", "/api/portal/audit") => list_audit(req, env, db, ip).await,
        ("POST", "/api/portal/auth/check-username") => auth_check_username(req, db).await,
        ("POST", "/api/portal/auth/setup-password") => auth_setup_password(req, db, ip).await,
        ("POST", "/api/portal/auth/login") => auth_login(req, db, ip).await,
        ("POST", "/api/portal/auth/logout") => auth_logout(req, env, db, ip).await,
        ("POST", "/api/portal/auth/change-password") => auth_change_password(req, env, db, ip).await,
        ("POST", "/api/portal/auth/passkey/register/options") => passkey_register_options(req, env, db).await,
        ("POST", "/api/portal/auth/passkey/register/verify") => passkey_register_verify(req, env, db, ip).await,
        ("POST", "/api/portal/auth/passkey/login/options") => passkey_login_options(req, db).await,
        ("POST", "/api/portal/auth/passkey/login/verify") => passkey_login_verify(req, db, ip).await,
        ("GET", "/api/portal/auth/passkeys") => passkey_list(req, env, db).await,
        ("DELETE", "/api/portal/auth/passkeys/:id") => passkey_remove(req, env, db, ip, param(params, "id").unwrap_or("")).await,
        ("GET", "/api/portal/users") => users_list(req, env, db).await,
        ("POST", "/api/portal/users") => users_create(req, env, db, ip).await,
        ("PATCH", "/api/portal/users/:id") => users_patch(req, env, db, ip, param(params, "id").unwrap_or("")).await,
        _ => not_found(None),
    }
}

fn client_ip(req: &Request) -> String {
    req.headers()
        .get("CF-Connecting-IP")
        .ok()
        .flatten()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "0.0.0.0".to_string())
}

fn content_length(req: &Request) -> Option<usize> {
    req.headers()
        .get("Content-Length")
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
}

fn now_iso() -> String {
    Date::now().to_string()
}

fn now_ms() -> i64 {
    Date::now().as_millis() as i64
}

async fn enforce_rate_limit(env: &Env, ip: &str, method: &str, path: &str) -> Result<Option<Response>> {
    let db = crate::replica::Db::open(&env)?;
    let key = sha256_hex(&format!("ip:{ip}"));
    let limit = limit_for(method, path);
    let now = now_ms();
    let cutoff = now - limit.window_ms;
    db.prepare("DELETE FROM rate_limits WHERE key = ?1 AND ts <= ?2")
        .bind(&[key.clone().into(), (cutoff as f64).into()])?
        .run()
        .await?;
    let rows: Vec<TsRow> = db
        .prepare("SELECT ts FROM rate_limits WHERE key = ?1")
        .bind(&[key.clone().into()])?
        .all()
        .await?
        .results()?;
    let existing: Vec<i64> = rows.into_iter().map(|r| r.ts).collect();
    let (decision, kept) = evaluate(&existing, now, limit);
    if !decision.allowed {
        let mut resp = json_response(429, json!({"error": "rate_limited"}), None)?;
        resp.headers_mut()
            .set("Retry-After", &decision.retry_after_secs.to_string())?;
        return Ok(Some(resp));
    }
    db.prepare("DELETE FROM rate_limits WHERE key = ?1")
        .bind(&[key.clone().into()])?
        .run()
        .await?;
    for ts in kept {
        db.prepare("INSERT INTO rate_limits (key, ts) VALUES (?1, ?2)")
            .bind(&[key.clone().into(), (ts as f64).into()])?
            .run()
            .await?;
    }
    Ok(None)
}

#[derive(Deserialize)]
struct TsRow {
    ts: i64,
}

async fn read_json<T: for<'de> Deserialize<'de>>(req: &mut Request, max: usize) -> Result<std::result::Result<T, Response>> {
    let ctype = req
        .headers()
        .get("Content-Type")
        .ok()
        .flatten()
        .unwrap_or_default();
    if !ctype.to_ascii_lowercase().starts_with("application/json") {
        return Ok(Err(json_response(400, json!({"error": "invalid_content_type"}), None)?));
    }
    let bytes = req.bytes().await?;
    if bytes.len() > max {
        return Ok(Err(json_response(413, json!({"error": "payload_too_large"}), None)?));
    }
    match parse_json::<T>(&bytes) {
        Ok(v) => Ok(Ok(v)),
        Err(_) => Ok(Err(json_response(400, json!({"error": "invalid_json"}), None)?)),
    }
}

fn secrets(env: &Env) -> (String, String, String) {
    let owner = env.secret("PORTAL_OWNER_TOKEN").map(|s| s.to_string()).unwrap_or_default();
    let cfo = env.secret("PORTAL_CFO_TOKEN").map(|s| s.to_string()).unwrap_or_default();
    let staff = env.secret("PORTAL_STAFF_TOKEN").map(|s| s.to_string()).unwrap_or_default();
    (owner, cfo, staff)
}

fn actor_role(req: &Request, env: &Env) -> Role {
    let (owner, cfo, staff) = secrets(env);
    let header = req.headers().get("Authorization").ok().flatten();
    role_from_bearer(parse_bearer(header.as_deref()), &owner, &cfo, &staff)
}

async fn require(req: &Request, env: &Env, db: &crate::replica::Db, ip: &str, perm: Permission) -> Result<std::result::Result<Role, Response>> {
    let role = resolve_principal(req, env, db).await?.role;
    if allows(role, perm) {
        Ok(Ok(role))
    } else {
        audit(db, role, "admin_denied", perm_name(perm), "denied", ip).await?;
        Ok(Err(json_response(401, json!({"error": "unauthorized"}), None)?))
    }
}

fn perm_name(perm: Permission) -> &'static str {
    match perm {
        Permission::InvestorWrite => "investor_write",
        Permission::InvestorReadAdmin => "investor_read",
        Permission::SanctionsAdmin => "sanctions_admin",
        Permission::SanctionsClear => "sanctions_clear",
        Permission::Documents => "documents",
        Permission::Chat => "chat",
        Permission::Timesheets => "timesheets",
        Permission::TimesheetEdit => "timesheet_edit",
        Permission::SettingsWrite => "settings_write",
        Permission::Mercury => "mercury",
        Permission::PayerLookup => "payer_lookup",
        Permission::Assistant => "assistant",
        Permission::AuditRead => "audit_read",
    }
}

async fn audit(db: &crate::replica::Db, role: Role, action: &str, target: &str, summary: &str, ip: &str) -> Result<()> {
    let id = random_id("aud_").unwrap_or_else(|_| "aud_fallback".into());
    db.prepare(
        "INSERT INTO portal_audit_log (id, actor, role, action, target, summary, client_ip, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(&[
        id.into(),
        role.display_name().into(),
        role.as_str().into(),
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

async fn load_index(db: &crate::replica::Db) -> Result<WatchIndex> {
    let mut index = load_seed(WATCHLIST_SEED);
    #[derive(Deserialize)]
    struct Row {
        address: String,
        source_list: String,
    }
    let rows: Vec<Row> = db
        .prepare("SELECT address, source_list FROM sanctions_watchlist")
        .all()
        .await?
        .results()?;
    for row in rows {
        index.insert(&row.address, &row.source_list);
    }
    Ok(index)
}

async fn ensure_watchlist_seeded(db: &crate::replica::Db) -> Result<()> {
    #[derive(Deserialize)]
    struct CountRow {
        n: i64,
    }
    let count = db
        .prepare("SELECT COUNT(*) as n FROM sanctions_watchlist")
        .first::<CountRow>(None)
        .await?
        .map(|r| r.n)
        .unwrap_or(0);
    if count > 0 {
        return Ok(());
    }
    if let Ok(seed) = serde_json::from_str::<crate::sanctions::SeedFile>(WATCHLIST_SEED) {
        for entry in seed.entries {
            let id = random_id("wl_").unwrap_or_else(|_| format!("wl_{}", sha256_hex(&entry.address)));
            let _ = db
                .prepare(
                    "INSERT OR IGNORE INTO sanctions_watchlist
                     (id, address, address_norm, source_list, label, created_at, created_by)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .bind(&[
                    id.into(),
                    entry.address.clone().into(),
                    normalize_address(&entry.address).into(),
                    entry.source_list.into(),
                    "".into(),
                    now_iso().into(),
                    "seed".into(),
                ])?
                .run()
                .await;
        }
    }
    Ok(())
}

struct FreezeRecord {
    id: String,
}

async fn freeze_wallet(
    env: &Env,
    db: &crate::replica::Db,
    address: &str,
    direction: &str,
    source_list: &str,
    endpoint: &str,
    role: Role,
    ip: &str,
    investor_id: Option<&str>,
    transfer_id: Option<&str>,
) -> Result<FreezeRecord> {
    let id = random_id("frz_").unwrap_or_else(|_| "frz_fallback".into());
    db.prepare(
        "INSERT INTO sanctions_log
         (id, wallet_address, direction, source_list, endpoint, actor, client_ip, investor_id, transfer_id, status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'FROZEN_SANCTIONS', ?10)",
    )
    .bind(&[
        id.clone().into(),
        address.into(),
        direction.into(),
        source_list.into(),
        endpoint.into(),
        role.as_str().into(),
        ip.into(),
        investor_id.unwrap_or("").into(),
        transfer_id.unwrap_or("").into(),
        now_iso().into(),
    ])?
    .run()
    .await?;
    if let Some(inv) = investor_id {
        db.prepare("UPDATE investors SET status = 'FROZEN_SANCTIONS', freeze_id = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[id.clone().into(), now_iso().into(), inv.into()])?
            .run()
            .await?;
    }
    send_owner_alert(env, db, address, direction, source_list, &id).await?;
    Ok(FreezeRecord { id })
}

async fn send_owner_alert(
    env: &Env,
    db: &crate::replica::Db,
    address: &str,
    direction: &str,
    source_list: &str,
    freeze_id: &str,
) -> Result<()> {
    let api_key = match env.secret("RESEND_API_KEY") {
        Ok(s) => s.to_string(),
        Err(_) => return Ok(()),
    };
    let to = setting_or(db, env, "owner_alert_email", "OWNER_ALERT_EMAIL", "cfo@supplyshocktreasury.com").await?;
    let from = env
        .var("ALERT_FROM_EMAIL")
        .map(|v| v.to_string())
        .unwrap_or_else(|_| "alerts@supplyshocktreasury.com".to_string());
    let body = json!({
        "from": from,
        "to": [to],
        "subject": "SST sanctions freeze",
        "text": format!(
            "A wallet matched a sanctions watchlist and the transaction was frozen.\nFreeze ID: {freeze_id}\nAddress: {address}\nDirection: {direction}\nSource list: {source_list}\nNo funds or tokens will move until the owner clears this freeze."
        )
    });
    let headers = Headers::new();
    headers.set("Authorization", &format!("Bearer {api_key}"))?;
    headers.set("Content-Type", "application/json")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post);
    init.with_headers(headers);
    init.with_body(Some(body.to_string().into()));
    let outbound = Request::new_with_init("https://api.resend.com/emails", &init)?;
    let _ = Fetch::Request(outbound).send().await;
    Ok(())
}

async fn setting_or(db: &crate::replica::Db, env: &Env, key: &str, var: &str, default: &str) -> Result<String> {
    #[derive(Deserialize)]
    struct Row {
        value: String,
    }
    if let Some(row) = db
        .prepare("SELECT value FROM portal_settings WHERE key = ?1")
        .bind(&[key.into()])?
        .first::<Row>(None)
        .await?
    {
        if !row.value.is_empty() {
            return Ok(row.value);
        }
    }
    Ok(env.var(var).map(|v| v.to_string()).unwrap_or_else(|_| default.to_string()))
}

async fn screen_or_freeze(
    env: &Env,
    db: &crate::replica::Db,
    address: &str,
    direction: &str,
    endpoint: &str,
    role: Role,
    ip: &str,
    investor_id: Option<&str>,
    transfer_id: Option<&str>,
) -> Result<Option<Response>> {
    let index = load_index(db).await?;
    match decide(&index, address) {
        FreezeDecision::Clear => Ok(None),
        FreezeDecision::Freeze { source_list } => {
            let freeze = freeze_wallet(
                env, db, address, direction, &source_list, endpoint, role, ip, investor_id, transfer_id,
            )
            .await?;
            Ok(Some(json_response(
                403,
                json!({"error": "frozen_sanctions", "freeze_id": freeze.id}),
                None,
            )?))
        }
    }
}

async fn view_investor(req: &mut Request, db: &crate::replica::Db) -> Result<Response> {
    let body = match read_json::<ViewRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(token) = valid_token(&body.token) else {
        return json_response(404, json!({"ok": false, "error": "not_found"}), None);
    };
    let hash = hash_token(&token);
    #[derive(Deserialize)]
    struct Row {
        full_name: String,
        closing_date: String,
        unlock_date: String,
        sst_amount: String,
        tranche: Option<i64>,
        wallet_address: Option<String>,
        status: String,
    }
    let row = db
        .prepare(
            "SELECT full_name, closing_date, unlock_date, sst_amount, tranche, wallet_address, status
             FROM investors WHERE token_hash = ?1 AND revoked_at IS NULL",
        )
        .bind(&[hash.into()])?
        .first::<Row>(None)
        .await?;
    let Some(row) = row else {
        return json_response(404, json!({"ok": false, "error": "not_found"}), None);
    };
    if row.status != "active" {
        return json_response(404, json!({"ok": false, "error": "not_found"}), None);
    }
    let display = row.full_name.split_whitespace().next().unwrap_or("Investor");
    json_response(
        200,
        json!({
            "ok": true,
            "display_name": display,
            "closing_date": row.closing_date,
            "unlock_date": row.unlock_date,
            "unlock_at": unlock_at_utc(&row.unlock_date),
            "unlock_at_ct": unlock_at_ct(&row.unlock_date),
            "sst_amount": row.sst_amount,
            "tranche": row.tranche,
            "wallet_address": row.wallet_address,
            "issuer": ISSUER,
            "server_now": now_iso()
        }),
        None,
    )
}

async fn create_investor(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::InvestorWrite).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<CreateInvestorRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(full_name) = trim_len(&body.full_name, 1, 200) else {
        return bad_request();
    };
    let Some(email) = valid_email(&body.email) else {
        return bad_request();
    };
    let Some(closing_date) = valid_iso_date(&body.closing_date) else {
        return bad_request();
    };
    let Some(sst_amount) = valid_sst_amount(&body.sst_amount) else {
        return bad_request();
    };
    let tranche = match valid_tranche(body.tranche) {
        Ok(v) => v,
        Err(_) => return bad_request(),
    };
    let wallet = match body.wallet_address.as_deref() {
        None | Some("") => None,
        Some(w) => match valid_xrpl_address(w) {
            Some(v) => Some(v),
            None => return bad_request(),
        },
    };
    if let Some(addr) = wallet.as_deref() {
        if let Some(resp) = screen_or_freeze(
            env, db, addr, "inbound", "/api/portal/investors", role, ip, None, None,
        )
        .await?
        {
            return Ok(resp);
        }
    }
    let Some(unlock_date) = unlock_date_from_closing(&closing_date) else {
        return bad_request();
    };
    let token = generate_token().map_err(|_| Error::RustError("rng".into()))?;
    let id = random_id("inv_").map_err(|_| Error::RustError("rng".into()))?;
    let now = now_iso();
    db.prepare(
        "INSERT INTO investors
         (id, full_name, email, closing_date, unlock_date, sst_amount, tranche, wallet_address, token_hash, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'active', ?10, ?11)",
    )
    .bind(&[
        id.clone().into(),
        full_name.clone().into(),
        email.clone().into(),
        closing_date.clone().into(),
        unlock_date.clone().into(),
        sst_amount.clone().into(),
        tranche.map(|n| (n as f64).into()).unwrap_or(JsValue::NULL),
        wallet.clone().map(JsValue::from).unwrap_or(JsValue::NULL),
        hash_token(&token).into(),
        now.clone().into(),
        now.clone().into(),
    ])?
    .run()
    .await?;
    audit(db, role, "create_investor", &id, "created investor", ip).await?;
    json_response(
        201,
        json!({
            "ok": true,
            "investor": {
                "id": id,
                "full_name": full_name,
                "email": email,
                "closing_date": closing_date,
                "unlock_date": unlock_date,
                "sst_amount": sst_amount,
                "tranche": tranche,
                "wallet_address": wallet,
                "status": "active",
                "created_at": now
            },
            "private_link": format!("{PRIVATE_LINK_PREFIX}{token}")
        }),
        None,
    )
}

async fn list_investors(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::InvestorReadAdmin).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    #[derive(Deserialize, serde::Serialize)]
    struct Row {
        id: String,
        full_name: String,
        email: String,
        closing_date: String,
        unlock_date: String,
        sst_amount: String,
        tranche: Option<i64>,
        wallet_address: Option<String>,
        status: String,
        created_at: String,
    }
    let rows: Vec<Row> = db
        .prepare(
            "SELECT id, full_name, email, closing_date, unlock_date, sst_amount, tranche, wallet_address, status, created_at
             FROM investors ORDER BY created_at DESC",
        )
        .all()
        .await?
        .results()?;
    audit(db, role, "list_investors", "", "listed investors", ip).await?;
    json_response(200, json!({"ok": true, "investors": rows_to_json_investors(rows)}), None)
}

fn rows_to_json_investors(rows: Vec<impl serde::Serialize>) -> Value {
    serde_json::to_value(rows).unwrap_or(json!([]))
}

async fn rotate_investor(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str, id: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::InvestorWrite).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let _ = read_json::<EmptyBody>(req, 64 * 1024).await?;
    let Some(id) = valid_id(id) else { return bad_request(); };
    if investor_frozen(db, &id).await? {
        return json_response(403, json!({"error": "frozen_sanctions"}), None);
    }
    let token = generate_token().map_err(|_| Error::RustError("rng".into()))?;
    db.prepare("UPDATE investors SET token_hash = ?1, token_rotated_at = ?2, updated_at = ?2 WHERE id = ?3 AND status = 'active'")
        .bind(&[hash_token(&token).into(), now_iso().into(), id.clone().into()])?
        .run()
        .await?;
    audit(db, role, "rotate_investor", &id, "rotated private link", ip).await?;
    json_response(200, json!({"ok": true, "private_link": format!("{PRIVATE_LINK_PREFIX}{token}")}), None)
}

async fn revoke_investor(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str, id: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::InvestorWrite).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let _ = read_json::<EmptyBody>(req, 64 * 1024).await?;
    let Some(id) = valid_id(id) else { return bad_request(); };
    db.prepare("UPDATE investors SET status = 'revoked', revoked_at = ?1, updated_at = ?1 WHERE id = ?2")
        .bind(&[now_iso().into(), id.clone().into()])?
        .run()
        .await?;
    audit(db, role, "revoke_investor", &id, "revoked investor", ip).await?;
    json_response(200, json!({"ok": true}), None)
}

async fn update_investor(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str, id: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::InvestorWrite).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<UpdateInvestorRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(id) = valid_id(id) else { return bad_request(); };
    if investor_frozen(db, &id).await? {
        return json_response(403, json!({"error": "frozen_sanctions"}), None);
    }
    if let Some(addr) = body.wallet_address.as_deref() {
        let Some(addr) = valid_xrpl_address(addr) else { return bad_request(); };
        if let Some(resp) = screen_or_freeze(
            env, db, &addr, "inbound", "/api/portal/investors/:id/update", role, ip, Some(&id), None,
        )
        .await?
        {
            return Ok(resp);
        }
        db.prepare("UPDATE investors SET wallet_address = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[addr.into(), now_iso().into(), id.clone().into()])?
            .run()
            .await?;
    }
    if let Some(name) = body.full_name.as_deref() {
        let Some(name) = trim_len(name, 1, 200) else { return bad_request(); };
        db.prepare("UPDATE investors SET full_name = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[name.into(), now_iso().into(), id.clone().into()])?
            .run()
            .await?;
    }
    if let Some(email) = body.email.as_deref() {
        let Some(email) = valid_email(email) else { return bad_request(); };
        db.prepare("UPDATE investors SET email = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[email.into(), now_iso().into(), id.clone().into()])?
            .run()
            .await?;
    }
    if let Some(amount) = body.sst_amount.as_deref() {
        let Some(amount) = valid_sst_amount(amount) else { return bad_request(); };
        db.prepare("UPDATE investors SET sst_amount = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[amount.into(), now_iso().into(), id.clone().into()])?
            .run()
            .await?;
    }
    if let Some(date) = body.closing_date.as_deref() {
        let Some(date) = valid_iso_date(date) else { return bad_request(); };
        let Some(unlock) = unlock_date_from_closing(&date) else { return bad_request(); };
        db.prepare("UPDATE investors SET closing_date = ?1, unlock_date = ?2, updated_at = ?3 WHERE id = ?4")
            .bind(&[date.into(), unlock.into(), now_iso().into(), id.clone().into()])?
            .run()
            .await?;
    }
    if body.tranche.is_some() {
        let tranche = match valid_tranche(body.tranche) {
            Ok(v) => v,
            Err(_) => return bad_request(),
        };
        db.prepare("UPDATE investors SET tranche = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(&[
                tranche.map(|n| (n as f64).into()).unwrap_or(JsValue::NULL),
                now_iso().into(),
                id.clone().into(),
            ])?
            .run()
            .await?;
    }
    audit(db, role, "update_investor", &id, "updated investor", ip).await?;
    json_response(200, json!({"ok": true}), None)
}

async fn investor_frozen(db: &crate::replica::Db, id: &str) -> Result<bool> {
    #[derive(Deserialize)]
    struct Row { status: String }
    Ok(db
        .prepare("SELECT status FROM investors WHERE id = ?1")
        .bind(&[id.into()])?
        .first::<Row>(None)
        .await?
        .map(|r| r.status == "FROZEN_SANCTIONS")
        .unwrap_or(false))
}

async fn screen_wallet(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::SanctionsAdmin).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<ScreenRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(addr) = valid_wallet_identifier(&body.wallet_address) else { return bad_request(); };
    let Some(direction) = valid_direction(&body.direction) else { return bad_request(); };
    audit(db, role, "sanctions_screen", &addr, direction, ip).await?;
    if let Some(resp) = screen_or_freeze(env, db, &addr, direction, "/api/portal/sanctions/screen", role, ip, None, None).await? {
        return Ok(resp);
    }
    json_response(200, json!({"ok": true, "match": false}), None)
}

async fn list_watchlist(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::SanctionsAdmin).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    #[derive(Deserialize, serde::Serialize)]
    struct Row {
        id: String,
        address: String,
        source_list: String,
        label: String,
        created_at: String,
    }
    let rows: Vec<Row> = db
        .prepare("SELECT id, address, source_list, label, created_at FROM sanctions_watchlist ORDER BY created_at DESC LIMIT 500")
        .all()
        .await?
        .results()?;
    audit(db, role, "list_watchlist", "", "listed watchlist", ip).await?;
    json_response(200, json!({"ok": true, "entries": rows}), None)
}

async fn add_watchlist(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::SanctionsAdmin).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<WatchlistAddRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(addr) = valid_wallet_identifier(&body.address) else { return bad_request(); };
    let Some(source) = valid_source_list(&body.source_list) else { return bad_request(); };
    let id = random_id("wl_").map_err(|_| Error::RustError("rng".into()))?;
    db.prepare(
        "INSERT OR IGNORE INTO sanctions_watchlist (id, address, address_norm, source_list, label, created_at, created_by)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(&[
        id.clone().into(),
        addr.clone().into(),
        normalize_address(&addr).into(),
        source.into(),
        body.label.unwrap_or_default().into(),
        now_iso().into(),
        role.as_str().into(),
    ])?
    .run()
    .await?;
    audit(db, role, "watchlist_add", &addr, source, ip).await?;
    json_response(201, json!({"ok": true, "id": id}), None)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WatchlistRemoveRequest {
    id: String,
}

async fn remove_watchlist(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::SanctionsAdmin).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<WatchlistRemoveRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(id) = valid_id(&body.id) else { return bad_request(); };
    db.prepare("DELETE FROM sanctions_watchlist WHERE id = ?1")
        .bind(&[id.clone().into()])?
        .run()
        .await?;
    audit(db, role, "watchlist_remove", &id, "removed watchlist entry", ip).await?;
    json_response(200, json!({"ok": true}), None)
}

async fn sync_watchlist(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::SanctionsAdmin).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<WatchlistSyncRequest>(req, 256 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(source) = valid_source_list(&body.source_list) else { return bad_request(); };
    if body.addresses.len() > 5000 {
        return bad_request();
    }
    let mut inserted = 0;
    for raw in body.addresses {
        let Some(addr) = valid_wallet_identifier(&raw) else { continue; };
        let id = random_id("wl_").unwrap_or_else(|_| sha256_hex(&addr));
        db.prepare(
            "INSERT OR IGNORE INTO sanctions_watchlist (id, address, address_norm, source_list, label, created_at, created_by)
             VALUES (?1, ?2, ?3, ?4, '', ?5, ?6)",
        )
        .bind(&[
            id.into(),
            addr.clone().into(),
            normalize_address(&addr).into(),
            source.into(),
            now_iso().into(),
            role.as_str().into(),
        ])?
        .run()
        .await?;
        inserted += 1;
    }
    audit(db, role, "watchlist_sync", source, &format!("synced {inserted}"), ip).await?;
    json_response(200, json!({"ok": true, "inserted": inserted}), None)
}

async fn list_sanctions_log(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::SanctionsAdmin).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    #[derive(Deserialize, serde::Serialize)]
    struct Row {
        id: String,
        wallet_address: String,
        direction: String,
        source_list: String,
        endpoint: String,
        actor: String,
        client_ip: String,
        status: String,
        created_at: String,
    }
    let rows: Vec<Row> = db
        .prepare("SELECT id, wallet_address, direction, source_list, endpoint, actor, client_ip, status, created_at FROM sanctions_log ORDER BY created_at DESC LIMIT 200")
        .all()
        .await?
        .results()?;
    audit(db, role, "list_sanctions_log", "", "listed sanctions log", ip).await?;
    json_response(200, json!({"ok": true, "entries": rows}), None)
}

async fn list_frozen(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::SanctionsAdmin).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    #[derive(Deserialize, serde::Serialize)]
    struct Row {
        id: String,
        wallet_address: String,
        status: String,
        created_at: String,
    }
    let rows: Vec<Row> = db
        .prepare("SELECT id, wallet_address, status, created_at FROM sanctions_log WHERE status = 'FROZEN_SANCTIONS' ORDER BY created_at DESC")
        .all()
        .await?
        .results()?;
    audit(db, role, "list_frozen", "", "listed frozen records", ip).await?;
    json_response(200, json!({"ok": true, "entries": rows}), None)
}

async fn clear_freeze(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str, id: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::SanctionsClear).await? {
        Ok(r) => r,
        Err(resp) => {
            // Staff/CFO get 403 rather than a generic 401 when authenticated but not owner.
            let role = resolve_principal(req, env, db).await?.role;
            if matches!(role, Role::Cfo | Role::Staff) {
                return json_response(403, json!({"error": "forbidden"}), None);
            }
            return Ok(resp);
        }
    };
    let body = match read_json::<ClearFreezeRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(id) = valid_id(id) else { return bad_request(); };
    #[derive(Deserialize)]
    struct Row { status: String, investor_id: Option<String>, transfer_id: Option<String> }
    let Some(row) = db
        .prepare("SELECT status, investor_id, transfer_id FROM sanctions_log WHERE id = ?1")
        .bind(&[id.clone().into()])?
        .first::<Row>(None)
        .await?
    else {
        return json_response(404, json!({"error": "not_found"}), None);
    };
    if !can_clear(role.as_str(), &row.status) {
        return json_response(403, json!({"error": "forbidden"}), None);
    }
    db.prepare("UPDATE sanctions_log SET status = 'CLEARED', cleared_at = ?1, cleared_by = ?2 WHERE id = ?3")
        .bind(&[now_iso().into(), role.as_str().into(), id.clone().into()])?
        .run()
        .await?;
    if let Some(inv) = row.investor_id.filter(|s| !s.is_empty()) {
        db.prepare("UPDATE investors SET status = 'active', freeze_id = NULL, updated_at = ?1 WHERE id = ?2")
            .bind(&[now_iso().into(), inv.into()])?
            .run()
            .await?;
    }
    if let Some(tx) = row.transfer_id.filter(|s| !s.is_empty()) {
        db.prepare("UPDATE portal_transfers SET status = 'cleared', updated_at = ?1 WHERE id = ?2")
            .bind(&[now_iso().into(), tx.into()])?
            .run()
            .await?;
    }
    let note = body.note.unwrap_or_default();
    audit(db, role, "sanctions_clear", &id, &note, ip).await?;
    json_response(200, json!({"ok": true, "status": "CLEARED"}), None)
}

async fn create_transfer(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::InvestorWrite).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<TransferRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(addr) = valid_wallet_identifier(&body.wallet_address) else { return bad_request(); };
    let Some(direction) = valid_direction(&body.direction) else { return bad_request(); };
    let Some(amount) = valid_sst_amount(&body.amount) else { return bad_request(); };
    if let Some(inv) = body.investor_id.as_deref() {
        if investor_frozen(db, inv).await? {
            return json_response(403, json!({"error": "frozen_sanctions"}), None);
        }
    }
    let id = random_id("tx_").map_err(|_| Error::RustError("rng".into()))?;
    if let Some(resp) = screen_or_freeze(
        env, db, &addr, direction, "/api/portal/transfers", role, ip, body.investor_id.as_deref(), Some(&id),
    )
    .await?
    {
        db.prepare(
            "INSERT INTO portal_transfers (id, investor_id, wallet_address, direction, amount, status, freeze_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'FROZEN_SANCTIONS', ?6, ?7, ?7)",
        )
        .bind(&[
            id.clone().into(),
            body.investor_id.clone().unwrap_or_default().into(),
            addr.into(),
            direction.into(),
            amount.into(),
            "".into(),
            now_iso().into(),
        ])?
        .run()
        .await?;
        audit(db, role, "transfer_frozen", &id, "sanctions freeze", ip).await?;
        return Ok(resp);
    }
    db.prepare(
        "INSERT INTO portal_transfers (id, investor_id, wallet_address, direction, amount, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?6)",
    )
    .bind(&[
        id.clone().into(),
        body.investor_id.unwrap_or_default().into(),
        addr.into(),
        direction.into(),
        amount.into(),
        now_iso().into(),
    ])?
    .run()
    .await?;
    audit(db, role, "transfer_create", &id, "created transfer check", ip).await?;
    json_response(201, json!({"ok": true, "id": id, "status": "pending"}), None)
}

async fn list_documents(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Documents).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    #[derive(Deserialize, serde::Serialize)]
    struct Row {
        id: String,
        filename: String,
        content_type: String,
        size_bytes: i64,
        uploaded_by: String,
        created_at: String,
    }
    let rows: Vec<Row> = db
        .prepare("SELECT id, filename, content_type, size_bytes, uploaded_by, created_at FROM portal_documents ORDER BY created_at DESC")
        .all()
        .await?
        .results()?;
    audit(db, role, "list_documents", "", "listed documents", ip).await?;
    json_response(200, json!({"ok": true, "documents": rows}), None)
}

async fn upload_document(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Documents).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let ctype = req.headers().get("Content-Type").ok().flatten().unwrap_or_default();
    if !ctype.to_ascii_lowercase().starts_with("multipart/form-data") {
        return json_response(400, json!({"error": "invalid_content_type"}), None);
    }
    let form = req.form_data().await?;
    let Some(FormEntry::File(file)) = form.get("file") else {
        return bad_request();
    };
    let bytes = file.bytes().await?;
    if bytes.len() > 10 * 1024 * 1024 {
        return json_response(413, json!({"error": "payload_too_large"}), None);
    }
    let filename = file.name();
    let content_type = {
        let t = file.type_();
        if t.is_empty() {
            "application/octet-stream".to_string()
        } else {
            t
        }
    };
    let id = random_id("doc_").map_err(|_| Error::RustError("rng".into()))?;
    let key = format!("portal/{id}");
    env.bucket("PORTAL_DOCS")?.put(&key, bytes.clone()).execute().await?;
    db.prepare(
        "INSERT INTO portal_documents (id, filename, content_type, size_bytes, r2_key, uploaded_by, uploaded_role, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(&[
        id.clone().into(),
        filename.into(),
        content_type.into(),
        (bytes.len() as f64).into(),
        key.into(),
        role.display_name().into(),
        role.as_str().into(),
        now_iso().into(),
    ])?
    .run()
    .await?;
    audit(db, role, "doc_upload", &id, "uploaded document", ip).await?;
    json_response(201, json!({"ok": true, "id": id}), None)
}

async fn get_document(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str, id: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Documents).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let Some(id) = valid_id(id) else { return bad_request(); };
    #[derive(Deserialize)]
    struct Row { filename: String, content_type: String, r2_key: String }
    let Some(row) = db
        .prepare("SELECT filename, content_type, r2_key FROM portal_documents WHERE id = ?1")
        .bind(&[id.clone().into()])?
        .first::<Row>(None)
        .await?
    else {
        return json_response(404, json!({"error": "not_found"}), None);
    };
    let Some(obj) = env.bucket("PORTAL_DOCS")?.get(&row.r2_key).execute().await? else {
        return json_response(404, json!({"error": "not_found"}), None);
    };
    let bytes = obj.body().ok_or_else(|| Error::RustError("missing".into()))?.bytes().await?;
    audit(db, role, "doc_view", &id, "viewed document", ip).await?;
    let mut resp = Response::from_bytes(bytes)?;
    resp.headers_mut().set("Content-Type", &row.content_type)?;
    resp.headers_mut().set("Content-Disposition", &format!("inline; filename=\"{}\"", row.filename.replace('"', "")))?;
    apply_security_headers(&mut resp)?;
    Ok(resp)
}

async fn delete_document(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str, id: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Documents).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let Some(id) = valid_id(id) else { return bad_request(); };
    #[derive(Deserialize)]
    struct Row { r2_key: String }
    if let Some(row) = db
        .prepare("SELECT r2_key FROM portal_documents WHERE id = ?1")
        .bind(&[id.clone().into()])?
        .first::<Row>(None)
        .await?
    {
        let _ = env.bucket("PORTAL_DOCS")?.delete(&row.r2_key).await;
        db.prepare("DELETE FROM portal_documents WHERE id = ?1")
            .bind(&[id.clone().into()])?
            .run()
            .await?;
    }
    audit(db, role, "doc_delete", &id, "deleted document", ip).await?;
    json_response(200, json!({"ok": true}), None)
}

async fn list_chat(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Chat).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    #[derive(Deserialize, serde::Serialize)]
    struct Row {
        id: String,
        sender_role: String,
        sender_name: String,
        sender_title: String,
        sender_photo: String,
        body: String,
        created_at: String,
    }
    let rows: Vec<Row> = db
        .prepare("SELECT id, sender_role, sender_name, sender_title, sender_photo, body, created_at FROM chat_messages ORDER BY created_at ASC LIMIT 200")
        .all()
        .await?
        .results()?;
    let _ = role;
    json_response(200, json!({"ok": true, "messages": rows}), None)
}

async fn post_chat(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Chat).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<ChatPostRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(text) = valid_chat_body(&body.body) else { return bad_request(); };
    let id = random_id("msg_").map_err(|_| Error::RustError("rng".into()))?;
    db.prepare(
        "INSERT INTO chat_messages (id, sender_role, sender_name, sender_title, sender_photo, body, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(&[
        id.clone().into(),
        role.as_str().into(),
        role.display_name().into(),
        role.title().into(),
        format!("/sts-logo.png").into(),
        text.into(),
        now_iso().into(),
    ])?
    .run()
    .await?;
    audit(db, role, "chat_post", &id, "posted chat message", ip).await?;
    json_response(201, json!({"ok": true, "id": id}), None)
}

async fn list_timesheets(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Timesheets).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    #[derive(Deserialize, serde::Serialize)]
    struct Row {
        id: String,
        worker_name: String,
        worker_age: i64,
        login_at: String,
        logout_at: Option<String>,
        duration_minutes: Option<i64>,
        compliance_status: String,
        compliance_flags: String,
    }
    let rows: Vec<Row> = db
        .prepare("SELECT id, worker_name, worker_age, login_at, logout_at, duration_minutes, compliance_status, compliance_flags FROM timesheets ORDER BY login_at DESC LIMIT 200")
        .all()
        .await?
        .results()?;
    audit(db, role, "list_timesheets", "", "listed timesheets", ip).await?;
    json_response(200, json!({"ok": true, "timesheets": rows}), None)
}

async fn clock_in(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Timesheets).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<ClockInRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(name) = trim_len(&body.worker_name, 1, 120) else { return bad_request(); };
    let age = body.worker_age.unwrap_or(16);
    if !(14..=18).contains(&age) {
        return bad_request();
    }
    let school = body.school_in_session.unwrap_or(true);
    let login = now_iso();
    let report = evaluate_shift(&login, None, age, school, 0);
    let id = random_id("ts_").map_err(|_| Error::RustError("rng".into()))?;
    db.prepare(
        "INSERT INTO timesheets (id, worker_name, worker_age, login_at, school_day, next_day_school, compliance_status, compliance_flags, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
    )
    .bind(&[
        id.clone().into(),
        name.into(),
        (age as f64).into(),
        login.clone().into(),
        (if school { 1.0 } else { 0.0 }).into(),
        (if school { 1.0 } else { 0.0 }).into(),
        report.status.into(),
        serde_json::to_string(&report.flags).unwrap_or_else(|_| "[]".into()).into(),
        login.into(),
    ])?
    .run()
    .await?;
    audit(db, role, "timesheet_clock_in", &id, report.status, ip).await?;
    json_response(201, json!({"ok": true, "id": id, "compliance_status": report.status, "flags": report.flags}), None)
}

async fn clock_out(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Timesheets).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<ClockOutRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    #[derive(Deserialize)]
    struct Row { id: String, login_at: String, worker_age: i64, school_day: i64 }
    let row = if let Some(id) = body.timesheet_id.as_deref() {
        db.prepare("SELECT id, login_at, worker_age, school_day FROM timesheets WHERE id = ?1 AND logout_at IS NULL")
            .bind(&[id.into()])?
            .first::<Row>(None)
            .await?
    } else {
        db.prepare("SELECT id, login_at, worker_age, school_day FROM timesheets WHERE logout_at IS NULL ORDER BY login_at DESC")
            .first::<Row>(None)
            .await?
    };
    let Some(row) = row else {
        return json_response(404, json!({"error": "not_found"}), None);
    };
    let logout = now_iso();
    let weekly = weekly_minutes(db, &row.login_at).await?;
    let report = evaluate_shift(&row.login_at, Some(&logout), row.worker_age, row.school_day == 1, weekly);
    db.prepare(
        "UPDATE timesheets SET logout_at = ?1, duration_minutes = ?2, compliance_status = ?3, compliance_flags = ?4, updated_at = ?1 WHERE id = ?5",
    )
    .bind(&[
        logout.into(),
        (report.daily_minutes as f64).into(),
        report.status.into(),
        serde_json::to_string(&report.flags).unwrap_or_else(|_| "[]".into()).into(),
        row.id.clone().into(),
    ])?
    .run()
    .await?;
    audit(db, role, "timesheet_clock_out", &row.id, report.status, ip).await?;
    json_response(200, json!({"ok": true, "duration_minutes": report.daily_minutes, "weekly_minutes": report.weekly_minutes, "compliance_status": report.status, "flags": report.flags}), None)
}

async fn weekly_minutes(db: &crate::replica::Db, login_at: &str) -> Result<i64> {
    #[derive(Deserialize)]
    struct Row { total: Option<i64> }
    let row = db
        .prepare("SELECT SUM(duration_minutes) as total FROM timesheets WHERE duration_minutes IS NOT NULL AND login_at >= ?1")
        .bind(&[login_at.chars().take(10).collect::<String>().into()])?
        .first::<Row>(None)
        .await?;
    Ok(row.and_then(|r| r.total).unwrap_or(0))
}

async fn edit_timesheet(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str, id: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::TimesheetEdit).await? {
        Ok(r) => r,
        Err(_) => return json_response(403, json!({"error": "forbidden"}), None),
    };
    let body = match read_json::<TimesheetEditRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(id) = valid_id(id) else { return bad_request(); };
    if let Some(login) = body.login_at.as_deref() {
        if crate::dates::parse_iso_utc(login).is_none() { return bad_request(); }
        db.prepare("UPDATE timesheets SET login_at = ?1, edited_by = ?2, updated_at = ?3 WHERE id = ?4")
            .bind(&[login.into(), role.as_str().into(), now_iso().into(), id.clone().into()])?
            .run()
            .await?;
    }
    if let Some(logout) = body.logout_at.as_deref() {
        if crate::dates::parse_iso_utc(logout).is_none() { return bad_request(); }
        db.prepare("UPDATE timesheets SET logout_at = ?1, edited_by = ?2, updated_at = ?3 WHERE id = ?4")
            .bind(&[logout.into(), role.as_str().into(), now_iso().into(), id.clone().into()])?
            .run()
            .await?;
    }
    audit(db, role, "timesheet_edit", &id, "edited timesheet", ip).await?;
    json_response(200, json!({"ok": true}), None)
}

/// Read-only role check for the signed-in bearer. Returns the caller's own role
/// (owner, cfo, or staff) so the frontend can show role-specific UI. Writes nothing.
async fn whoami(req: &Request, env: &Env, db: &crate::replica::Db) -> Result<Response> {
    whoami_principal(req, env, db).await
}

#[allow(dead_code)]
async fn whoami_legacy(req: &Request, env: &Env) -> Result<Response> {
    let role = actor_role(req, env);
    if matches!(role, Role::Owner | Role::Cfo | Role::Staff) {
        json_response(
            200,
            json!({
                "ok": true,
                "role": role.as_str(),
                "display_name": role.display_name(),
                "title": role.title(),
            }),
            None,
        )
    } else {
        json_response(401, json!({"error": "unauthorized"}), None)
    }
}

async fn get_settings(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let _role = match require(req, env, db, ip, Permission::Chat).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    if let Some(cached) = cache_get_json(env, SETTINGS_CACHE_KEY).await {
        return json_response(200, cached, None);
    }
    let zoom = setting_or(db, env, "zoom_url", "ZOOM_MEETING_URL", "").await?;
    let sheets = setting_or(db, env, "sheets_embed_url", "GOOGLE_SHEETS_EMBED_URL", "").await?;
    let body = json!({"ok": true, "zoom_url": zoom, "sheets_embed_url": sheets});
    cache_put_json(env, SETTINGS_CACHE_KEY, &body, 60).await;
    json_response(200, body, None)
}

async fn update_settings(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::SettingsWrite).await? {
        Ok(r) => r,
        Err(_) => return json_response(403, json!({"error": "forbidden"}), None),
    };
    let body = match read_json::<SettingsUpdateRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    if let Some(url) = body.zoom_url {
        put_setting(db, "zoom_url", &url, role).await?;
    }
    if let Some(url) = body.sheets_embed_url {
        put_setting(db, "sheets_embed_url", &url, role).await?;
    }
    if let Some(email) = body.owner_alert_email {
        let Some(email) = valid_email(&email) else { return bad_request(); };
        put_setting(db, "owner_alert_email", &email, role).await?;
    }
    audit(db, role, "settings_update", "", "updated portal settings", ip).await?;
    cache_delete(env, SETTINGS_CACHE_KEY).await;
    json_response(200, json!({"ok": true}), None)
}

async fn put_setting(db: &crate::replica::Db, key: &str, value: &str, role: Role) -> Result<()> {
    db.prepare(
        "INSERT INTO portal_settings (key, value, updated_at, updated_by) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at, updated_by = excluded.updated_by",
    )
    .bind(&[key.into(), value.into(), now_iso().into(), role.as_str().into()])?
    .run()
    .await?;
    Ok(())
}

async fn mercury_accounts(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Mercury).await? {
        Ok(r) => r,
        Err(_) => return json_response(403, json!({"error": "forbidden"}), None),
    };
    let payload = mercury_get(env, "https://api.mercury.com/api/v1/accounts").await?;
    audit(db, role, "mercury_accounts", "", "read mercury balances", ip).await?;
    json_response(200, payload, None)
}

async fn mercury_transactions(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Mercury).await? {
        Ok(r) => r,
        Err(_) => return json_response(403, json!({"error": "forbidden"}), None),
    };
    let payload = mercury_get(env, "https://api.mercury.com/api/v1/transactions?limit=50&order=desc").await?;
    audit(db, role, "mercury_transactions", "", "read mercury transactions", ip).await?;
    json_response(200, payload, None)
}

async fn mercury_get(env: &Env, url: &str) -> Result<Value> {
    let token = env.secret("MERCURY_API_TOKEN").map(|s| s.to_string()).unwrap_or_default();
    if token.is_empty() {
        return Ok(json!({"ok": false, "error": "mercury_unconfigured"}));
    }
    let headers = Headers::new();
    headers.set("Authorization", &format!("Bearer {token}"))?;
    headers.set("Accept", "application/json")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Get);
    init.with_headers(headers);
    let outbound = Request::new_with_init(url, &init)?;
    let mut resp = Fetch::Request(outbound).send().await?;
    let text = resp.text().await.unwrap_or_else(|_| "{}".into());
    Ok(serde_json::from_str(&text).unwrap_or(json!({"ok": false})))
}

async fn payer_lookup(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::PayerLookup).await? {
        Ok(r) => r,
        Err(_) => return json_response(403, json!({"error": "forbidden"}), None),
    };
    let body = match read_json::<PayerLookupRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(name) = valid_payer_name(&body.payer_name) else { return bad_request(); };
    let like = format!("%{name}%");
    #[derive(Deserialize, serde::Serialize)]
    struct Inv {
        id: String,
        full_name: String,
        email: String,
        sst_amount: String,
        status: String,
    }
    let investors: Vec<Inv> = db
        .prepare("SELECT id, full_name, email, sst_amount, status FROM investors WHERE full_name LIKE ?1 OR email LIKE ?1")
        .bind(&[like.into()])?
        .all()
        .await?
        .results()?;
    let encoded = js_sys::encode_uri_component(&name).as_string().unwrap_or_default();
    let mercury = mercury_get(env, &format!("https://api.mercury.com/api/v1/transactions?search={encoded}&limit=50")).await?;
    audit(db, role, "payer_lookup", &name, "looked up payer", ip).await?;
    json_response(200, json!({"ok": true, "investors": investors, "mercury": mercury}), None)
}

async fn assistant(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::Assistant).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    let body = match read_json::<AssistantRequest>(req, 64 * 1024).await? {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(prompt) = valid_prompt(&body.prompt) else { return bad_request(); };
    let key = env.secret("GROK_API_KEY").map(|s| s.to_string()).unwrap_or_default();
    if key.is_empty() {
        return workers_ai_assistant(env, db, role, &prompt, ip).await;
    }
    let model = env.var("GROK_MODEL").map(|v| v.to_string()).unwrap_or_else(|_| "grok-4.7".into());
    let payload = json!({"model": model, "input": prompt});
    let headers = Headers::new();
    headers.set("Authorization", &format!("Bearer {key}"))?;
    headers.set("Content-Type", "application/json")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post);
    init.with_headers(headers);
    init.with_body(Some(payload.to_string().into()));
    let outbound = Request::new_with_init("https://api.grok.com/v1/responses", &init)?;
    let mut resp = Fetch::Request(outbound).send().await?;
    let text = resp.text().await.unwrap_or_default();
    audit(db, role, "grok_call", "", "called assistant", ip).await?;
    json_response(200, json!({"ok": true, "upstream": serde_json::from_str::<Value>(&text).unwrap_or(json!({"text": text}))}), None)
}

async fn list_audit(req: &mut Request, env: &Env, db: &crate::replica::Db, ip: &str) -> Result<Response> {
    let role = match require(req, env, db, ip, Permission::AuditRead).await? {
        Ok(r) => r,
        Err(resp) => return Ok(resp),
    };
    #[derive(Deserialize, serde::Serialize)]
    struct Row {
        id: String,
        actor: String,
        role: String,
        action: String,
        target: String,
        summary: String,
        client_ip: String,
        created_at: String,
    }
    let rows: Vec<Row> = db
        .prepare("SELECT id, actor, role, action, target, summary, client_ip, created_at FROM portal_audit_log ORDER BY created_at DESC LIMIT 200")
        .all()
        .await?
        .results()?;
    audit(db, role, "list_audit", "", "listed audit log", ip).await?;
    json_response(200, json!({"ok": true, "entries": rows}), None)
}

fn bad_request() -> Result<Response> {
    json_response(400, json!({"error": "bad_request"}), None)
}

fn not_found(origin: Option<&str>) -> Result<Response> {
    with_cors(json_response(404, json!({"error": "not_found"}), None)?, origin)
}

fn cors_preflight(origin: Option<&str>) -> Result<Response> {
    let mut resp = Response::empty()?.with_status(204);
    apply_security_headers(&mut resp)?;
    apply_cors(&mut resp, origin)?;
    Ok(resp)
}

fn json_response(status: u16, body: Value, retry_after: Option<u64>) -> Result<Response> {
    let mut resp = Response::from_json(&body)?.with_status(status);
    apply_security_headers(&mut resp)?;
    if let Some(secs) = retry_after {
        resp.headers_mut().set("Retry-After", &secs.to_string())?;
    }
    Ok(resp)
}

fn apply_security_headers(resp: &mut Response) -> Result<()> {
    let headers = resp.headers_mut();
    headers.set("X-Content-Type-Options", "nosniff")?;
    headers.set("Cache-Control", "no-store")?;
    headers.set("Referrer-Policy", "no-referrer")?;
    headers.set("X-Robots-Tag", "noindex, nofollow, noarchive")?;
    headers.delete("Server").ok();
    Ok(())
}

fn apply_cors(resp: &mut Response, origin: Option<&str>) -> Result<()> {
    let allowed = origin == Some(ALLOWED_ORIGIN) || origin == Some("http://127.0.0.1:8080") || origin == Some("http://localhost:8080");
    if allowed {
        if let Some(origin) = origin {
            resp.headers_mut().set("Access-Control-Allow-Origin", origin)?;
            resp.headers_mut().set("Vary", "Origin")?;
            resp.headers_mut().set("Access-Control-Allow-Headers", "Authorization, Content-Type")?;
            resp.headers_mut().set("Access-Control-Allow-Methods", "GET, POST, PATCH, DELETE, OPTIONS")?;
        }
    }
    Ok(())
}

fn with_cors(mut resp: Response, origin: Option<&str>) -> Result<Response> {
    apply_cors(&mut resp, origin)?;
    Ok(resp)
}


const SETTINGS_CACHE_KEY: &str = "portal:settings:v1";

const BACKUP_TABLES: &[(&str, Option<&str>)] = &[
    ("investors", Some("id")),
    ("portal_audit_log", Some("id")),
    ("sanctions_watchlist", Some("id")),
    ("sanctions_log", Some("id")),
    ("portal_documents", Some("id")),
    ("chat_messages", Some("id")),
    ("timesheets", Some("id")),
    ("portal_settings", Some("key")),
    ("portal_transfers", Some("id")),
    ("rate_limits", None),
    ("portal_users", Some("id")),
    ("portal_sessions", Some("token_hash")),
    ("portal_passkeys", Some("credential_id")),
    ("portal_webauthn_challenges", Some("challenge")),
];

async fn cache_get_json(env: &Env, key: &str) -> Option<Value> {
    let kv = env.kv("CACHE").ok()?;
    kv.get(key).json::<Value>().await.ok().flatten()
}

async fn cache_put_json(env: &Env, key: &str, value: &Value, ttl_secs: u64) {
    let Ok(kv) = env.kv("CACHE") else { return };
    if let Ok(builder) = kv.put(key, value.to_string()) {
        let _ = builder.expiration_ttl(ttl_secs).execute().await;
    }
}

async fn cache_delete(env: &Env, key: &str) {
    if let Ok(kv) = env.kv("CACHE") {
        let _ = kv.delete(key).await;
    }
}

fn ai_text(value: &Value) -> String {
    if let Some(s) = value.get("response").and_then(|v| v.as_str()) {
        return s.to_string();
    }
    if let Some(s) = value
        .get("result")
        .and_then(|v| v.get("response"))
        .and_then(|v| v.as_str())
    {
        return s.to_string();
    }
    if let Some(s) = value
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
    {
        return s.to_string();
    }
    String::new()
}

async fn workers_ai_assistant(
    env: &Env,
    db: &crate::replica::Db,
    role: Role,
    prompt: &str,
    ip: &str,
) -> Result<Response> {
    let Ok(ai) = env.ai("AI") else {
        return json_response(503, json!({"error": "assistant_unconfigured"}), None);
    };
    let input = json!({
        "messages": [
            {
                "role": "system",
                "content": "You are the Supply Shock Treasury portal assistant. Answer briefly and factually. Do not invent offering terms."
            },
            { "role": "user", "content": prompt }
        ],
        "max_tokens": 512
    });
    let mut answer = String::new();
    let mut model_used = "";
    for model in ["@cf/meta/llama-3.1-8b-instruct", "@cf/meta/llama-3.3-70b-instruct-fp8-fast"] {
        match ai.run::<_, Value>(model, input.clone()).await {
            Ok(value) => {
                let text = ai_text(&value);
                if !text.is_empty() {
                    answer = text;
                    model_used = model;
                    break;
                }
            }
            Err(_) => {}
        }
    }
    if answer.is_empty() {
        return json_response(503, json!({"error": "assistant_unavailable"}), None);
    }
    let _ = audit(db, role, "workers_ai_call", model_used, "called assistant", ip).await;
    json_response(
        200,
        json!({
            "ok": true,
            "provider": "workers-ai",
            "model": model_used,
            "upstream": { "response": answer }
        }),
        None,
    )
}

fn utc_date_stamp() -> String {
    let date = js_sys::Date::new_0();
    format!(
        "{:04}-{:02}-{:02}",
        date.get_utc_full_year(),
        date.get_utc_month() + 1,
        date.get_utc_date()
    )
}

fn json_to_js(value: &Value) -> JsValue {
    match value {
        Value::Null => JsValue::NULL,
        Value::Bool(b) => JsValue::from_bool(*b),
        Value::Number(n) => JsValue::from_f64(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => JsValue::from_str(s),
        other => JsValue::from_str(&other.to_string()),
    }
}

fn safe_ident(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

async fn table_rows(db: &D1Database, table: &str) -> Result<Vec<Value>> {
    db.prepare(format!("SELECT * FROM {table}"))
        .all()
        .await?
        .results::<Value>()
}

async fn reconcile_table(
    primary: &D1Database,
    backup: &D1Database,
    table: &str,
    pk: Option<&str>,
) -> Result<usize> {
    let rows = table_rows(primary, table).await?;
    if pk.is_none() {
        backup.prepare(format!("DELETE FROM {table}")).run().await?;
    }
    let mut kept: Vec<String> = Vec::new();
    for row in &rows {
        let Some(obj) = row.as_object() else { continue };
        let cols: Vec<String> = obj.keys().filter(|k| safe_ident(k)).cloned().collect();
        if cols.is_empty() {
            continue;
        }
        let placeholders = (1..=cols.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT OR REPLACE INTO {table} ({}) VALUES ({placeholders})",
            cols.join(", ")
        );
        let args: Vec<JsValue> = cols
            .iter()
            .map(|c| json_to_js(obj.get(c).unwrap_or(&Value::Null)))
            .collect();
        backup.prepare(sql).bind(&args)?.run().await?;
        if let Some(pk) = pk {
            match obj.get(pk) {
                Some(Value::String(id)) => kept.push(id.clone()),
                Some(other) if !other.is_null() => kept.push(other.to_string().trim_matches('"').to_string()),
                _ => {}
            }
        }
    }
    if let Some(pk) = pk {
        if kept.is_empty() {
            backup.prepare(format!("DELETE FROM {table}")).run().await?;
        } else {
            let placeholders = (1..=kept.len())
                .map(|i| format!("?{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!("DELETE FROM {table} WHERE {pk} NOT IN ({placeholders})");
            let args: Vec<JsValue> = kept.iter().map(|id| JsValue::from_str(id)).collect();
            backup.prepare(sql).bind(&args)?.run().await?;
        }
    }
    Ok(rows.len())
}

async fn run_daily_backup(env: &Env) -> Result<()> {
    let db = crate::replica::Db::open(&env)?;
    let primary = db.primary();
    let mut snapshot = serde_json::Map::new();
    for (table, _) in BACKUP_TABLES {
        match table_rows(primary, table).await {
            Ok(rows) => {
                snapshot.insert((*table).to_string(), Value::Array(rows));
            }
            Err(_) => {
                console_error!("daily backup could not read {table} from primary D1");
                return Err(Error::RustError(format!("primary read failed for {table}")));
            }
        }
    }
    let stamp = utc_date_stamp();
    let payload = json!({
        "generated_at": now_iso(),
        "source": "sst-portal",
        "primary_region": "ENAM",
        "backup_region": "WNAM",
        "tables": snapshot,
    });
    let key = format!("backups/portal-{stamp}.json");
    env.bucket("PORTAL_DOCS")?
        .put(&key, payload.to_string())
        .execute()
        .await?;

    if let Some(backup) = db.backup() {
        for (table, pk) in BACKUP_TABLES {
            if reconcile_table(primary, backup, table, *pk).await.is_err() {
                console_error!("daily backup reconcile failed for {table}");
            }
        }
    }
    console_log!("daily portal backup stored at {key}");
    Ok(())
}

#[event(scheduled)]
async fn scheduled(_event: ScheduledEvent, env: Env, _ctx: ScheduleContext) {
    if run_daily_backup(&env).await.is_err() {
        console_error!("daily portal backup failed");
    }
}
