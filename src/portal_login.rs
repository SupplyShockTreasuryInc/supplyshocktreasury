use super::*;
use leptos::prelude::*;
// Portal sign-in (username + password, first-time password setup, passkeys),
// Security panel, and owner-only Team Accounts. Included from investor_portal.rs.

#[wasm_bindgen::prelude::wasm_bindgen(inline_js = r#"
function b64u(buf) {
  const b = new Uint8Array(buf);
  let s = "";
  for (let i = 0; i < b.length; i++) s += String.fromCharCode(b[i]);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}
function b64(buf) {
  const b = new Uint8Array(buf);
  let s = "";
  for (let i = 0; i < b.length; i++) s += String.fromCharCode(b[i]);
  return btoa(s);
}
function fromB64u(s) {
  s = String(s).replace(/-/g, "+").replace(/_/g, "/");
  while (s.length % 4) s += "=";
  const bin = atob(s);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out.buffer;
}
export function sst_passkey_available() {
  return typeof window !== "undefined" && !!window.PublicKeyCredential && !!navigator.credentials;
}
export async function sst_passkey_create(optsJson) {
  const o = JSON.parse(optsJson);
  const pk = {
    challenge: fromB64u(o.challenge),
    rp: o.rp,
    user: { id: fromB64u(o.user.id), name: o.user.name, displayName: o.user.displayName },
    pubKeyCredParams: o.pubKeyCredParams,
    timeout: o.timeout || 120000,
    attestation: o.attestation || "none",
    excludeCredentials: (o.excludeCredentials || []).map(c => ({ type: "public-key", id: fromB64u(c.id) })),
    authenticatorSelection: o.authenticatorSelection || { residentKey: "preferred", userVerification: "required" },
  };
  const cred = await navigator.credentials.create({ publicKey: pk });
  const r = cred.response;
  let publicKey = null, alg = null;
  try { if (r.getPublicKey) { const k = r.getPublicKey(); if (k) publicKey = b64(k); } } catch (e) {}
  try { if (r.getPublicKeyAlgorithm) { alg = r.getPublicKeyAlgorithm(); } } catch (e) {}
  return JSON.stringify({
    credential_id: b64u(cred.rawId),
    client_data_json: b64u(r.clientDataJSON),
    attestation_object: b64u(r.attestationObject),
    public_key: publicKey,
    public_key_alg: alg,
  });
}
export async function sst_passkey_get(optsJson) {
  const o = JSON.parse(optsJson);
  const pk = {
    challenge: fromB64u(o.challenge),
    rpId: o.rpId,
    timeout: o.timeout || 120000,
    userVerification: o.userVerification || "required",
  };
  if (o.allowCredentials && o.allowCredentials.length) {
    pk.allowCredentials = o.allowCredentials.map(c => ({ type: "public-key", id: fromB64u(c.id) }));
  }
  const cred = await navigator.credentials.get({ publicKey: pk });
  const r = cred.response;
  return JSON.stringify({
    credential_id: b64u(cred.rawId),
    client_data_json: b64u(r.clientDataJSON),
    authenticator_data: b64u(r.authenticatorData),
    signature: b64u(r.signature),
  });
}
"#)]
extern "C" {
    fn sst_passkey_available() -> bool;
    #[wasm_bindgen::prelude::wasm_bindgen(catch)]
    async fn sst_passkey_create(opts: &str) -> std::result::Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue>;
    #[wasm_bindgen::prelude::wasm_bindgen(catch)]
    async fn sst_passkey_get(opts: &str) -> std::result::Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue>;
}

pub(super) async fn api_patch(path: &str, body: &serde_json::Value) -> Result<serde_json::Value, String> {
    let url = format!("{}{path}", api_base());
    let resp = Request::patch(&url)
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {}", session_token()))
        .body(body.to_string())
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::json!({}));
    if status >= 400 {
        return Err(json.get("error").and_then(|v| v.as_str()).unwrap_or("request_failed").to_string());
    }
    Ok(json)
}

pub(super) fn auth_error_text(code: &str) -> String {
    match code {
        "invalid_credentials" => "That username or password was not recognized.".into(),
        "password_mismatch" => "The two passwords do not match.".into(),
        "password_too_short" => "Please choose a password with at least 10 characters.".into(),
        "password_too_long" => "That password is too long.".into(),
        "setup_not_available" => "Password setup is not available for this account. Please sign in with your password.".into(),
        "username_taken" => "That username is already taken.".into(),
        "invalid_username" => "Usernames must be 2–40 letters, numbers, dots, dashes, or underscores.".into(),
        "rate_limited" => "Too many attempts. Please wait a minute and try again.".into(),
        "unauthorized" => "Your session ended. Please sign in again.".into(),
        "forbidden" => "Only the owner can manage team accounts.".into(),
        other => friendly_error(other),
    }
}

pub(super) fn passkey_supported() -> bool {
    sst_passkey_available()
}

/// Ask the browser to create a passkey (Face ID / Touch ID / fingerprint / device PIN).
pub(super) async fn register_passkey() -> Result<(), String> {
    let opts = api_post("/api/portal/auth/passkey/register/options", &serde_json::json!({}), true)
        .await
        .map_err(|e| auth_error_text(&e))?;
    let cred = sst_passkey_create(&opts.to_string())
        .await
        .map_err(|_| "Passkey setup was cancelled or is not available on this device.".to_string())?;
    let mut body: serde_json::Value = serde_json::from_str(&cred.as_string().unwrap_or_default()).map_err(|e| e.to_string())?;
    let label = web_sys::window()
        .and_then(|w| w.navigator().user_agent().ok())
        .map(|ua| {
            if ua.contains("iPhone") || ua.contains("iPad") { "iPhone / iPad passkey" }
            else if ua.contains("Android") { "Android passkey" }
            else if ua.contains("Mac") { "Mac passkey" }
            else if ua.contains("Windows") { "Windows Hello passkey" }
            else { "Passkey" }
        })
        .unwrap_or("Passkey");
    body["label"] = serde_json::json!(label);
    api_post("/api/portal/auth/passkey/register/verify", &body, true)
        .await
        .map_err(|e| format!("Could not save that passkey ({}).", e))?;
    Ok(())
}

/// Sign in with a passkey. Pass the typed username to narrow the choices, or empty for discoverable passkeys.
pub(super) async fn passkey_sign_in(username: &str) -> Result<serde_json::Value, String> {
    let opts = api_post("/api/portal/auth/passkey/login/options", &serde_json::json!({ "username": username }), false)
        .await
        .map_err(|e| auth_error_text(&e))?;
    let cred = sst_passkey_get(&opts.to_string())
        .await
        .map_err(|_| "Passkey sign-in was cancelled or no passkey is saved on this device.".to_string())?;
    let body: serde_json::Value = serde_json::from_str(&cred.as_string().unwrap_or_default()).map_err(|e| e.to_string())?;
    api_post("/api/portal/auth/passkey/login/verify", &body, false)
        .await
        .map_err(|_| "That passkey was not accepted. Please sign in with your username and password.".to_string())
}

pub(super) const LOGIN_CSS: &str = r#"
.login-card { max-width: 460px; margin: 10px auto 0; }
.login-card h2 { margin-bottom: 6px; }
.login-card form { display:flex; flex-direction:column; gap:6px; }
.login-card input { width:100%; box-sizing:border-box; }
/* Dark-themed fields on the Employee Login, First-Time Setup, Security, and Team Accounts forms. */
.portal-shell input[type=text], .portal-shell input[type=password], .portal-shell input[type=email] { width:100%; box-sizing:border-box; background:#08192c; color:var(--text); border:1px solid var(--line); border-radius:4px; padding:8px 10px; font-family:inherit; font-size:14px; caret-color:var(--gold); }
.portal-shell input[type=text]:focus, .portal-shell input[type=password]:focus, .portal-shell input[type=email]:focus { outline:none; border-color:var(--gold); box-shadow:0 0 0 2px rgba(197,160,89,0.18); }
.portal-shell input[readonly] { color:var(--muted); }
.portal-shell input:-webkit-autofill, .portal-shell input:-webkit-autofill:hover, .portal-shell input:-webkit-autofill:focus, .portal-shell input:-webkit-autofill:active { -webkit-box-shadow:0 0 0 1000px #08192c inset !important; box-shadow:0 0 0 1000px #08192c inset !important; -webkit-text-fill-color:var(--text) !important; caret-color:var(--gold); border:1px solid var(--line); transition:background-color 99999s ease-in-out 0s; }
.login-card .btn, .login-card .btn-passkey { width:100%; margin-top:10px; text-align:center; }
.btn-passkey { appearance:none; border:1px solid var(--gold); background:rgba(197,160,89,0.10); color:var(--gold); font-family:inherit; font-size:15px; padding:10px 14px; border-radius:6px; cursor:pointer; letter-spacing:0.03em; }
.btn-passkey:hover { background:rgba(197,160,89,0.22); }
.back-home { display:inline-block; border:1px solid var(--gold); color:var(--gold); border-radius:6px; padding:8px 14px; text-decoration:none; white-space:nowrap; }
.back-home:hover { background:rgba(197,160,89,0.15); }
.portal-head a.logo-link { display:inline-flex; }
.login-back { text-align:center; margin-top:16px; }
.setup-banner { border:1px solid var(--gold); background:rgba(197,160,89,0.10); border-radius:6px; padding:10px 12px; margin:8px 0; }
.passkey-offer { border:1px solid var(--gold); border-radius:8px; padding:12px 16px; margin:10px 0; background:rgba(197,160,89,0.08); }
.team-actions { display:flex; gap:6px; flex-wrap:wrap; }
.team-actions button { white-space:nowrap; }
.security-grid { display:grid; grid-template-columns:repeat(2, minmax(0,1fr)); gap:14px; }
@media (max-width:760px) { .security-grid { grid-template-columns:1fr; } }
"#;

#[component]
pub(super) fn BackHomeLink() -> impl IntoView {
    view! { <a class="back-home" href="/">"← Back to Home"</a> }
}

/// Username + password sign-in with first-time password setup and passkey sign-in.
#[component]
pub(super) fn SignInCard(on_signed_in: Callback<()>, notice: ReadSignal<String>, set_notice: WriteSignal<String>) -> impl IntoView {
    let (username, set_username) = signal(String::new());
    let (password, set_password) = signal(String::new());
    let (new_password, set_new_password) = signal(String::new());
    let (confirm_password, set_confirm_password) = signal(String::new());
    let (setup_mode, set_setup_mode) = signal(false);
    let (setup_name, set_setup_name) = signal(String::new());
    let (busy, set_busy) = signal(false);
    let passkeys = passkey_supported();

    // Ask the Worker whether this username still needs its first password.
    let check_setup = move |then_focus_password: bool| {
        let name = username.get_untracked().trim().to_string();
        if name.is_empty() {
            return;
        }
        spawn_local(async move {
            if let Ok(v) = api_post("/api/portal/auth/check-username", &serde_json::json!({ "username": name }), false).await {
                if v.get("status").and_then(|s| s.as_str()) == Some("needs_password") {
                    set_setup_name.set(v.get("display_name").and_then(|s| s.as_str()).unwrap_or("").to_string());
                    set_setup_mode.set(true);
                    set_notice.set(String::new());
                    return;
                }
            }
            if then_focus_password {
                if let Some(el) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("portal-password"))
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = el.focus();
                }
            }
        });
    };

    let finish_sign_in = move |v: serde_json::Value| {
        let token = v.get("token").and_then(|t| t.as_str()).unwrap_or("").to_string();
        if token.is_empty() {
            set_notice.set("Sign-in did not complete. Please try again.".into());
            return;
        }
        save_session_token(&token);
        set_password.set(String::new());
        set_new_password.set(String::new());
        set_confirm_password.set(String::new());
        on_signed_in.run(());
    };

    let submit_login = move || {
        let name = username.get_untracked().trim().to_string();
        let pass = password.get_untracked();
        if name.is_empty() {
            set_notice.set("Please enter your username.".into());
            return;
        }
        set_busy.set(true);
        spawn_local(async move {
            // Pending accounts go straight to first-time setup.
            if let Ok(v) = api_post("/api/portal/auth/check-username", &serde_json::json!({ "username": name }), false).await {
                if v.get("status").and_then(|s| s.as_str()) == Some("needs_password") {
                    set_setup_name.set(v.get("display_name").and_then(|s| s.as_str()).unwrap_or("").to_string());
                    set_setup_mode.set(true);
                    set_notice.set(String::new());
                    set_busy.set(false);
                    return;
                }
            }
            if pass.is_empty() {
                set_notice.set("Please enter your password.".into());
                set_busy.set(false);
                return;
            }
            match api_post("/api/portal/auth/login", &serde_json::json!({ "username": name, "password": pass }), false).await {
                Ok(v) => finish_sign_in(v),
                Err(e) => set_notice.set(auth_error_text(&e)),
            }
            set_busy.set(false);
        });
    };

    let submit_setup = move || {
        let name = username.get_untracked().trim().to_string();
        let p1 = new_password.get_untracked();
        let p2 = confirm_password.get_untracked();
        if p1 != p2 {
            set_notice.set("The two passwords do not match.".into());
            return;
        }
        if p1.chars().count() < 10 {
            set_notice.set("Please choose a password with at least 10 characters.".into());
            return;
        }
        set_busy.set(true);
        spawn_local(async move {
            let body = serde_json::json!({ "username": name, "password": p1, "confirm_password": p2 });
            match api_post("/api/portal/auth/setup-password", &body, false).await {
                Ok(v) => finish_sign_in(v),
                Err(e) => set_notice.set(auth_error_text(&e)),
            }
            set_busy.set(false);
        });
    };

    view! {
        <section class="card login-card" id="employee-login">
            <Show when=move || !setup_mode.get() fallback=|| ()>
                <h2>"Employee Login"</h2>
                <p class="note">"Sign in with your username and password."</p>
                <form on:submit=move |ev| { ev.prevent_default(); submit_login(); }>
                    <label for="portal-username">"Username"</label>
                    <input
                        id="portal-username"
                        type="text"
                        name="username"
                        autocomplete="username"
                        autocapitalize="none"
                        spellcheck="false"
                        prop:value=move || username.get()
                        on:input=move |ev| set_username.set(event_target_value(&ev))
                        on:blur=move |_| check_setup(false)
                    />
                    <label for="portal-password">"Password"</label>
                    <input
                        id="portal-password"
                        type="password"
                        name="password"
                        autocomplete="current-password"
                        prop:value=move || password.get()
                        on:input=move |ev| set_password.set(event_target_value(&ev))
                    />
                    <button class="btn" type="submit" disabled=move || busy.get()>"Sign In"</button>
                    <button class="btn-sm" type="button" style="margin-top:8px;" on:click=move |_| check_setup(true)>"Continue"</button>
                </form>
                {if passkeys {
                    view! {
                        <button class="btn-passkey" type="button" on:click=move |_| {
                            let name = username.get_untracked().trim().to_string();
                            set_busy.set(true);
                            spawn_local(async move {
                                match passkey_sign_in(&name).await {
                                    Ok(v) => finish_sign_in(v),
                                    Err(e) => set_notice.set(e),
                                }
                                set_busy.set(false);
                            });
                        }>"Sign in with Face ID / Passkey"</button>
                    }.into_any()
                } else {
                    ().into_any()
                }}
            </Show>

            <Show when=move || setup_mode.get() fallback=|| ()>
                <h2>"First-Time Setup — Choose Your Password"</h2>
                <div class="setup-banner">
                    {move || {
                        let n = setup_name.get();
                        if n.is_empty() { "Welcome! Choose your password to finish setting up your account.".to_string() }
                        else { format!("Welcome, {n}! Choose your password to finish setting up your account.") }
                    }}
                </div>
                <form on:submit=move |ev| { ev.prevent_default(); submit_setup(); }>
                    <label for="setup-username">"Username"</label>
                    <input
                        id="setup-username"
                        type="text"
                        name="username"
                        autocomplete="username"
                        autocapitalize="none"
                        readonly
                        prop:value=move || username.get()
                    />
                    <label for="setup-password">"New Password"</label>
                    <input
                        id="setup-password"
                        type="password"
                        name="new-password"
                        autocomplete="new-password"
                        prop:value=move || new_password.get()
                        on:input=move |ev| set_new_password.set(event_target_value(&ev))
                    />
                    <label for="setup-confirm">"Confirm Password"</label>
                    <input
                        id="setup-confirm"
                        type="password"
                        name="confirm-password"
                        autocomplete="new-password"
                        prop:value=move || confirm_password.get()
                        on:input=move |ev| set_confirm_password.set(event_target_value(&ev))
                    />
                    <p class="note">"Use at least 10 characters. Your browser or phone can save it for you."</p>
                    <button class="btn" type="submit" disabled=move || busy.get()>"Set Password & Sign In"</button>
                </form>
                <button class="btn-sm" type="button" style="margin-top:10px;" on:click=move |_| { set_setup_mode.set(false); set_notice.set(String::new()); }>"Back to Sign In"</button>
            </Show>

            <p class="toast">{move || notice.get()}</p>
            <div class="login-back"><BackHomeLink /></div>
        </section>
    }
}

/// Security panel: passkeys and password change for the signed-in account.
#[component]
pub(super) fn SecurityPanel(account: ReadSignal<bool>, passkey_count: ReadSignal<usize>, set_passkey_count: WriteSignal<usize>, notice: ReadSignal<String>, set_notice: WriteSignal<String>) -> impl IntoView {
    let (passkeys, set_passkeys) = signal(Vec::<serde_json::Value>::new());
    let (current, set_current) = signal(String::new());
    let (new_pw, set_new_pw) = signal(String::new());
    let (confirm_pw, set_confirm_pw) = signal(String::new());
    let load = move || {
        spawn_local(async move {
            if let Ok(v) = api_get("/api/portal/auth/passkeys").await {
                let list = jlist(&v, "passkeys");
                set_passkey_count.set(list.len());
                set_passkeys.set(list);
            }
        });
    };
    load();
    view! {
        <div class="security-grid">
            <section class="card">
                <h2>"Face ID / Passkeys"</h2>
                <p class="note">"Add a passkey to sign in with Face ID, Touch ID, your fingerprint, or your device PIN."</p>
                <Show when=move || account.get() fallback=|| view! { <p class="note">"Passkeys are available for username accounts."</p> }>
                    {if passkey_supported() {
                        view! {
                            <button class="btn" type="button" on:click=move |_| {
                                set_notice.set("Follow the prompt on your device…".into());
                                spawn_local(async move {
                                    match register_passkey().await {
                                        Ok(()) => { set_notice.set("Passkey saved. You can now sign in with Face ID / fingerprint.".into()); load(); }
                                        Err(e) => set_notice.set(e),
                                    }
                                });
                            }>"Add Face ID / Touch ID Passkey"</button>
                        }.into_any()
                    } else {
                        view! { <p class="note">"This browser does not support passkeys."</p> }.into_any()
                    }}
                    <div class="table-wrap">
                        {move || {
                            let list = passkeys.get();
                            if list.is_empty() {
                                return view! { <p class="empty">"No passkeys saved yet."</p> }.into_any();
                            }
                            view! {
                                <table class="gui">
                                    <thead><tr><th>"Passkey"</th><th>"Added"</th><th></th></tr></thead>
                                    <tbody>
                                        {list.into_iter().map(|k| {
                                            let id = jstr(&k, "credential_id");
                                            view! {
                                                <tr>
                                                    <td>{jstr(&k, "label")}</td>
                                                    <td>{jstr(&k, "created_at").chars().take(10).collect::<String>()}</td>
                                                    <td><button class="btn-sm" type="button" on:click=move |_| {
                                                        let id = id.clone();
                                                        spawn_local(async move {
                                                            let url = format!("{}/api/portal/auth/passkeys/{}", api_base(), id);
                                                            let _ = Request::delete(&url)
                                                                .header("Authorization", &format!("Bearer {}", session_token()))
                                                                .send().await;
                                                            set_notice.set("Passkey removed.".into());
                                                            load();
                                                        });
                                                    }>"Remove"</button></td>
                                                </tr>
                                            }
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            }.into_any()
                        }}
                    </div>
                </Show>
                <p class="note">{move || format!("Saved passkeys: {}", passkey_count.get())}</p>
            </section>
            <section class="card">
                <h2>"Change Password"</h2>
                <Show when=move || account.get() fallback=|| view! { <p class="note">"Password changes are available for username accounts."</p> }>
                    <form on:submit=move |ev| {
                        ev.prevent_default();
                        let body = serde_json::json!({
                            "current_password": current.get_untracked(),
                            "password": new_pw.get_untracked(),
                            "confirm_password": confirm_pw.get_untracked(),
                        });
                        spawn_local(async move {
                            match api_post("/api/portal/auth/change-password", &body, true).await {
                                Ok(_) => {
                                    set_notice.set("Password changed.".into());
                                    set_current.set(String::new());
                                    set_new_pw.set(String::new());
                                    set_confirm_pw.set(String::new());
                                }
                                Err(e) => set_notice.set(auth_error_text(&e)),
                            }
                        });
                    }>
                        <label>"Current password"</label>
                        <input type="password" autocomplete="current-password" prop:value=move || current.get() on:input=move |ev| set_current.set(event_target_value(&ev)) />
                        <label>"New password"</label>
                        <input type="password" autocomplete="new-password" prop:value=move || new_pw.get() on:input=move |ev| set_new_pw.set(event_target_value(&ev)) />
                        <label>"Confirm new password"</label>
                        <input type="password" autocomplete="new-password" prop:value=move || confirm_pw.get() on:input=move |ev| set_confirm_pw.set(event_target_value(&ev)) />
                        <button class="btn" type="submit" style="margin-top:10px;">"Change Password"</button>
                    </form>
                </Show>
            </section>
        </div>
        <p class="toast">{move || notice.get()}</p>
    }
}

pub(super) fn jbool(v: &serde_json::Value, key: &str) -> bool {
    match v.get(key) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        _ => false,
    }
}

/// Owner-only Team Accounts onboarding.
#[component]
pub(super) fn TeamAccountsPanel() -> impl IntoView {
    let (users, set_users) = signal(Vec::<serde_json::Value>::new());
    let (msg, set_msg) = signal(String::new());
    let (new_username, set_new_username) = signal(String::new());
    let (new_email, set_new_email) = signal(String::new());
    let (new_role, set_new_role) = signal("staff".to_string());
    let (new_customize, set_new_customize) = signal(false);
    let (new_terminal, set_new_terminal) = signal(false);

    let load = move || {
        spawn_local(async move {
            match api_get("/api/portal/users").await {
                Ok(v) => set_users.set(jlist(&v, "users")),
                Err(e) => set_msg.set(auth_error_text(&e)),
            }
        });
    };
    load();

    let patch = move |id: String, body: serde_json::Value, done: &'static str| {
        spawn_local(async move {
            match api_patch(&format!("/api/portal/users/{id}"), &body).await {
                Ok(_) => { set_msg.set(done.into()); load(); }
                Err(e) => set_msg.set(auth_error_text(&e)),
            }
        });
    };

    view! {
        <section class="card">
            <h2>"Add a team member"</h2>
            <p class="note">"Enter the username they want. The first time they sign in, they choose their own password and can turn on Face ID / fingerprint."</p>
            <form on:submit=move |ev| {
                ev.prevent_default();
                let username = new_username.get_untracked().trim().to_string();
                if username.is_empty() {
                    set_msg.set("Please enter a username.".into());
                    return;
                }
                let body = serde_json::json!({
                    "username": username,
                    "email": new_email.get_untracked().trim(),
                    "role": new_role.get_untracked(),
                    "can_customize": new_customize.get_untracked(),
                    "can_use_terminal": new_terminal.get_untracked(),
                });
                spawn_local(async move {
                    match api_post("/api/portal/users", &body, true).await {
                        Ok(_) => {
                            set_msg.set(format!("Account '{username}' created. They will choose their password the first time they sign in."));
                            set_new_username.set(String::new());
                            set_new_email.set(String::new());
                            set_new_role.set("staff".into());
                            set_new_customize.set(false);
                            set_new_terminal.set(false);
                            load();
                        }
                        Err(e) => set_msg.set(auth_error_text(&e)),
                    }
                });
            }>
                <div class="portal-grid">
                    <div><label>"Username"</label>
                    <input type="text" autocapitalize="none" autocomplete="off" prop:value=move || new_username.get() on:input=move |ev| set_new_username.set(event_target_value(&ev)) /></div>
                    <div><label>"Email (optional)"</label>
                    <input type="email" autocomplete="off" prop:value=move || new_email.get() on:input=move |ev| set_new_email.set(event_target_value(&ev)) /></div>
                    <div><label>"Role"</label>
                    <select on:change=move |ev| set_new_role.set(event_target_value(&ev))>
                        <option value="staff" selected=move || new_role.get() == "staff">"Staff"</option>
                        <option value="cfo" selected=move || new_role.get() == "cfo">"CFO"</option>
                        <option value="owner" selected=move || new_role.get() == "owner">"Owner"</option>
                    </select></div>
                </div>
                <div class="row" style="margin-top:10px; gap:18px;">
                    <label style="display:flex; gap:8px; align-items:center;"><input type="checkbox" prop:checked=move || new_customize.get() on:change=move |ev| set_new_customize.set(event_target_checked(&ev)) />"Allow Customize Layout"</label>
                    <label style="display:flex; gap:8px; align-items:center;"><input type="checkbox" prop:checked=move || new_terminal.get() on:change=move |ev| set_new_terminal.set(event_target_checked(&ev)) />"Allow Terminal Access"</label>
                </div>
                <button class="btn" type="submit" style="margin-top:10px;">"Create Account"</button>
            </form>
            <p class="toast">{move || msg.get()}</p>
        </section>

        <section class="card">
            <div class="row" style="justify-content:space-between;">
                <h2 style="margin:0;">"Team Accounts"</h2>
                <button class="btn-sm" type="button" on:click=move |_| load()>"Refresh"</button>
            </div>
            <div class="table-wrap">
                {move || {
                    let list = users.get();
                    if list.is_empty() {
                        return view! { <p class="empty">"No team accounts yet."</p> }.into_any();
                    }
                    view! {
                        <table class="gui">
                            <thead><tr>
                                <th>"Username"</th><th>"Role"</th><th>"Status"</th><th>"Passkeys"</th><th>"Terminal"</th><th>"Customize"</th><th>"Actions"</th>
                            </tr></thead>
                            <tbody>
                                {list.into_iter().map(|u| {
                                    let id = jstr(&u, "id");
                                    let active = jbool(&u, "active");
                                    let pending = !jbool(&u, "password_set");
                                    let terminal = jbool(&u, "can_use_terminal");
                                    let customize = jbool(&u, "can_customize");
                                    let status = if !active { "Disabled" } else if pending { "Pending Password Setup" } else { "Active" };
                                    let pill = if active && !pending { "pill pill-ok" } else { "pill pill-warn" };
                                    let (id1, id2, id3, id4) = (id.clone(), id.clone(), id.clone(), id.clone());
                                    view! {
                                        <tr>
                                            <td>{jstr(&u, "username")}<br/><span class="note">{jstr(&u, "email")}</span></td>
                                            <td>{role_label(&jstr(&u, "role"))}</td>
                                            <td><span class=pill>{status}</span></td>
                                            <td>{u.get("passkey_count").and_then(|v| v.as_i64()).unwrap_or(0)}</td>
                                            <td>{if terminal { "Allowed" } else { "Off" }}</td>
                                            <td>{if customize { "Allowed" } else { "Off" }}</td>
                                            <td><div class="team-actions">
                                                <button class="btn-sm" type="button" on:click=move |_| patch(id1.clone(), serde_json::json!({ "can_use_terminal": !terminal }), "Terminal access updated.")>{if terminal { "Turn Off Terminal" } else { "Allow Terminal" }}</button>
                                                <button class="btn-sm" type="button" on:click=move |_| patch(id2.clone(), serde_json::json!({ "can_customize": !customize }), "Customize Layout permission updated.")>{if customize { "Turn Off Customize" } else { "Allow Customize" }}</button>
                                                <button class="btn-sm" type="button" on:click=move |_| patch(id3.clone(), serde_json::json!({ "reset_password": true }), "Password reset. They will choose a new password the next time they sign in.")>"Reset Password"</button>
                                                <button class="btn-sm" type="button" on:click=move |_| patch(id4.clone(), serde_json::json!({ "active": !active }), if active { "Account disabled." } else { "Account enabled." })>{if active { "Disable" } else { "Enable" }}</button>
                                            </div></td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    }.into_any()
                }}
            </div>
        </section>
    }
}
