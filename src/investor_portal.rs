//! Private investor portal and admin command center.
//! Compiled only with `--features private-portal`. Default production builds omit this module.

use gloo_net::http::Request;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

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

fn session_token() -> String {
    web_sys::window()
        .and_then(|w| w.session_storage().ok().flatten())
        .and_then(|s| s.get_item("sst_portal_role_token").ok().flatten())
        .unwrap_or_default()
}

fn save_session_token(value: &str) {
    if let Some(store) = web_sys::window().and_then(|w| w.session_storage().ok().flatten()) {
        let _ = store.set_item("sst_portal_role_token", value);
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
    let token = investor_token();
    view! {
        <style>{PORTAL_CSS}</style>
        <div class="portal-shell">
            <header class="site">
                <img class="logo" src="/sts-logo.png" width="150" height="150" alt="Supply Shock Treasury crest" />
                <div class="brand">
                    <h1>"SUPPLY SHOCK TREASURY, INC."</h1>
                    <p class="sub">"Private portal"</p>
                </div>
            </header>
            {if token.is_some() {
                view! { <InvestorCountdownView token=token.unwrap_or_default() /> }.into_any()
            } else {
                view! { <AdminCommandCenter /> }.into_any()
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
    let (remain, set_remain) = signal((0i64, 0i64, 0i64, 0i64));
    let (xrpl, set_xrpl) = signal(String::new());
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
                    set_unlock_at.set(v.get("unlock_at").and_then(|x| x.as_str()).unwrap_or("").to_string());
                    set_wallet.set(v.get("wallet_address").and_then(|x| x.as_str()).unwrap_or("").to_string());
                    set_status.set(String::new());
                    let target = v.get("unlock_at").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    tick_countdown(target, set_remain);
                    let wallet = v.get("wallet_address").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    fetch_xrpscan(wallet, set_xrpl).await;
                }
                Err(_) => set_status.set("This private link is not available.".to_string()),
            }
        });
    });

    view! {
        <section class="card">
            <h2>"Investor holdings"</h2>
            <p class="note">{move || status.get()}</p>
            <p>"Welcome, "{move || name.get()}</p>
            <div class="portal-grid">
                <article class="card tile"><h3>"SST holdings"</h3><div class="pct">{move || amount.get()}</div></article>
                <article class="card tile"><h3>"Full payment date"</h3><div class="pct">{move || closing.get()}</div><p>"PPM §3.3: twelve months from full payment."</p></article>
                <article class="card tile"><h3>"Rule 144 date"</h3><div class="pct">{move || unlock.get()}</div><p>{move || unlock_at.get()}</p></article>
                <article class="card tile">
                    <h3>"Countdown"</h3>
                    <div class="countdown">
                        <div><b>{move || remain.get().0}</b>"days"</div>
                        <div><b>{move || remain.get().1}</b>"hours"</div>
                        <div><b>{move || remain.get().2}</b>"minutes"</div>
                        <div><b>{move || remain.get().3}</b>"seconds"</div>
                    </div>
                </article>
            </div>
            <h3>"XRPSCAN snapshot"</h3>
            <p class="mono">{move || format!("Issuer {ISSUER}")}</p>
            <p class="note">{move || if wallet.get().is_empty() { "No investor wallet is recorded on this subscription.".to_string() } else { format!("Investor wallet {}", wallet.get()) }}</p>
            <pre class="mono">{move || xrpl.get()}</pre>
            <p class="disclaimer">{DISCLAIMER}</p>
            <p><a href="mailto:cfo@supplyshocktreasury.com" rel="noreferrer">"cfo@supplyshocktreasury.com"</a></p>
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

async fn fetch_xrpscan(wallet: String, set_xrpl: WriteSignal<String>) {
    let issuer_url = format!("https://api.xrpscan.com/api/v1/account/{ISSUER}");
    let mut text = fetch_text(&issuer_url).await.unwrap_or_else(|e| e);
    if !wallet.is_empty() {
        let wurl = format!("https://api.xrpscan.com/api/v1/account/{wallet}");
        text.push_str("\n\n");
        text.push_str(&fetch_text(&wurl).await.unwrap_or_else(|e| e));
    }
    set_xrpl.set(text);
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

#[component]
fn AdminCommandCenter() -> impl IntoView {
    let (secret, set_secret) = signal(session_token());
    let (notice, set_notice) = signal(String::new());
    let (investors, set_investors) = signal(String::new());
    let (link, set_link) = signal(String::new());
    let (docs, set_docs) = signal(String::new());
    let (chat, set_chat) = signal(Vec::<serde_json::Value>::new());
    let (timesheets, set_timesheets) = signal(String::new());
    let (mercury, set_mercury) = signal(String::new());
    let (lookup, set_lookup) = signal(String::new());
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

    let refresh = move || {
        spawn_local(async move {
            if let Ok(v) = api_get("/api/portal/investors").await {
                set_investors.set(serde_json::to_string_pretty(&v).unwrap_or_default());
            }
            if let Ok(v) = api_get("/api/portal/documents").await {
                set_docs.set(serde_json::to_string_pretty(&v).unwrap_or_default());
            }
            if let Ok(v) = api_get("/api/portal/chat").await {
                if let Some(arr) = v.get("messages").and_then(|m| m.as_array()) {
                    set_chat.set(arr.clone());
                }
            }
            if let Ok(v) = api_get("/api/portal/timesheets").await {
                set_timesheets.set(serde_json::to_string_pretty(&v).unwrap_or_default());
            }
            if let Ok(v) = api_get("/api/portal/settings").await {
                set_settings.set(v);
            }
        });
    };

    view! {
        <section class="card">
            <h2>"Command Center"</h2>
            <p class="note">"Role secret stays in this tab only. Owner, CFO, and staff tokens are Worker secrets, never compiled into this page."</p>
            <label>"Role bearer secret"</label>
            <input type="password" prop:value=move || secret.get() on:input=move |ev| set_secret.set(event_target_value(&ev)) />
            <div class="row">
                <button class="btn" type="button" on:click=move |_| { save_session_token(&secret.get()); set_notice.set("Secret saved for this tab.".into()); refresh(); }>"Unlock"</button>
                <a class="btn" href=move || settings.get().get("zoom_url").and_then(|v| v.as_str()).unwrap_or("#").to_string() target="_blank" rel="noreferrer">"Launch Zoom"</a>
            </div>
            <p class="toast">{move || notice.get()}</p>
        </section>

        <section class="card">
            <h2>"Enter investor"</h2>
            <label>"Full name"</label>
            <input type="text" prop:value=move || full_name.get() on:input=move |ev| set_full_name.set(event_target_value(&ev)) />
            <label>"Email"</label>
            <input type="email" prop:value=move || email.get() on:input=move |ev| set_email.set(event_target_value(&ev)) />
            <label>"Full payment date (YYYY-MM-DD)"</label>
            <input type="text" prop:value=move || closing.get() on:input=move |ev| set_closing.set(event_target_value(&ev)) />
            <label>"SST amount"</label>
            <input type="text" prop:value=move || amount.get() on:input=move |ev| set_amount.set(event_target_value(&ev)) />
            <label>"XRPL wallet (optional)"</label>
            <input type="text" prop:value=move || wallet.get() on:input=move |ev| set_wallet.set(event_target_value(&ev)) />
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
                        }
                        Err(e) => set_notice.set(e),
                    }
                });
            }>"Create investor and mint link"</button>
            <p class="mono">{move || link.get()}</p>
            <pre class="mono">{move || investors.get()}</pre>
        </section>

        <section class="card">
            <h2>"Documents"</h2>
            <input type="file" on:change=move |ev| {
                let input: web_sys::HtmlInputElement = ev.target().unwrap().unchecked_into();
                if let Some(files) = input.files() {
                    if let Some(file) = files.get(0) {
                        spawn_local(async move {
                            let form = web_sys::FormData::new().unwrap();
                            let _ = form.append_with_blob("file", &file);
                            let url = format!("{}/api/portal/documents", api_base());
                            let _ = Request::post(&url)
                                .header("Authorization", &format!("Bearer {}", session_token()))
                                .body(form)
                                .unwrap()
                                .send()
                                .await;
                        });
                    }
                }
            } />
            <pre class="mono">{move || docs.get()}</pre>
        </section>

        <section class="card">
            <h2>"Internal chat"</h2>
            {move || chat.get().into_iter().map(|msg| {
                let name = msg.get("sender_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let title = msg.get("sender_title").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let photo = msg.get("sender_photo").and_then(|v| v.as_str()).unwrap_or("/sts-logo.png").to_string();
                let body = msg.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();
                view! {
                    <div class="chat-row">
                        <img class="avatar" src=photo alt="" />
                        <div>
                            <b>{name}</b>
                            <span class="note">" · "{title}</span>
                            <p>{body}</p>
                        </div>
                    </div>
                }
            }).collect_view()}
            <input type="text" prop:value=move || chat_body.get() on:input=move |ev| set_chat_body.set(event_target_value(&ev)) />
            <button class="btn" type="button" on:click=move |_| {
                let body = serde_json::json!({"body": chat_body.get()});
                spawn_local(async move {
                    let _ = api_post("/api/portal/chat", &body, true).await;
                    set_chat_body.set(String::new());
                });
            }>"Send"</button>
        </section>

        <section class="card">
            <h2>"Timesheets"</h2>
            <p class="note">"Alabama child labor law: a 16-year-old enrolled in school may not work between 10:00 p.m. and 5:00 a.m. on a night preceding a school day. Shifts outside that window are flagged for supervisor review."</p>
            <label>"Worker name"</label>
            <input type="text" prop:value=move || worker_name.get() on:input=move |ev| set_worker_name.set(event_target_value(&ev)) />
            <div class="row">
                <button class="btn" type="button" on:click=move |_| {
                    let body = serde_json::json!({"worker_name": worker_name.get(), "worker_age": 16, "school_in_session": true});
                    spawn_local(async move { let _ = api_post("/api/portal/timesheets/clock-in", &body, true).await; });
                }>"Clock in"</button>
                <button class="btn" type="button" on:click=move |_| {
                    spawn_local(async move { let _ = api_post("/api/portal/timesheets/clock-out", &serde_json::json!({}), true).await; });
                }>"Clock out"</button>
            </div>
            <pre class="mono">{move || timesheets.get()}</pre>
        </section>

        <section class="card">
            <h2>"Google Sheets"</h2>
            <iframe class="sheet" src=move || settings.get().get("sheets_embed_url").and_then(|v| v.as_str()).unwrap_or("about:blank").to_string()></iframe>
        </section>

        <section class="card">
            <h2>"Mercury (owner and CFO)"</h2>
            <button class="btn" type="button" on:click=move |_| {
                spawn_local(async move {
                    match api_get("/api/portal/mercury/accounts").await {
                        Ok(v) => set_mercury.set(serde_json::to_string_pretty(&v).unwrap_or_default()),
                        Err(e) => set_mercury.set(e),
                    }
                });
            }>"Load balances"</button>
            <button class="btn" type="button" on:click=move |_| {
                spawn_local(async move {
                    match api_get("/api/portal/mercury/transactions").await {
                        Ok(v) => set_mercury.set(serde_json::to_string_pretty(&v).unwrap_or_default()),
                        Err(e) => set_mercury.set(e),
                    }
                });
            }>"Load transactions"</button>
            <pre class="mono">{move || mercury.get()}</pre>
            <label>"Payment lookup by payer name"</label>
            <input type="text" prop:value=move || payer.get() on:input=move |ev| set_payer.set(event_target_value(&ev)) />
            <button class="btn" type="button" on:click=move |_| {
                let body = serde_json::json!({"payer_name": payer.get()});
                spawn_local(async move {
                    match api_post("/api/portal/payments/lookup", &body, true).await {
                        Ok(v) => set_lookup.set(serde_json::to_string_pretty(&v).unwrap_or_default()),
                        Err(e) => set_lookup.set(e),
                    }
                });
            }>"Search"</button>
            <pre class="mono">{move || lookup.get()}</pre>
        </section>

        <section class="card">
            <h2>"Grok assistant"</h2>
            <input type="text" prop:value=move || prompt.get() on:input=move |ev| set_prompt.set(event_target_value(&ev)) />
            <button class="btn" type="button" on:click=move |_| {
                let body = serde_json::json!({"prompt": prompt.get()});
                spawn_local(async move {
                    match api_post("/api/portal/assistant", &body, true).await {
                        Ok(v) => set_assistant.set(serde_json::to_string_pretty(&v).unwrap_or_default()),
                        Err(e) => set_assistant.set(e),
                    }
                });
            }>"Ask"</button>
            <pre class="mono">{move || assistant.get()}</pre>
        </section>
    }
}
