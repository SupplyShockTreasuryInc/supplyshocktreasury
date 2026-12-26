//! Private investor portal and admin command center.
//! Compiled only with `--features private-portal`. Default production builds omit this module.

use gloo_net::http::Request;
use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

#[path = "portal_login.rs"]
mod portal_login;
use portal_login::*;

const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
const PORTAL_API: &str = "https://portal.supplyshocktreasury.com";
#[cfg(feature = "local-intake")]
const LOCAL_PORTAL_API: &str = "http://127.0.0.1:8788";

const DISCLAIMER: &str = "This countdown shows twelve calendar months from the date of full payment recorded for this subscription. Reaching that date does not by itself permit a sale, pledge, or transfer. Rule 144 and the offering terms also require the applicable holding-period and issuer conditions to be satisfied. After the twelve-month hold, a private transfer still requires the Company's right of first refusal, a signed transfer joinder, verification of the buyer, and an authorized XRP Ledger wallet. Affiliates remain subject to Rule 144 for as long as they are affiliates. This page is informational and is not a legal opinion.";

fn api_base() -> &'static str {
    #[cfg(feature = "local-intake")]
    {
        LOCAL_PORTAL_API
    }
    #[cfg(not(feature = "local-intake"))]
    {
        PORTAL_API
    }
}

fn raw_hash() -> String {
    web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .unwrap_or_default()
}

pub fn portal_route_active() -> bool {
    let path = web_sys::window()
        .and_then(|w| w.location().pathname().ok())
        .unwrap_or_default();
    let path = path.trim_end_matches('/').to_ascii_lowercase();
    if path == "/portal" {
        return true;
    }
    let hash = raw_hash();
    let trimmed = hash.trim_start_matches('#');
    let lower = trimmed.to_ascii_lowercase();
    lower == "portal-admin"
        || lower == "investor-admin"
        || lower.starts_with("investor/")
}

fn investor_token() -> Option<String> {
    let hash = raw_hash();
    let trimmed = hash.trim_start_matches('#');
    let lower = trimmed.to_ascii_lowercase();
    if let Some(rest) = trimmed.get(9..) {
        if lower.starts_with("investor/") && !lower.starts_with("investor/signin/") {
            let token = rest.trim();
            if !token.is_empty() {
                return Some(token.to_string());
            }
        }
    }
    None
}

fn apply_portal_meta() {
    if let Some(document) = web_sys::window().and_then(|w| w.document()) {
        set_meta(&document, "robots", "noindex, nofollow, noarchive");
        set_meta(&document, "referrer", "no-referrer");
    }
}

fn set_meta(document: &web_sys::Document, name: &str, content: &str) {
    let selector = format!("meta[name=\"{name}\"]");
    if let Ok(Some(el)) = document.query_selector(&selector) {
        let _ = el.set_attribute("content", content);
        return;
    }
    if let Ok(meta) = document.create_element("meta") {
        let _ = meta.set_attribute("name", name);
        let _ = meta.set_attribute("content", content);
        if let Some(head) = document.head() {
            let _ = head.append_child(&meta);
        }
    }
}

const SESSION_KEY: &str = "sst_portal_session";

fn portal_local_store() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}

fn session_token() -> String {
    portal_local_store()
        .and_then(|s| s.get_item(SESSION_KEY).ok().flatten())
        .unwrap_or_default()
}

fn save_session_token(value: &str) {
    if let Some(store) = portal_local_store() {
        if value.is_empty() {
            let _ = store.remove_item(SESSION_KEY);
        } else {
            let _ = store.set_item(SESSION_KEY, value);
        }
    }
    // Drop any legacy tab-only role secret.
    if let Some(store) = web_sys::window().and_then(|w| w.session_storage().ok().flatten()) {
        let _ = store.remove_item("sst_portal_role_token");
    }
}

async fn api_post(path: &str, body: &serde_json::Value, auth: bool) -> Result<serde_json::Value, String> {
    let url = format!("{}{path}", api_base());
    let mut req = Request::post(&url).header("Content-Type", "application/json");
    if auth {
        req = req.header("Authorization", &format!("Bearer {}", session_token()));
    }
    let resp = req
        .body(body.to_string())
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::json!({}));
    if status >= 400 {
        return Err(json
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("request_failed")
            .to_string());
    }
    Ok(json)
}

async fn api_get(path: &str) -> Result<serde_json::Value, String> {
    let url = format!("{}{path}", api_base());
    let resp = Request::get(&url)
        .header("Authorization", &format!("Bearer {}", session_token()))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::json!({}));
    if status >= 400 {
        return Err(json
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("request_failed")
            .to_string());
    }
    Ok(json)
}

const PORTAL_CSS: &str = r#"
.portal-shell { max-width: 1080px; margin: 0 auto; padding: 28px 20px 64px; }
.portal-grid { display:grid; grid-template-columns:repeat(2, minmax(0,1fr)); gap:14px; }
.countdown { display:flex; gap:12px; flex-wrap:wrap; margin:12px 0; }
.countdown div { min-width:72px; border:1px solid var(--line); border-radius:6px; padding:10px; text-align:center; }
.countdown b { display:block; color:var(--gold); font-size:22px; }
.chat-row { display:flex; gap:10px; margin:10px 0; align-items:flex-start; }
.avatar { width:36px; height:36px; border-radius:50%; border:1px solid var(--gold); object-fit:cover; }
.flag { color:#f5d400; }
iframe.sheet { width:100%; min-height:360px; border:1px solid var(--line); background:#08192c; }
@media (max-width:760px) { .portal-grid { grid-template-columns:1fr; } }
"#;

#[component]
pub fn PortalRoot() -> impl IntoView {
    apply_portal_meta();
    // Investor pages and fresh loads always start from the on-brand theme.
    clear_staff_theme_styles();
    let token = investor_token();
    let (terminal_open, set_terminal_open) = signal(false);
    view! {
        <style>{PORTAL_CSS}</style>
        <style>{LOGIN_CSS}</style>
        <div class="portal-shell">
            <header class="site portal-head">
                <a class="logo-link" href="/" aria-label="Back to home">
                    <img class="logo" src="/sts-logo.png" width="150" height="150" alt="Supply Shock Treasury crest" />
                </a>
                <div class="brand">
                    <h1>"SUPPLY SHOCK TREASURY, INC."</h1>
                    <p class="sub">"Private portal"</p>
                </div>
                <BackHomeLink />
            </header>
            {if token.is_some() {
                view! { <InvestorCountdownView token=token.unwrap_or_default() /> }.into_any()
            } else {
                view! { <AdminCommandCenter terminal_open=terminal_open set_terminal_open=set_terminal_open /> }.into_any()
            }}
        </div>
    }
}


#[component]
fn InvestorCountdownView(token: String) -> impl IntoView {
    let (status, set_status) = signal("Loading…".to_string());
    let (name, set_name) = signal(String::new());
    let (amount, set_amount) = signal(String::new());
    let (closing, set_closing) = signal(String::new());
    let (unlock, set_unlock) = signal(String::new());
    let (unlock_at, set_unlock_at) = signal(String::new());
    let (wallet, set_wallet) = signal(String::new());
    let (sub_status, set_sub_status) = signal(String::new());
    let (remain, set_remain) = signal((0i64, 0i64, 0i64, 0i64));
    let (chain, set_chain) = signal(Vec::<ChainAccount>::new());
    let token_store = StoredValue::new(token);

    Effect::new(move |_| {
        let token = token_store.get_value();
        spawn_local(async move {
            match api_post("/api/portal/view", &serde_json::json!({"token": token}), false).await {
                Ok(v) => {
                    set_name.set(v.get("display_name").and_then(|x| x.as_str()).unwrap_or("Investor").to_string());
                    set_amount.set(v.get("sst_amount").and_then(|x| x.as_str()).unwrap_or("").to_string());
                    set_closing.set(v.get("closing_date").and_then(|x| x.as_str()).unwrap_or("").to_string());
                    set_unlock.set(v.get("unlock_date").and_then(|x| x.as_str()).unwrap_or("").to_string());
                    set_unlock_at.set(v.get("unlock_at_ct").and_then(|x| x.as_str()).unwrap_or("").to_string());
                    set_wallet.set(v.get("wallet_address").and_then(|x| x.as_str()).unwrap_or("").to_string());
                    set_sub_status.set("active".to_string());
                    set_status.set(String::new());
                    let target = v.get("unlock_at").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    tick_countdown(target, set_remain);
                    let wallet = v.get("wallet_address").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let mut accounts = vec![fetch_chain_account("SST issuer account", ISSUER).await];
                    if !wallet.is_empty() {
                        accounts.push(fetch_chain_account("Your XRPL wallet", &wallet).await);
                    }
                    set_chain.set(accounts);
                }
                Err(_) => set_status.set("This private link is not available.".to_string()),
            }
        });
    });

    view! {
        <style>{GUI_CSS}</style>
        <section class="card">
            <div class="row" style="justify-content:space-between;">
                <h2 style="margin:0;">"Investor holdings"</h2>
                <Show when=move || !sub_status.get().is_empty() fallback=|| ()>
                    <span class="pill pill-ok">"Active subscription"</span>
                </Show>
            </div>
            <p class="note">{move || status.get()}</p>
            <p>"Welcome, "{move || name.get()}</p>
            <div class="kpi-grid">
                <div class="kpi"><div class="kpi-label">"SST holdings"</div><div class="kpi-value">{move || fmt_sst(&amount.get())}</div><div class="kpi-sub">"recorded on your subscription"</div></div>
                <div class="kpi"><div class="kpi-label">"Full payment date"</div><div class="kpi-value">{move || fmt_date(&closing.get())}</div><div class="kpi-sub">"PPM §3.3: twelve months from full payment"</div></div>
                <div class="kpi"><div class="kpi-label">"Rule 144 unlock date"</div><div class="kpi-value">{move || fmt_date(&unlock.get())}</div><div class="kpi-sub">{move || { let u = unlock_at.get(); if u.is_empty() { String::new() } else { format!("{} · 12:00 AM CT", fmt_date(&u)) } }}</div></div>
                <div class="kpi">
                    <div class="kpi-label">"Days remaining"</div>
                    <div class="kpi-value">{move || remain.get().0}</div>
                    <div class="countdown countdown-big">
                        <div><b>{move || remain.get().1}</b>"hours"</div>
                        <div><b>{move || remain.get().2}</b>"minutes"</div>
                        <div><b>{move || remain.get().3}</b>"seconds"</div>
                    </div>
                </div>
            </div>
        </section>

        <section class="card">
            <h2>"XRP Ledger snapshot"</h2>
            <p class="note">{move || if wallet.get().is_empty() { "No investor wallet is recorded on this subscription.".to_string() } else { format!("Investor wallet {}", wallet.get()) }}</p>
            <div class="doc-grid">
                {move || chain.get().into_iter().map(|a| view! {
                    <div class="doc-card">
                        <div style="flex:1;">
                            <h3>{a.label}</h3>
                            <p class="mono">{a.address.clone()}</p>
                            <div class="row"><span class="note">"Balance:"</span><b>{a.balance}</b></div>
                            <div class="row"><span class=pill_class("ok")>{a.status}</span>
                                <a class="btn-sm" href=format!("https://xrpscan.com/account/{}", a.address) target="_blank" rel="noreferrer">"View on XRPSCAN"</a>
                            </div>
                        </div>
                    </div>
                }).collect_view()}
            </div>
        </section>

        <section class="card">
            <h2>"Offering documents"</h2>
            <div class="doc-grid">
                <div class="doc-card">
                    <div class="doc-icon">"📄"</div>
                    <div style="flex:1;">
                        <h3>"Private Placement Memorandum"</h3>
                        <p class="note">"Supply Shock Treasury, Inc. offering memorandum."</p>
                        <div class="row"><a class="btn-sm" href="/documents/ppm/page-1.jpg" target="_blank" rel="noreferrer">"View"</a></div>
                    </div>
                </div>
                <div class="doc-card">
                    <div class="doc-icon">"📄"</div>
                    <div style="flex:1;">
                        <h3>"Officer Biography"</h3>
                        <p class="note">"Biography of Jonathan B. Roberts, Founder & CEO."</p>
                        <div class="row">
                            <a class="btn-sm" href="/documents/officer-biography/page-1d.jpg" target="_blank" rel="noreferrer">"View"</a>
                            <a class="btn-sm" href="/documents/officer-biography.pdf" target="_blank" rel="noreferrer">"Download PDF"</a>
                        </div>
                    </div>
                </div>
            </div>
            <p class="disclaimer">{DISCLAIMER}</p>
            <p>"Questions? "<a href="mailto:cfo@supplyshocktreasury.com" rel="noreferrer">"cfo@supplyshocktreasury.com"</a></p>
        </section>
    }
}

fn tick_countdown(unlock_at: String, set_remain: WriteSignal<(i64, i64, i64, i64)>) {
    spawn_local(async move {
        loop {
            let now = js_sys::Date::now();
            let target = js_sys::Date::parse(&unlock_at);
            let diff = ((target - now) / 1000.0).max(0.0) as i64;
            let days = diff / 86400;
            let hours = (diff % 86400) / 3600;
            let mins = (diff % 3600) / 60;
            let secs = diff % 60;
            set_remain.set((days, hours, mins, secs));
            sleep_ms(1000).await;
        }
    });
}

async fn fetch_text(url: &str) -> Result<String, String> {
    let resp = Request::get(url).send().await.map_err(|e| e.to_string())?;
    resp.text().await.map_err(|e| e.to_string())
}

async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

// ---------------------------------------------------------------------------
// Staff-only "Customize Layout".
// The signed-in role comes from the Worker (GET /api/portal/me). Only the
// "staff" role sees the customizer and only the "staff" role gets a saved
// custom background applied. Owner, CFO, investors, and signed-out visitors
// always see the standard on-brand theme. Preferences live only in this
// browser's localStorage under STAFF_THEME_KEY.
// ---------------------------------------------------------------------------

const STAFF_THEME_KEY: &str = "sst-staff-theme-v1";
const STAFF_PHOTO_MAX_EDGE: f64 = 1600.0;
const STAFF_PHOTO_MAX_DATA_URL: usize = 2_500_000;
const STAFF_UPLOAD_MAX_BYTES: f64 = 25.0 * 1024.0 * 1024.0;
const STAFF_DEFAULT_PICKER: &str = "#071426";

#[derive(Clone, Debug, PartialEq)]
struct StaffTheme {
    color: Option<String>,
    photo: Option<String>,
    /// Readability scrim strength over a photo, 0.0 to 0.9.
    tint: f64,
}

impl Default for StaffTheme {
    fn default() -> Self {
        Self { color: None, photo: None, tint: 0.45 }
    }
}

fn is_staff_role(role: &str) -> bool {
    role == "staff"
}

fn valid_hex_color(value: &str) -> Option<String> {
    let v = value.trim();
    if v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        Some(v.to_ascii_lowercase())
    } else {
        None
    }
}

fn valid_photo_data_url(value: &str) -> Option<String> {
    let ok_prefix = value.starts_with("data:image/jpeg;base64,") || value.starts_with("data:image/png;base64,") || value.starts_with("data:image/webp;base64,");
    let safe = value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | ';' | ',' | '/' | '+' | '=' | '.' | '-'));
    if ok_prefix && safe && value.len() <= STAFF_PHOTO_MAX_DATA_URL {
        Some(value.to_string())
    } else {
        None
    }
}

fn local_store() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}

fn load_staff_theme() -> StaffTheme {
    let mut theme = StaffTheme::default();
    let Some(raw) = portal_local_store().and_then(|s| s.get_item(STAFF_THEME_KEY).ok().flatten()) else {
        return theme;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return theme;
    };
    theme.color = v.get("color").and_then(|c| c.as_str()).and_then(valid_hex_color);
    theme.photo = v.get("photo").and_then(|p| p.as_str()).and_then(valid_photo_data_url);
    if let Some(t) = v.get("tint").and_then(|t| t.as_f64()) {
        theme.tint = t.clamp(0.0, 0.9);
    }
    theme
}

fn save_staff_theme(theme: &StaffTheme) -> bool {
    let Some(store) = portal_local_store() else { return false };
    if theme.color.is_none() && theme.photo.is_none() {
        let _ = store.remove_item(STAFF_THEME_KEY);
        return true;
    }
    let value = serde_json::json!({
        "color": theme.color,
        "photo": theme.photo,
        "tint": theme.tint,
    });
    store.set_item(STAFF_THEME_KEY, &value.to_string()).is_ok()
}

fn clear_saved_staff_theme() {
    if let Some(store) = portal_local_store() {
        let _ = store.remove_item(STAFF_THEME_KEY);
    }
}

fn body_style() -> Option<web_sys::CssStyleDeclaration> {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.body())
        .map(|b| b.style())
}

/// Remove every custom background style so the on-brand CSS shows again.
fn clear_staff_theme_styles() {
    if let Some(style) = body_style() {
        for prop in [
            "background-color",
            "background-image",
            "background-size",
            "background-position",
            "background-attachment",
            "background-repeat",
        ] {
            let _ = style.remove_property(prop);
        }
    }
}

/// Apply the saved staff theme, but only when the Worker confirmed role == "staff".
fn apply_staff_theme(role: &str, theme: &StaffTheme) {
    if !is_staff_role(role) {
        clear_staff_theme_styles();
        return;
    }
    let Some(style) = body_style() else { return };
    clear_staff_theme_styles();
    if let Some(color) = theme.color.as_deref().and_then(valid_hex_color) {
        let _ = style.set_property("background-color", &color);
    }
    if let Some(photo) = theme.photo.as_deref().and_then(valid_photo_data_url) {
        let tint = theme.tint.clamp(0.0, 0.9);
        let image = format!(
            "linear-gradient(rgba(7, 20, 38, {tint:.2}), rgba(7, 20, 38, {tint:.2})), url(\"{photo}\")"
        );
        let _ = style.set_property("background-image", &image);
        let _ = style.set_property("background-size", "cover");
        let _ = style.set_property("background-position", "center");
        let _ = style.set_property("background-attachment", "fixed");
        let _ = style.set_property("background-repeat", "no-repeat");
    }
}

/// Ask the Worker which role this bearer belongs to. Empty string = not signed in.
async fn fetch_portal_me() -> Option<serde_json::Value> {
    if session_token().is_empty() {
        return None;
    }
    api_get("/api/portal/me").await.ok()
}

/// Read an uploaded image in the browser, shrink it to fit STAFF_PHOTO_MAX_EDGE,
/// and return a JPEG data URL small enough for localStorage.
async fn compress_photo(file: web_sys::File) -> Result<String, String> {
    if file.size() > STAFF_UPLOAD_MAX_BYTES {
        return Err("That photo is too large. Please choose an image under 25 MB.".into());
    }
    if !file.type_().starts_with("image/") {
        return Err("Please choose an image file.".into());
    }
    let reader = web_sys::FileReader::new().map_err(|_| "Could not read that photo.".to_string())?;
    reader.read_as_data_url(&file).map_err(|_| "Could not read that photo.".to_string())?;
    // Wait for the FileReader to finish.
    let reader_done = js_sys::Promise::new(&mut |resolve, _| {
        let r = resolve.clone();
        let cb = Closure::<dyn FnMut()>::new(move || {
            let _ = r.call0(&wasm_bindgen::JsValue::NULL);
        });
        reader.set_onloadend(Some(cb.as_ref().unchecked_ref()));
        cb.forget();
    });
    let _ = wasm_bindgen_futures::JsFuture::from(reader_done).await;
    let data_url = reader
        .result()
        .ok()
        .and_then(|v| v.as_string())
        .ok_or_else(|| "Could not read that photo.".to_string())?;

    let img = web_sys::HtmlImageElement::new().map_err(|_| "Could not load that photo.".to_string())?;
    let img_for_wait = img.clone();
    let img_done = js_sys::Promise::new(&mut |resolve, reject| {
        let ok = resolve.clone();
        let onload = Closure::<dyn FnMut()>::new(move || {
            let _ = ok.call0(&wasm_bindgen::JsValue::NULL);
        });
        let bad = reject.clone();
        let onerror = Closure::<dyn FnMut()>::new(move || {
            let _ = bad.call0(&wasm_bindgen::JsValue::NULL);
        });
        img_for_wait.set_onload(Some(onload.as_ref().unchecked_ref()));
        img_for_wait.set_onerror(Some(onerror.as_ref().unchecked_ref()));
        onload.forget();
        onerror.forget();
    });
    img.set_src(&data_url);
    wasm_bindgen_futures::JsFuture::from(img_done)
        .await
        .map_err(|_| "That file could not be opened as an image.".to_string())?;

    let w = img.natural_width() as f64;
    let h = img.natural_height() as f64;
    if w < 1.0 || h < 1.0 {
        return Err("That file could not be opened as an image.".into());
    }
    let scale = (STAFF_PHOTO_MAX_EDGE / w.max(h)).min(1.0);
    let cw = (w * scale).round().max(1.0) as u32;
    let ch = (h * scale).round().max(1.0) as u32;
    let document = web_sys::window().and_then(|w| w.document()).ok_or("Browser unavailable.")?;
    let canvas: web_sys::HtmlCanvasElement = document
        .create_element("canvas")
        .map_err(|_| "Could not process that photo.".to_string())?
        .unchecked_into();
    canvas.set_width(cw);
    canvas.set_height(ch);
    let ctx: web_sys::CanvasRenderingContext2d = canvas
        .get_context("2d")
        .map_err(|_| "Could not process that photo.".to_string())?
        .ok_or("Could not process that photo.")?
        .unchecked_into();
    // Fill first so transparent PNGs become a solid background instead of black gaps.
    ctx.set_fill_style_str("#071426");
    ctx.fill_rect(0.0, 0.0, cw as f64, ch as f64);
    ctx.draw_image_with_html_image_element_and_dw_and_dh(&img, 0.0, 0.0, cw as f64, ch as f64)
        .map_err(|_| "Could not process that photo.".to_string())?;

    for quality in [0.82, 0.7, 0.55, 0.4] {
        let out = canvas
            .to_data_url_with_type_and_encoder_options("image/jpeg", &wasm_bindgen::JsValue::from_f64(quality))
            .map_err(|_| "Could not process that photo.".to_string())?;
        if out.len() <= STAFF_PHOTO_MAX_DATA_URL {
            return Ok(out);
        }
    }
    Err("That photo is still too large after resizing. Please choose a smaller image.".into())
}

const STAFF_THEME_CSS: &str = r#"
.staff-customize .swatch-row { display:flex; gap:12px; align-items:center; flex-wrap:wrap; margin:8px 0; }
.staff-customize input[type=color] { width:64px; height:44px; padding:2px; border:1px solid var(--gold); border-radius:6px; background:#08192c; cursor:pointer; }
.staff-customize input[type=range] { width:100%; accent-color: var(--gold); }
.staff-customize .hex { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; color: var(--gold); }
.staff-customize.card { padding: 12px 20px; }
.staff-customize h2 { margin-bottom: 4px; }
.staff-customize label { margin-top: 4px; }
.staff-customize .preview { height:56px; border:1px solid var(--line); border-radius:6px; margin:10px 0; background-size:cover; background-position:center; }
"#;

#[component]
fn StaffCustomizeLayout(role: ReadSignal<String>, can_customize: ReadSignal<bool>) -> impl IntoView {
    let (theme, set_theme) = signal(load_staff_theme());
    let (msg, set_msg) = signal(String::new());

    // Apply or remove the custom background whenever the role or theme changes.
    Effect::new(move |_| {
        let current_role = if can_customize.get() { "staff".to_string() } else { role.get() };
        let current = theme.get();
        apply_staff_theme(&current_role, &current);
    });
    on_cleanup(clear_staff_theme_styles);

    let commit = move |next: StaffTheme| {
        if !save_staff_theme(&next) {
            set_msg.set("Could not save in this browser (storage full or blocked). The look is applied for now.".into());
        }
        set_theme.set(next);
    };

    view! {
        <Show when=move || is_staff_role(&role.get()) || can_customize.get() fallback=|| ()>
            <style>{STAFF_THEME_CSS}</style>
            <section class="card staff-customize">
                <h2>"Customize Layout"</h2>
                <p class="note">"Staff only. Pick a background color or upload a photo for your portal workspace. Your choice is saved in this browser only."</p>

                <label>"Background color"</label>
                <div class="swatch-row">
                    <input
                        type="color"
                        aria-label="Background color wheel"
                        prop:value=move || theme.get().color.unwrap_or_else(|| STAFF_DEFAULT_PICKER.to_string())
                        on:input=move |ev| {
                            if let Some(c) = valid_hex_color(&event_target_value(&ev)) {
                                let mut next = theme.get_untracked();
                                next.color = Some(c);
                                commit(next);
                                set_msg.set("Background color saved.".into());
                            }
                        }
                    />
                    <span class="hex">{move || theme.get().color.unwrap_or_else(|| "On-brand default (#071426)".to_string())}</span>
                </div>

                <label>"Background photo"</label>
                <input type="file" accept="image/*" on:change=move |ev| {
                    let input: web_sys::HtmlInputElement = ev.target().unwrap().unchecked_into();
                    if let Some(file) = input.files().and_then(|f| f.get(0)) {
                        set_msg.set("Preparing photo…".into());
                        spawn_local(async move {
                            match compress_photo(file).await {
                                Ok(data) => {
                                    let mut next = theme.get_untracked();
                                    next.photo = Some(data);
                                    commit(next);
                                    set_msg.set("Background photo saved.".into());
                                }
                                Err(e) => set_msg.set(e),
                            }
                        });
                    }
                } />

                <Show when=move || theme.get().photo.is_some() fallback=|| ()>
                    <label>{move || format!("Photo readability tint: {}%", (theme.get().tint * 100.0).round() as i64)}</label>
                    <input
                        type="range"
                        min="0"
                        max="90"
                        step="5"
                        prop:value=move || ((theme.get().tint * 100.0).round() as i64).to_string()
                        on:input=move |ev| {
                            if let Ok(v) = event_target_value(&ev).parse::<f64>() {
                                let mut next = theme.get_untracked();
                                next.tint = (v / 100.0).clamp(0.0, 0.9);
                                commit(next);
                            }
                        }
                    />
                </Show>

                <div
                    class="preview"
                    style=move || {
                        let t = theme.get();
                        let color = t.color.clone().unwrap_or_else(|| STAFF_DEFAULT_PICKER.to_string());
                        match t.photo {
                            Some(p) => format!(
                                "background-color:{color};background-image:linear-gradient(rgba(7,20,38,{:.2}),rgba(7,20,38,{:.2})),url(\"{p}\");",
                                t.tint, t.tint
                            ),
                            None => format!("background-color:{color};"),
                        }
                    }
                ></div>

                <div class="row">
                    <button class="btn" type="button" on:click=move |_| {
                        let mut next = theme.get_untracked();
                        next.photo = None;
                        commit(next);
                        set_msg.set("Photo removed.".into());
                    }>"Remove Photo"</button>
                    <button class="btn" type="button" on:click=move |_| {
                        clear_saved_staff_theme();
                        set_theme.set(StaffTheme::default());
                        set_msg.set("Reset to the on-brand default.".into());
                    }>"Reset to On-Brand Default"</button>
                </div>
                <p class="toast">{move || msg.get()}</p>
            </section>
        </Show>
    }
}


// ---------------------------------------------------------------------------
// GUI-first workspace helpers (formatting, tables, document opening).
// ---------------------------------------------------------------------------

fn jstr(v: &serde_json::Value, key: &str) -> String {
    match v.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn jlist(v: &serde_json::Value, key: &str) -> Vec<serde_json::Value> {
    v.get(key).and_then(|x| x.as_array()).cloned().unwrap_or_default()
}

fn group_thousands(int_part: &str) -> String {
    let neg = int_part.starts_with('-');
    let digits: String = int_part.chars().filter(|c| c.is_ascii_digit()).collect();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if out.is_empty() {
        out.push('0');
    }
    if neg { format!("-{out}") } else { out }
}

/// "12345.5" -> "12,345.50" (keeps non-numeric text as-is).
fn fmt_number(raw: &str, decimals: usize) -> String {
    let cleaned: String = raw.trim().chars().filter(|c| *c != ',' && *c != '$').collect();
    let Ok(n) = cleaned.parse::<f64>() else { return raw.to_string() };
    let s = format!("{:.*}", decimals, n.abs());
    let (int_part, frac) = s.split_once('.').unwrap_or((s.as_str(), ""));
    let sign = if n < 0.0 { "-" } else { "" };
    if decimals == 0 {
        format!("{sign}{}", group_thousands(int_part))
    } else {
        format!("{sign}{}.{frac}", group_thousands(int_part))
    }
}

fn fmt_sst(raw: &str) -> String {
    if raw.trim().is_empty() {
        return "—".into();
    }
    let whole = raw.trim().chars().all(|c| c.is_ascii_digit() || c == ',');
    format!("{} SST", fmt_number(raw, if whole { 0 } else { 2 }))
}

fn fmt_usd(v: &serde_json::Value, key: &str) -> String {
    let Some(n) = v.get(key).and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))) else {
        return "—".into();
    };
    let s = fmt_number(&format!("{n:.2}"), 2);
    match s.strip_prefix('-') {
        Some(rest) => format!("-USD {rest}").replace("USD ", "$"),
        None => format!("USD {s}").replace("USD ", "$"),
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "2027-03-15" -> "Mar 15, 2027".
fn fmt_date(raw: &str) -> String {
    let d = raw.get(0..10).unwrap_or(raw);
    let parts: Vec<&str> = d.split('-').collect();
    if parts.len() == 3 {
        if let (Ok(y), Ok(m), Ok(day)) = (parts[0].parse::<i32>(), parts[1].parse::<usize>(), parts[2].parse::<u32>()) {
            if (1..=12).contains(&m) {
                return format!("{} {}, {}", MONTHS[m - 1], day, y);
            }
        }
    }
    if raw.is_empty() { "—".into() } else { raw.to_string() }
}

/// ISO timestamp -> "Dec 26, 2026, 3:05 PM CT" (falls back to the date).
fn fmt_datetime_ct(raw: &str) -> String {
    if raw.is_empty() {
        return "—".into();
    }
    let ms = js_sys::Date::parse(raw);
    if ms.is_nan() {
        return fmt_date(raw);
    }
    let opts = js_sys::Object::new();
    let set = |k: &str, v: &str| {
        let _ = js_sys::Reflect::set(&opts, &k.into(), &v.into());
    };
    set("timeZone", "America/Chicago");
    set("month", "short");
    set("day", "numeric");
    set("year", "numeric");
    set("hour", "numeric");
    set("minute", "2-digit");
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms));
    let s = d.to_locale_string("en-US", &opts).as_string().unwrap_or_else(|| fmt_date(raw));
    format!("{s} CT")
}

fn fmt_minutes(v: &serde_json::Value) -> String {
    let Some(m) = v.get("duration_minutes").and_then(|x| x.as_i64()) else {
        return "In progress".into();
    };
    format!("{}h {:02}m", m / 60, m % 60)
}

fn fmt_bytes(v: &serde_json::Value) -> String {
    let Some(b) = v.get("size_bytes").and_then(|x| x.as_f64()) else { return "—".into() };
    if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{b:.0} bytes")
    }
}

fn role_label(role: &str) -> &'static str {
    match role {
        "owner" => "Owner",
        "cfo" => "CFO",
        "staff" => "Staff",
        _ => "Signed in",
    }
}

fn short_wallet(w: &str) -> String {
    if w.is_empty() {
        "—".into()
    } else if w.len() > 16 {
        format!("{}…{}", &w[..8], &w[w.len() - 6..])
    } else {
        w.to_string()
    }
}

fn pill_class(status: &str) -> &'static str {
    let s = status.to_ascii_lowercase();
    if s.contains("frozen") || s.contains("revoked") || s.contains("review") || s.contains("fail") {
        "pill pill-warn"
    } else if s.contains("active") || s == "ok" || s.contains("sent") || s.contains("complete") || s.contains("posted") {
        "pill pill-ok"
    } else {
        "pill"
    }
}

fn pretty_status(status: &str) -> String {
    if status.is_empty() {
        return "—".into();
    }
    let s = status.replace('_', " ").to_ascii_lowercase();
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

fn friendly_error(e: &str) -> String {
    match e {
        "unauthorized" => "Not signed in, or this role secret was not recognized.".into(),
        "forbidden" => "This area is limited to the owner and CFO.".into(),
        "assistant_unconfigured" => "The assistant is not connected yet.".into(),
        "mercury_unconfigured" => "Mercury is not connected yet.".into(),
        other => format!("Could not load: {other}"),
    }
}

/// Open a stored portal document in a new tab (authorized fetch, then a blob URL).
async fn open_portal_document(id: String) -> Result<(), String> {
    let url = format!("{}/api/portal/documents/{id}", api_base());
    let resp = Request::get(&url)
        .header("Authorization", &format!("Bearer {}", session_token()))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err("Could not open that document.".into());
    }
    let ctype = resp.headers().get("content-type").unwrap_or_else(|| "application/octet-stream".into());
    let bytes = resp.binary().await.map_err(|e| e.to_string())?;
    let array = js_sys::Uint8Array::from(bytes.as_slice());
    let parts = js_sys::Array::new();
    parts.push(&array);
    let bag = web_sys::BlobPropertyBag::new();
    bag.set_type(&ctype);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &bag).map_err(|_| "Could not open that document.".to_string())?;
    let href = web_sys::Url::create_object_url_with_blob(&blob).map_err(|_| "Could not open that document.".to_string())?;
    if let Some(w) = web_sys::window() {
        let _ = w.open_with_url_and_target(&href, "_blank");
    }
    Ok(())
}

fn assistant_reply_text(v: &serde_json::Value) -> String {
    let up = v.get("upstream").unwrap_or(v);
    for key in ["output_text", "text", "answer", "response"] {
        if let Some(s) = up.get(key).and_then(|x| x.as_str()) {
            return s.to_string();
        }
    }
    if let Some(s) = up
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
    {
        return s.to_string();
    }
    if let Some(items) = up.get("output").and_then(|o| o.as_array()) {
        let mut out = String::new();
        for item in items {
            if let Some(content) = item.get("content").and_then(|c| c.as_array()) {
                for part in content {
                    if let Some(t) = part.get("text").and_then(|t| t.as_str()) {
                        if !out.is_empty() {
                            out.push('\n');
                        }
                        out.push_str(t);
                    }
                }
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    "The assistant replied. Use >_ Terminal to see the full response.".into()
}

#[derive(Clone, Debug, Default, PartialEq)]
struct ChainAccount {
    label: String,
    address: String,
    balance: String,
    sequence: String,
    status: String,
}

async fn fetch_chain_account(label: &str, address: &str) -> ChainAccount {
    let mut acc = ChainAccount { label: label.into(), address: address.into(), ..Default::default() };
    let url = format!("https://api.xrpscan.com/api/v1/account/{address}");
    match fetch_text(&url).await.ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
        Some(v) => {
            let bal = v.get("xrpBalance").map(|b| match b {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            }).unwrap_or_default();
            acc.balance = if bal.is_empty() { "—".into() } else { format!("{} XRP", fmt_number(&bal, 2)) };
            acc.sequence = jstr(&v, "sequence");
            acc.status = "Live on XRPSCAN".into();
        }
        None => {
            acc.balance = "—".into();
            acc.status = "Snapshot unavailable right now".into();
        }
    }
    acc
}


const GUI_CSS: &str = r#"
.portal-head { display:flex; align-items:center; gap:22px; }
.portal-head .brand { flex:1; }
.term-toggle { appearance:none; border:1px solid var(--gold); background:rgba(7,20,38,0.6); color:var(--gold); font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size:14px; padding:8px 14px; border-radius:6px; cursor:pointer; letter-spacing:0.03em; }
.term-toggle:hover, .term-toggle.on { background:rgba(197,160,89,0.18); }
.portal-tabs { display:flex; gap:6px; flex-wrap:wrap; border-bottom:1px solid var(--line); margin:6px 0 18px; padding-bottom:0; }
.portal-tabs button { appearance:none; background:transparent; border:1px solid transparent; border-bottom:none; color:var(--muted); font-family:inherit; font-size:15px; padding:10px 14px; border-radius:6px 6px 0 0; cursor:pointer; letter-spacing:0.03em; }
.portal-tabs button:hover { color:var(--text); }
.portal-tabs button.active { color:var(--gold); border-color:var(--line); background:var(--card); margin-bottom:-1px; border-bottom:1px solid var(--card); }
.kpi-grid { display:grid; grid-template-columns:repeat(4, minmax(0,1fr)); gap:12px; margin:4px 0 8px; }
.kpi { background:var(--card); border:1px solid var(--line); border-radius:8px; padding:14px 16px; }
.kpi .kpi-label { color:var(--muted); font-size:13px; letter-spacing:0.06em; text-transform:uppercase; }
.kpi .kpi-value { color:var(--gold); font-size:26px; margin-top:6px; line-height:1.15; word-break:break-word; }
.kpi .kpi-sub { color:var(--muted); font-size:13px; margin-top:4px; }
.table-wrap { overflow-x:auto; margin-top:10px; }
table.gui { width:100%; border-collapse:collapse; font-size:15px; }
table.gui th { text-align:left; color:var(--gold); font-weight:normal; letter-spacing:0.05em; font-size:13px; text-transform:uppercase; border-bottom:1px solid var(--line); padding:8px 10px; white-space:nowrap; }
table.gui td { border-bottom:1px solid rgba(197,160,89,0.15); padding:9px 10px; vertical-align:top; }
table.gui tr:hover td { background:rgba(197,160,89,0.05); }
.pill { display:inline-block; border:1px solid var(--line); border-radius:999px; padding:2px 10px; font-size:12.5px; color:var(--text); white-space:nowrap; }
.pill-ok { border-color:rgba(120,200,140,0.6); color:#a9e0b6; background:rgba(80,160,100,0.12); }
.pill-warn { border-color:#f0d48a; color:#f5d400; background:rgba(245,212,0,0.10); }
.btn-sm { appearance:none; border:1px solid var(--gold); background:transparent; color:var(--gold); font-family:inherit; font-size:13px; padding:5px 10px; border-radius:4px; cursor:pointer; }
.btn-sm:hover { background:rgba(197,160,89,0.15); }
.empty { color:var(--muted); font-style:italic; padding:10px 0; }
.role-badge { display:inline-block; margin-left:8px; }
.doc-grid { display:grid; grid-template-columns:repeat(2, minmax(0,1fr)); gap:12px; margin-top:10px; }
.doc-card { border:1px solid var(--line); border-radius:8px; padding:14px 16px; background:#08192c; display:flex; gap:14px; align-items:center; }
.doc-card .doc-icon { font-size:28px; }
.doc-card h3 { margin:0 0 4px; font-size:16px; }
.doc-card .row { margin:6px 0 0; }
.countdown-big b { font-size:30px; }
.link-box { display:flex; gap:10px; align-items:center; flex-wrap:wrap; margin-top:8px; }
.assistant-reply { white-space:pre-wrap; background:#08192c; border:1px solid var(--line); border-radius:6px; padding:12px 14px; margin-top:10px; }
.term-drawer { position:fixed; left:0; right:0; bottom:0; z-index:50; background:#03080f; border-top:2px solid var(--gold); box-shadow:0 -8px 30px rgba(0,0,0,0.6); font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; color:#d6f5d6; }
.term-drawer .term-bar { display:flex; justify-content:space-between; align-items:center; padding:8px 16px; border-bottom:1px solid rgba(197,160,89,0.35); color:var(--gold); font-size:13px; }
.term-drawer .term-out { height:260px; overflow:auto; padding:10px 16px; font-size:13px; white-space:pre-wrap; word-break:break-word; }
.term-drawer .term-out .cmd { color:var(--gold); }
.term-drawer .term-out .err { color:#f5d400; }
.term-drawer .term-in { display:flex; align-items:center; gap:8px; padding:8px 16px 12px; border-top:1px solid rgba(197,160,89,0.25); }
.term-drawer .term-in span { color:var(--gold); }
.term-drawer .term-in input { flex:1; background:transparent; border:none; outline:none; color:#d6f5d6; font-family:inherit; font-size:14px; padding:4px 0; }
.term-close { appearance:none; background:transparent; border:1px solid var(--gold); color:var(--gold); border-radius:4px; padding:3px 10px; cursor:pointer; font-family:inherit; }
@media (max-width:760px) { .kpi-grid { grid-template-columns:repeat(2, minmax(0,1fr)); } .doc-grid { grid-template-columns:1fr; } .portal-head { flex-wrap:wrap; } }
"#;

#[component]
fn InvestorTable(rows: ReadSignal<Vec<serde_json::Value>>) -> impl IntoView {
    view! {
        <div class="table-wrap">
            {move || {
                let list = rows.get();
                if list.is_empty() {
                    return view! { <p class="empty">"No investors to show yet."</p> }.into_any();
                }
                view! {
                    <table class="gui">
                        <thead><tr>
                            <th>"Investor"</th><th>"Email"</th><th>"SST amount"</th><th>"Full payment"</th><th>"Rule 144 date"</th><th>"Wallet"</th><th>"Status"</th>
                        </tr></thead>
                        <tbody>
                            {list.into_iter().map(|r| {
                                let status = jstr(&r, "status");
                                let wallet = jstr(&r, "wallet_address");
                                view! {
                                    <tr>
                                        <td>{jstr(&r, "full_name")}</td>
                                        <td>{jstr(&r, "email")}</td>
                                        <td>{fmt_sst(&jstr(&r, "sst_amount"))}</td>
                                        <td>{fmt_date(&jstr(&r, "closing_date"))}</td>
                                        <td>{fmt_date(&jstr(&r, "unlock_date"))}</td>
                                        <td class="mono" title=wallet.clone()>{short_wallet(&wallet)}</td>
                                        <td><span class=pill_class(&status)>{pretty_status(&status)}</span></td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any()
            }}
        </div>
    }
}


#[derive(Clone, Debug, PartialEq)]
struct TermLine {
    kind: &'static str, // "cmd" | "out" | "err"
    text: String,
}

const TERMINAL_HELP: &str = "Available commands:
  help                 Show this list
  status               Show the signed-in role (GET /api/portal/me)
  investors            List investors (GET /api/portal/investors)
  docs                 List documents (GET /api/portal/documents)
  timesheets           List timesheets (GET /api/portal/timesheets)
  chat                 Show team chat (GET /api/portal/chat)
  settings             Show portal settings (GET /api/portal/settings)
  mercury              Mercury accounts and balances (owner and CFO)
  transactions         Recent Mercury transactions (owner and CFO)
  payer <name>         Payment lookup by payer name (owner and CFO)
  audit                Show the audit log (GET /api/portal/audit)
  clear                Clear this terminal";

#[component]
fn AdminCommandCenter(terminal_open: ReadSignal<bool>, set_terminal_open: WriteSignal<bool>) -> impl IntoView {
    let (notice, set_notice) = signal(String::new());
    let (investors, set_investors) = signal(Vec::<serde_json::Value>::new());
    let (investors_err, set_investors_err) = signal(String::new());
    let (link, set_link) = signal(String::new());
    let (docs, set_docs) = signal(Vec::<serde_json::Value>::new());
    let (docs_msg, set_docs_msg) = signal(String::new());
    let (chat, set_chat) = signal(Vec::<serde_json::Value>::new());
    let (timesheets, set_timesheets) = signal(Vec::<serde_json::Value>::new());
    let (timesheets_msg, set_timesheets_msg) = signal(String::new());
    let (accounts, set_accounts) = signal(Vec::<serde_json::Value>::new());
    let (transactions, set_transactions) = signal(Vec::<serde_json::Value>::new());
    let (mercury_msg, set_mercury_msg) = signal(String::new());
    let (lookup, set_lookup) = signal(serde_json::Value::Null);
    let (lookup_msg, set_lookup_msg) = signal(String::new());
    let (assistant, set_assistant) = signal(String::new());
    let (settings, set_settings) = signal(serde_json::json!({}));
    let (full_name, set_full_name) = signal(String::new());
    let (email, set_email) = signal(String::new());
    let (closing, set_closing) = signal(String::new());
    let (amount, set_amount) = signal(String::new());
    let (wallet, set_wallet) = signal(String::new());
    let (chat_body, set_chat_body) = signal(String::new());
    let (payer, set_payer) = signal(String::new());
    let (prompt, set_prompt) = signal(String::new());
    let (worker_name, set_worker_name) = signal("Operations Coordinator".to_string());
    let (tab, set_tab) = signal("overview".to_string());
    // Role reported by the Worker for the saved bearer ("" until confirmed).
    let (role, set_role) = signal(String::new());
    let (can_terminal, set_can_terminal) = signal(false);
    let (can_customize, set_can_customize) = signal(false);
    let (is_account, set_is_account) = signal(false);
    let (_account_name, set_account_name) = signal(String::new());
    let (passkey_count, set_passkey_count) = signal(0usize);
    let (passkey_offer, set_passkey_offer) = signal(false);
    let (term_lines, set_term_lines) = signal(vec![TermLine {
        kind: "out",
        text: "Supply Shock Treasury portal terminal. Type 'help' for commands.".into(),
    }]);
    let (term_input, set_term_input) = signal(String::new());
    // Keep the newest terminal output in view.
    Effect::new(move |_| {
        let _ = term_lines.get();
        let _ = terminal_open.get();
        if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.query_selector(".term-out").ok().flatten()) {
            el.set_scroll_top(el.scroll_height());
        }
    });

    let signed_in = move || !role.get().is_empty();
    let finance_role = move || matches!(role.get().as_str(), "owner" | "cfo");

    let load_investors = move || {
        spawn_local(async move {
            match api_get("/api/portal/investors").await {
                Ok(v) => { set_investors.set(jlist(&v, "investors")); set_investors_err.set(String::new()); }
                Err(e) => set_investors_err.set(friendly_error(&e)),
            }
        });
    };
    let load_docs = move || {
        spawn_local(async move {
            match api_get("/api/portal/documents").await {
                Ok(v) => { set_docs.set(jlist(&v, "documents")); set_docs_msg.set(String::new()); }
                Err(e) => set_docs_msg.set(friendly_error(&e)),
            }
        });
    };
    let load_chat = move || {
        spawn_local(async move {
            if let Ok(v) = api_get("/api/portal/chat").await {
                set_chat.set(jlist(&v, "messages"));
            }
        });
    };
    let load_timesheets = move || {
        spawn_local(async move {
            match api_get("/api/portal/timesheets").await {
                Ok(v) => { set_timesheets.set(jlist(&v, "timesheets")); set_timesheets_msg.set(String::new()); }
                Err(e) => set_timesheets_msg.set(friendly_error(&e)),
            }
        });
    };
    let load_accounts = move || {
        spawn_local(async move {
            match api_get("/api/portal/mercury/accounts").await {
                Ok(v) => {
                    if v.get("error").is_some() && v.get("accounts").is_none() {
                        set_mercury_msg.set(friendly_error(&jstr(&v, "error")));
                    } else {
                        set_accounts.set(jlist(&v, "accounts"));
                        set_mercury_msg.set(String::new());
                    }
                }
                Err(e) => set_mercury_msg.set(friendly_error(&e)),
            }
        });
    };
    let load_transactions = move || {
        spawn_local(async move {
            match api_get("/api/portal/mercury/transactions").await {
                Ok(v) => {
                    if v.get("error").is_some() && v.get("transactions").is_none() {
                        set_mercury_msg.set(friendly_error(&jstr(&v, "error")));
                    } else {
                        set_transactions.set(jlist(&v, "transactions"));
                        set_mercury_msg.set(String::new());
                    }
                }
                Err(e) => set_mercury_msg.set(friendly_error(&e)),
            }
        });
    };

    let refresh = move || {
        load_investors();
        load_docs();
        load_chat();
        load_timesheets();
        spawn_local(async move {
            if let Ok(v) = api_get("/api/portal/settings").await {
                set_settings.set(v);
            }
        });
    };

    let check_role = move || {
        spawn_local(async move {
            let me = fetch_portal_me().await;
            let r = me.as_ref().map(|v| jstr(v, "role")).unwrap_or_default();
            if r.is_empty() && !session_token().is_empty() {
                // Expired or revoked session: clear it quietly.
                save_session_token("");
            }
            let finance = matches!(r.as_str(), "owner" | "cfo");
            let term = me.as_ref().map(|v| jbool(v, "can_use_terminal")).unwrap_or(false);
            set_can_terminal.set(term && !r.is_empty());
            set_can_customize.set(me.as_ref().map(|v| jbool(v, "can_customize")).unwrap_or(false) && !r.is_empty());
            set_is_account.set(me.as_ref().map(|v| jbool(v, "account")).unwrap_or(false));
            set_account_name.set(me.as_ref().map(|v| jstr(v, "display_name")).unwrap_or_default());
            set_passkey_count.set(me.as_ref().and_then(|v| v.get("passkey_count")).and_then(|v| v.as_u64()).unwrap_or(0) as usize);
            if !term {
                set_terminal_open.set(false);
            }
            set_role.set(r.clone());
            if !r.is_empty() {
                refresh();
                if finance {
                    load_accounts();
                }
            }
        });
    };
    // A saved tab secret: confirm the role on load so a staff layout survives reloads.
    check_role();

    let term_push = move |kind: &'static str, text: String| {
        set_term_lines.update(|l| l.push(TermLine { kind, text }));
    };

    let run_terminal = move || {
        let raw = term_input.get_untracked();
        let line = raw.trim().to_string();
        set_term_input.set(String::new());
        if line.is_empty() {
            return;
        }
        term_push("cmd", format!("sst-portal> {line}"));
        let mut parts = line.splitn(2, char::is_whitespace);
        let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
        let arg = parts.next().unwrap_or("").trim().to_string();
        let show = move |label: &'static str, res: Result<serde_json::Value, String>| {
            match res {
                Ok(v) => term_push("out", format!("{label}\n{}", serde_json::to_string_pretty(&v).unwrap_or_default())),
                Err(e) => term_push("err", format!("{label}: {}", friendly_error(&e))),
            }
        };
        match cmd.as_str() {
            "help" => term_push("out", TERMINAL_HELP.into()),
            "clear" => set_term_lines.set(Vec::new()),
            "status" => spawn_local(async move { show("GET /api/portal/me", api_get("/api/portal/me").await) }),
            "investors" => spawn_local(async move { show("GET /api/portal/investors", api_get("/api/portal/investors").await) }),
            "docs" | "documents" => spawn_local(async move { show("GET /api/portal/documents", api_get("/api/portal/documents").await) }),
            "timesheets" => spawn_local(async move { show("GET /api/portal/timesheets", api_get("/api/portal/timesheets").await) }),
            "chat" => spawn_local(async move { show("GET /api/portal/chat", api_get("/api/portal/chat").await) }),
            "settings" => spawn_local(async move { show("GET /api/portal/settings", api_get("/api/portal/settings").await) }),
            "mercury" | "accounts" => spawn_local(async move { show("GET /api/portal/mercury/accounts", api_get("/api/portal/mercury/accounts").await) }),
            "transactions" => spawn_local(async move { show("GET /api/portal/mercury/transactions", api_get("/api/portal/mercury/transactions").await) }),
            "audit" => spawn_local(async move { show("GET /api/portal/audit", api_get("/api/portal/audit").await) }),
            "payer" => {
                if arg.is_empty() {
                    term_push("err", "Usage: payer <name>".into());
                } else {
                    spawn_local(async move {
                        let body = serde_json::json!({ "payer_name": arg });
                        show("POST /api/portal/payments/lookup", api_post("/api/portal/payments/lookup", &body, true).await);
                    });
                }
            }
            other => term_push("err", format!("Unknown command '{other}'. Type 'help'.")),
        }
    };

    let tab_button = move |id: &'static str, label: &'static str| {
        view! {
            <button
                type="button"
                class=move || if tab.get() == id { "active" } else { "" }
                on:click=move |_| set_tab.set(id.to_string())
            >{label}</button>
        }
    };

    view! {
        <style>{GUI_CSS}</style>

        // ---------- Signed out: username + password sign-in ----------
        <Show when=move || !signed_in() fallback=|| ()>
            <SignInCard
                notice=notice
                set_notice=set_notice
                on_signed_in=Callback::new(move |_| {
                    set_notice.set(String::new());
                    set_passkey_offer.set(true);
                    check_role();
                })
            />
        </Show>

        // ---------- Signed in: GUI workspace ----------
        <Show when=signed_in fallback=|| ()>
            <section class="card">
                <div class="row" style="justify-content:space-between;">
                    <h2 style="margin:0;">"Command Center" <span class=move || pill_class("active") class:role-badge=true>{move || format!("{} · {}", role_label(&role.get()), match role.get().as_str() { "owner" => "Jonathan B. Roberts", "cfo" => "Chief Financial Officer", "staff" => "Operations Coordinator", _ => "" })}</span></h2>
                    <div class="row">
                        <Show when=move || can_terminal.get() fallback=|| ()>
                            <button
                                class=move || if terminal_open.get() { "term-toggle on" } else { "term-toggle" }
                                type="button"
                                aria-expanded=move || terminal_open.get().to_string()
                                on:click=move |_| set_terminal_open.update(|o| *o = !*o)
                            >">_ Terminal"</button>
                        </Show>
                        <button class="btn-sm" type="button" on:click=move |_| set_tab.set("security".into())>"Security / Passkey"</button>
                        <button class="btn-sm" type="button" on:click=move |_| { refresh(); if finance_role() { load_accounts(); } }>"Refresh"</button>
                        <a class="btn" href=move || settings.get().get("zoom_url").and_then(|v| v.as_str()).unwrap_or("#").to_string() target="_blank" rel="noreferrer">"Launch Zoom"</a>
                        <button class="btn-sm" type="button" on:click=move |_| {
                            let logout_token = session_token();
                            spawn_local(async move {
                                let url = format!("{}/api/portal/auth/logout", api_base());
                                let _ = Request::post(&url)
                                    .header("Authorization", &format!("Bearer {logout_token}"))
                                    .send()
                                    .await;
                            });
                            save_session_token("");
                            set_role.set(String::new());
                            set_can_terminal.set(false);
                            set_can_customize.set(false);
                            set_passkey_offer.set(false);
                            set_tab.set("overview".into());
                            set_notice.set("Signed out.".into());
                            set_terminal_open.set(false);
                        }>"Sign out"</button>
                    </div>
                </div>
                <p class="toast">{move || notice.get()}</p>
                <Show when=move || passkey_offer.get() && is_account.get() && passkey_count.get() == 0 && passkey_supported() fallback=|| ()>
                    <div class="passkey-offer row" style="justify-content:space-between;">
                        <span>"Want faster sign-in next time? Add Face ID, Touch ID, or your fingerprint."</span>
                        <div class="row">
                            <button class="btn" type="button" on:click=move |_| {
                                set_notice.set("Follow the prompt on your device…".into());
                                spawn_local(async move {
                                    match register_passkey().await {
                                        Ok(()) => { set_notice.set("Passkey saved. You can now sign in with Face ID / fingerprint.".into()); set_passkey_offer.set(false); check_role(); }
                                        Err(e) => set_notice.set(e),
                                    }
                                });
                            }>"Add Face ID / Touch ID Passkey"</button>
                            <button class="btn-sm" type="button" on:click=move |_| set_passkey_offer.set(false)>"Not now"</button>
                        </div>
                    </div>
                </Show>
            </section>

            <nav class="portal-tabs" aria-label="Portal sections">
                {tab_button("overview", "Overview / Investors")}
                {tab_button("documents", "Documents")}
                {tab_button("chat", "Team Chat")}
                {tab_button("timesheets", "Timesheets")}
                {tab_button("finances", "Finances (Mercury & Sheets)")}
                {tab_button("assistant", "Assistant")}
                {tab_button("security", "Security")}
                <Show when=move || role.get() == "owner" fallback=|| ()>
                    {tab_button("team", "Team Accounts")}
                </Show>
            </nav>

            <Show when=move || tab.get() == "security" fallback=|| ()>
                <SecurityPanel account=is_account passkey_count=passkey_count set_passkey_count=set_passkey_count notice=notice set_notice=set_notice />
            </Show>
            <Show when=move || tab.get() == "team" && role.get() == "owner" fallback=|| ()>
                <TeamAccountsPanel />
            </Show>

            // Staff-only customizer (renders nothing for owner/CFO).
            <StaffCustomizeLayout role=role can_customize=can_customize />

            // ----- Overview / Investors -----
            <Show when=move || tab.get() == "overview" fallback=|| ()>
                <div class="kpi-grid">
                    <div class="kpi"><div class="kpi-label">"Investors"</div><div class="kpi-value">{move || investors.get().len()}</div><div class="kpi-sub">"subscriptions on record"</div></div>
                    <div class="kpi"><div class="kpi-label">"Active"</div><div class="kpi-value">{move || investors.get().iter().filter(|r| jstr(r, "status") == "active").count()}</div><div class="kpi-sub">"active subscriptions"</div></div>
                    <div class="kpi"><div class="kpi-label">"Total SST"</div><div class="kpi-value">{move || {
                        let total: f64 = investors.get().iter().filter_map(|r| jstr(r, "sst_amount").replace(',', "").parse::<f64>().ok()).sum();
                        fmt_sst(&format!("{total}"))
                    }}</div><div class="kpi-sub">"across all investors"</div></div>
                    <div class="kpi"><div class="kpi-label">"Documents"</div><div class="kpi-value">{move || docs.get().len()}</div><div class="kpi-sub">"files in the portal"</div></div>
                </div>

                <section class="card">
                    <div class="row" style="justify-content:space-between;">
                        <h2 style="margin:0;">"Investors"</h2>
                        <button class="btn-sm" type="button" on:click=move |_| load_investors()>"Refresh list"</button>
                    </div>
                    <p class="toast">{move || investors_err.get()}</p>
                    <InvestorTable rows=investors />
                </section>

                <section class="card">
                    <h2>"Enter investor"</h2>
                    <div class="portal-grid">
                        <div><label>"Full name"</label>
                        <input type="text" prop:value=move || full_name.get() on:input=move |ev| set_full_name.set(event_target_value(&ev)) /></div>
                        <div><label>"Email"</label>
                        <input type="email" prop:value=move || email.get() on:input=move |ev| set_email.set(event_target_value(&ev)) /></div>
                        <div><label>"Full payment date (YYYY-MM-DD)"</label>
                        <input type="text" prop:value=move || closing.get() on:input=move |ev| set_closing.set(event_target_value(&ev)) /></div>
                        <div><label>"SST amount"</label>
                        <input type="text" prop:value=move || amount.get() on:input=move |ev| set_amount.set(event_target_value(&ev)) /></div>
                        <div><label>"XRPL wallet (optional)"</label>
                        <input type="text" prop:value=move || wallet.get() on:input=move |ev| set_wallet.set(event_target_value(&ev)) /></div>
                    </div>
                    <button class="btn" type="button" on:click=move |_| {
                        let body = serde_json::json!({
                            "full_name": full_name.get(),
                            "email": email.get(),
                            "closing_date": closing.get(),
                            "sst_amount": amount.get(),
                            "wallet_address": wallet.get()
                        });
                        spawn_local(async move {
                            match api_post("/api/portal/investors", &body, true).await {
                                Ok(v) => {
                                    set_link.set(v.get("private_link").and_then(|x| x.as_str()).unwrap_or("").to_string());
                                    set_notice.set("Investor created. Copy the private link now; it is shown once.".into());
                                    load_investors();
                                }
                                Err(e) => set_notice.set(friendly_error(&e)),
                            }
                        });
                    }>"Create investor and mint link"</button>
                    <Show when=move || !link.get().is_empty() fallback=|| ()>
                        <div class="link-box"><span class="note">"Private link:"</span><span class="mono">{move || link.get()}</span></div>
                    </Show>
                </section>
            </Show>

            // ----- Documents -----
            <Show when=move || tab.get() == "documents" fallback=|| ()>
                <section class="card">
                    <div class="row" style="justify-content:space-between;">
                        <h2 style="margin:0;">"Documents"</h2>
                        <button class="btn-sm" type="button" on:click=move |_| load_docs()>"Refresh"</button>
                    </div>
                    <label>"Upload a document"</label>
                    <input type="file" on:change=move |ev| {
                        let input: web_sys::HtmlInputElement = ev.target().unwrap().unchecked_into();
                        if let Some(files) = input.files() {
                            if let Some(file) = files.get(0) {
                                set_docs_msg.set("Uploading…".into());
                                spawn_local(async move {
                                    let form = web_sys::FormData::new().unwrap();
                                    let _ = form.append_with_blob("file", &file);
                                    let url = format!("{}/api/portal/documents", api_base());
                                    let ok = Request::post(&url)
                                        .header("Authorization", &format!("Bearer {}", session_token()))
                                        .body(form)
                                        .unwrap()
                                        .send()
                                        .await
                                        .map(|r| r.ok())
                                        .unwrap_or(false);
                                    set_docs_msg.set(if ok { "Upload complete.".into() } else { "Upload failed.".into() });
                                    load_docs();
                                });
                            }
                        }
                    } />
                    <p class="toast">{move || docs_msg.get()}</p>
                    <div class="table-wrap">
                        {move || {
                            let list = docs.get();
                            if list.is_empty() {
                                return view! { <p class="empty">"No documents uploaded yet."</p> }.into_any();
                            }
                            view! {
                                <table class="gui">
                                    <thead><tr><th>"File"</th><th>"Type"</th><th>"Size"</th><th>"Uploaded by"</th><th>"Uploaded"</th><th>""</th></tr></thead>
                                    <tbody>
                                        {list.into_iter().map(|d| {
                                            let id = jstr(&d, "id");
                                            view! {
                                                <tr>
                                                    <td>{jstr(&d, "filename")}</td>
                                                    <td>{jstr(&d, "content_type")}</td>
                                                    <td>{fmt_bytes(&d)}</td>
                                                    <td>{jstr(&d, "uploaded_by")}</td>
                                                    <td>{fmt_datetime_ct(&jstr(&d, "created_at"))}</td>
                                                    <td><button class="btn-sm" type="button" on:click=move |_| {
                                                        let id = id.clone();
                                                        spawn_local(async move {
                                                            if let Err(e) = open_portal_document(id).await { set_docs_msg.set(e); }
                                                        });
                                                    }>"View"</button></td>
                                                </tr>
                                            }
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            }.into_any()
                        }}
                    </div>
                </section>
            </Show>

            // ----- Team chat -----
            <Show when=move || tab.get() == "chat" fallback=|| ()>
                <section class="card">
                    <div class="row" style="justify-content:space-between;">
                        <h2 style="margin:0;">"Team Chat"</h2>
                        <button class="btn-sm" type="button" on:click=move |_| load_chat()>"Refresh"</button>
                    </div>
                    {move || {
                        let msgs = chat.get();
                        if msgs.is_empty() {
                            return view! { <p class="empty">"No messages yet."</p> }.into_any();
                        }
                        msgs.into_iter().map(|msg| {
                            let name = jstr(&msg, "sender_name");
                            let title = jstr(&msg, "sender_title");
                            let photo = { let p = jstr(&msg, "sender_photo"); if p.is_empty() { "/sts-logo.png".to_string() } else { p } };
                            let body = jstr(&msg, "body");
                            let when = fmt_datetime_ct(&jstr(&msg, "created_at"));
                            view! {
                                <div class="chat-row">
                                    <img class="avatar" src=photo alt="" />
                                    <div>
                                        <b>{name}</b>
                                        <span class="note">" · "{title}" · "{when}</span>
                                        <p>{body}</p>
                                    </div>
                                </div>
                            }
                        }).collect_view().into_any()
                    }}
                    <div class="row">
                        <input type="text" placeholder="Write a message" prop:value=move || chat_body.get() on:input=move |ev| set_chat_body.set(event_target_value(&ev)) />
                        <button class="btn" type="button" on:click=move |_| {
                            let body = serde_json::json!({"body": chat_body.get()});
                            spawn_local(async move {
                                let _ = api_post("/api/portal/chat", &body, true).await;
                                set_chat_body.set(String::new());
                                load_chat();
                            });
                        }>"Send"</button>
                    </div>
                </section>
            </Show>

            // ----- Timesheets -----
            <Show when=move || tab.get() == "timesheets" fallback=|| ()>
                <section class="card">
                    <h2>"Timesheets"</h2>
                    <p class="note">"Alabama child labor law: a 16-year-old enrolled in school may not work between 10:00 p.m. and 5:00 a.m. on a night preceding a school day. Shifts outside that window are flagged for supervisor review."</p>
                    <label>"Worker name"</label>
                    <input type="text" prop:value=move || worker_name.get() on:input=move |ev| set_worker_name.set(event_target_value(&ev)) />
                    <div class="row">
                        <button class="btn" type="button" on:click=move |_| {
                            let body = serde_json::json!({"worker_name": worker_name.get(), "worker_age": 16, "school_in_session": true});
                            spawn_local(async move {
                                match api_post("/api/portal/timesheets/clock-in", &body, true).await {
                                    Ok(_) => set_timesheets_msg.set("Clocked in.".into()),
                                    Err(e) => set_timesheets_msg.set(friendly_error(&e)),
                                }
                                load_timesheets();
                            });
                        }>"Clock in"</button>
                        <button class="btn" type="button" on:click=move |_| {
                            spawn_local(async move {
                                match api_post("/api/portal/timesheets/clock-out", &serde_json::json!({}), true).await {
                                    Ok(_) => set_timesheets_msg.set("Clocked out.".into()),
                                    Err(e) => set_timesheets_msg.set(friendly_error(&e)),
                                }
                                load_timesheets();
                            });
                        }>"Clock out"</button>
                        <button class="btn-sm" type="button" on:click=move |_| load_timesheets()>"Refresh"</button>
                    </div>
                    <p class="toast">{move || timesheets_msg.get()}</p>
                    <div class="table-wrap">
                        {move || {
                            let list = timesheets.get();
                            if list.is_empty() {
                                return view! { <p class="empty">"No timesheet entries yet."</p> }.into_any();
                            }
                            view! {
                                <table class="gui">
                                    <thead><tr><th>"Worker"</th><th>"Clock in"</th><th>"Clock out"</th><th>"Duration"</th><th>"Compliance"</th></tr></thead>
                                    <tbody>
                                        {list.into_iter().map(|t| {
                                            let status = jstr(&t, "compliance_status");
                                            let out = jstr(&t, "logout_at");
                                            view! {
                                                <tr>
                                                    <td>{jstr(&t, "worker_name")}</td>
                                                    <td>{fmt_datetime_ct(&jstr(&t, "login_at"))}</td>
                                                    <td>{if out.is_empty() { "Still clocked in".to_string() } else { fmt_datetime_ct(&out) }}</td>
                                                    <td>{fmt_minutes(&t)}</td>
                                                    <td><span class=pill_class(&status)>{if status == "ok" { "OK".to_string() } else { pretty_status(&status) }}</span></td>
                                                </tr>
                                            }
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            }.into_any()
                        }}
                    </div>
                </section>
            </Show>

            // ----- Finances -----
            <Show when=move || tab.get() == "finances" fallback=|| ()>
                <Show when=finance_role fallback=|| view! {
                    <section class="card"><h2>"Finances"</h2><p class="note">"Mercury balances and payment lookup are limited to the owner and CFO."</p></section>
                }>
                    <section class="card">
                        <div class="row" style="justify-content:space-between;">
                            <h2 style="margin:0;">"Mercury accounts"</h2>
                            <div class="row">
                                <button class="btn-sm" type="button" on:click=move |_| load_accounts()>"Load balances"</button>
                                <button class="btn-sm" type="button" on:click=move |_| load_transactions()>"Load transactions"</button>
                            </div>
                        </div>
                        <p class="toast">{move || mercury_msg.get()}</p>
                        {move || {
                            let list = accounts.get();
                            if list.is_empty() {
                                return view! { <p class="empty">"No account balances loaded."</p> }.into_any();
                            }
                            view! {
                                <div class="kpi-grid">
                                    {list.into_iter().map(|a| {
                                        let status = jstr(&a, "status");
                                        view! {
                                            <div class="kpi">
                                                <div class="kpi-label">{jstr(&a, "name")}</div>
                                                <div class="kpi-value">{fmt_usd(&a, "availableBalance")}</div>
                                                <div class="kpi-sub">"Available · current "{fmt_usd(&a, "currentBalance")}</div>
                                                <div class="kpi-sub"><span class=pill_class(&status)>{pretty_status(&status)}</span></div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }}
                        <h3 style="margin-top:16px;">"Recent transactions"</h3>
                        <div class="table-wrap">
                            {move || {
                                let list = transactions.get();
                                if list.is_empty() {
                                    return view! { <p class="empty">"No transactions loaded."</p> }.into_any();
                                }
                                view! {
                                    <table class="gui">
                                        <thead><tr><th>"Date"</th><th>"Counterparty"</th><th>"Description"</th><th>"Amount"</th><th>"Status"</th></tr></thead>
                                        <tbody>
                                            {list.into_iter().map(|t| {
                                                let status = jstr(&t, "status");
                                                let date = { let p = jstr(&t, "postedAt"); if p.is_empty() { jstr(&t, "createdAt") } else { p } };
                                                view! {
                                                    <tr>
                                                        <td>{fmt_date(&date)}</td>
                                                        <td>{jstr(&t, "counterpartyName")}</td>
                                                        <td>{jstr(&t, "bankDescription")}</td>
                                                        <td>{fmt_usd(&t, "amount")}</td>
                                                        <td><span class=pill_class(&status)>{pretty_status(&status)}</span></td>
                                                    </tr>
                                                }
                                            }).collect_view()}
                                        </tbody>
                                    </table>
                                }.into_any()
                            }}
                        </div>
                    </section>

                    <section class="card">
                        <h2>"Payment lookup by payer name"</h2>
                        <div class="row">
                            <input type="text" placeholder="Payer name" prop:value=move || payer.get() on:input=move |ev| set_payer.set(event_target_value(&ev)) />
                            <button class="btn" type="button" on:click=move |_| {
                                let body = serde_json::json!({"payer_name": payer.get()});
                                spawn_local(async move {
                                    match api_post("/api/portal/payments/lookup", &body, true).await {
                                        Ok(v) => { set_lookup.set(v); set_lookup_msg.set(String::new()); }
                                        Err(e) => { set_lookup.set(serde_json::Value::Null); set_lookup_msg.set(friendly_error(&e)); }
                                    }
                                });
                            }>"Search"</button>
                        </div>
                        <p class="toast">{move || lookup_msg.get()}</p>
                        {move || {
                            let v = lookup.get();
                            if v.is_null() { return ().into_any(); }
                            let inv = jlist(&v, "investors");
                            let tx = v.get("mercury").map(|m| jlist(m, "transactions")).unwrap_or_default();
                            view! {
                                <h3>"Matching investors"</h3>
                                {if inv.is_empty() { view! { <p class="empty">"No matching investors."</p> }.into_any() } else {
                                    view! {
                                        <table class="gui">
                                            <thead><tr><th>"Investor"</th><th>"Email"</th><th>"SST amount"</th><th>"Status"</th></tr></thead>
                                            <tbody>{inv.into_iter().map(|r| { let s = jstr(&r, "status"); view! { <tr><td>{jstr(&r, "full_name")}</td><td>{jstr(&r, "email")}</td><td>{fmt_sst(&jstr(&r, "sst_amount"))}</td><td><span class=pill_class(&s)>{pretty_status(&s)}</span></td></tr> } }).collect_view()}</tbody>
                                        </table>
                                    }.into_any()
                                }}
                                <h3 style="margin-top:12px;">"Matching Mercury payments"</h3>
                                {if tx.is_empty() { view! { <p class="empty">"No matching Mercury payments."</p> }.into_any() } else {
                                    view! {
                                        <table class="gui">
                                            <thead><tr><th>"Date"</th><th>"Counterparty"</th><th>"Amount"</th><th>"Status"</th></tr></thead>
                                            <tbody>{tx.into_iter().map(|t| { let s = jstr(&t, "status"); let d = jstr(&t, "postedAt"); view! { <tr><td>{fmt_date(&d)}</td><td>{jstr(&t, "counterpartyName")}</td><td>{fmt_usd(&t, "amount")}</td><td><span class=pill_class(&s)>{pretty_status(&s)}</span></td></tr> } }).collect_view()}</tbody>
                                        </table>
                                    }.into_any()
                                }}
                            }.into_any()
                        }}
                    </section>
                </Show>

                <section class="card">
                    <h2>"Google Sheets"</h2>
                    {move || {
                        let url = settings.get().get("sheets_embed_url").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        if url.is_empty() {
                            view! { <p class="empty">"No Google Sheet is linked yet."</p> }.into_any()
                        } else {
                            view! { <iframe class="sheet" src=url></iframe> }.into_any()
                        }
                    }}
                </section>
            </Show>

            // ----- Assistant -----
            <Show when=move || tab.get() == "assistant" fallback=|| ()>
                <section class="card">
                    <h2>"Grok assistant"</h2>
                    <div class="row">
                        <input type="text" placeholder="Ask a question" prop:value=move || prompt.get() on:input=move |ev| set_prompt.set(event_target_value(&ev)) />
                        <button class="btn" type="button" on:click=move |_| {
                            let body = serde_json::json!({"prompt": prompt.get()});
                            set_assistant.set("Thinking…".into());
                            spawn_local(async move {
                                match api_post("/api/portal/assistant", &body, true).await {
                                    Ok(v) => set_assistant.set(assistant_reply_text(&v)),
                                    Err(e) => set_assistant.set(friendly_error(&e)),
                                }
                            });
                        }>"Ask"</button>
                    </div>
                    <Show when=move || !assistant.get().is_empty() fallback=|| ()>
                        <div class="assistant-reply">{move || assistant.get()}</div>
                    </Show>
                </section>
            </Show>
        </Show>

        // ---------- Optional power-user terminal ----------
        <Show when=move || terminal_open.get() && signed_in() && can_terminal.get() fallback=|| ()>
            <div class="term-drawer" role="dialog" aria-label="Portal terminal">
                <div class="term-bar">
                    <span>">_ Portal Terminal · raw API responses and commands"</span>
                    <button class="term-close" type="button" on:click=move |_| set_terminal_open.set(false)>"Close ✕"</button>
                </div>
                <div class="term-out">
                    {move || term_lines.get().into_iter().map(|l| view! { <div class=l.kind>{l.text}</div> }).collect_view()}
                </div>
                <div class="term-in">
                    <span>"sst-portal>"</span>
                    <input
                        type="text"
                        autocomplete="off"
                        spellcheck="false"
                        placeholder="help"
                        prop:value=move || term_input.get()
                        on:input=move |ev| set_term_input.set(event_target_value(&ev))
                        on:keydown=move |ev: web_sys::KeyboardEvent| { if ev.key() == "Enter" { run_terminal(); } }
                    />
                </div>
            </div>
        </Show>
    }
}
