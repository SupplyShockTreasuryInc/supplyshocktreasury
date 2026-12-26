use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;

#[cfg(feature = "private-ledger")]
mod ledger;
#[cfg(feature = "private-ledger")]
mod ledger_model;
#[cfg(feature = "private-ledger")]
mod onchain_proof;
#[cfg(feature = "private-portal")]
mod investor_portal;

const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
#[cfg(not(feature = "private-ledger"))]
const HOLD_PERIOD_COPY: &str = "SST is a restricted security. It may not be sold or pledged for 12 months after full payment, under Rule 144. The year is the floor. After that, a transfer still needs the Company right of first refusal, a transfer joinder, and an authorized XRP Ledger wallet. RequireAuth is on. A random wallet cannot hold SST.";
#[cfg(feature = "private-ledger")]
const HOLD_PERIOD_COPY: &str = "SST is a restricted security. It may not be sold or pledged for 12 months after full payment, under Rule 144. The year is the floor. After that, a transfer still needs the Company right of first refusal, a transfer joinder, and an authorized XRP Ledger wallet. RequireAuth is on. A random wallet cannot hold SST.";
const RLUSD: &str = "rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj";
const ELIGIBILITY_OPEN: bool = true;
// ---------------------------------------------------------------------------
// Documents page: watermarked, view-only PDF.js viewer with a data-driven catalog.
// ---------------------------------------------------------------------------

/// Opens the Documents page and its view-only viewer. Independent of the
/// eligibility lock: Jonny asked for the watermarked PPM preview on the
/// Documents page while the Home eligibility form stays locked.
const DOCUMENTS_OPEN: bool = true;

/// PDF.js helper, served from public/ppm-viewer.js. Injected only when unlocked.
const VIEWER_HELPER_JS: &str = "/ppm-viewer.js?v=3";

const WATERMARK_TEXT: &str = "CONFIDENTIAL • NOT FOR DISTRIBUTION • SST";

/// One view-only document in the Documents catalog.
struct DocumentItem {
    /// Stable key, also used for button ids.
    id: &'static str,
    title: &'static str,
    description: &'static str,
    /// Site path of the PDF, or None while the PDF has not been added yet.
    /// Files placed in public/ are copied to the site root by the deploy
    /// workflow (cp -a public/. dist/), so public/documents/x.pdf is /documents/x.pdf.
    pdf_path: Option<&'static str>,
}

/// Documents shown on the Documents page, in display order.
///
/// To add another view-only document later, add one more DocumentItem here:
///     DocumentItem {
///         id: "subscription-agreement",
///         title: "Subscription Agreement",
///         description: "Short description.",
///         pdf_path: Some("/documents/subscription-agreement.pdf"),
///     },
/// and place the PDF at public/documents/subscription-agreement.pdf.
/// Use pdf_path: None for an entry whose PDF is not ready; it shows as "Not yet available".
const DOCUMENTS: &[DocumentItem] = &[
    DocumentItem {
        id: "ppm",
        title: "Private Placement Memorandum (PPM)",
        description: "The offering memorandum for SST. View only.",
        // Flattened, watermarked page images listed in public/documents/ppm/manifest.json.
        pdf_path: Some("/documents/ppm/manifest.json"),
    },
    DocumentItem {
        id: "officer-biography",
        title: "Officer Biography",
        description: "Signed officer biography of Jonathan B. Roberts. View only.",
        pdf_path: Some("/documents/officer-biography/manifest.json"),
    },
    DocumentItem {
        id: "opening-balance-sheet",
        title: "Opening Balance Sheet",
        description: "Placeholder. Add the PDF later.",
        // Later: public/documents/opening-balance-sheet.pdf -> Some("/documents/opening-balance-sheet.pdf")
        pdf_path: None,
    },
];

const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 3.0;
const ZOOM_STEP: f64 = 0.25;

fn js_error(value: JsValue) -> String {
    value
        .as_string()
        .or_else(|| js_sys::Error::from(value).message().as_string())
        .unwrap_or_else(|| "Unknown viewer error".to_string())
}

fn viewer_api() -> Option<JsValue> {
    let api = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("sstPpmViewer")).ok()?;
    (!api.is_undefined() && !api.is_null()).then_some(api)
}

/// Loads /ppm-viewer.js once, as a module script. Only called when unlocked.
async fn ensure_viewer_helper() -> Result<JsValue, String> {
    if let Some(api) = viewer_api() {
        return Ok(api);
    }
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("No document.")?;
    if document.get_element_by_id("sst-viewer-helper").is_none() {
        let script = document
            .create_element("script")
            .map_err(js_error)?
            .dyn_into::<web_sys::HtmlScriptElement>()
            .map_err(|_| "Could not create the viewer script.".to_string())?;
        script.set_id("sst-viewer-helper");
        script.set_type("module");
        script.set_src(VIEWER_HELPER_JS);
        document
            .body()
            .ok_or("No page body.")?
            .append_child(&script)
            .map_err(js_error)?;
    }
    // Module scripts run asynchronously; wait (up to ~15 s) for the helper to register.
    for _ in 0..300 {
        if let Some(api) = viewer_api() {
            return Ok(api);
        }
        sleep_ms(50).await;
    }
    Err("The document viewer could not be loaded.".to_string())
}

async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

async fn call_viewer(method: &str, args: &[JsValue]) -> Result<JsValue, String> {
    let api = viewer_api().ok_or("The document viewer is not loaded.")?;
    let func = js_sys::Reflect::get(&api, &JsValue::from_str(method))
        .map_err(js_error)?
        .dyn_into::<js_sys::Function>()
        .map_err(|_| format!("Viewer method {method} is missing."))?;
    let arg_array = js_sys::Array::new();
    for arg in args {
        arg_array.push(arg);
    }
    let result = func.apply(&api, &arg_array).map_err(js_error)?;
    wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&result))
        .await
        .map_err(js_error)
}

fn block_event(ev: &web_sys::Event) {
    ev.prevent_default();
}

const CONTACT_EMAIL: &str = "info@supplyshocktreasury.com";

/// Scale that fits a page of `page_width` CSS pixels into the viewer stage.
/// Never enlarges beyond 100%; shrinks on narrow (mobile) screens.
fn fit_scale_for(stage_ref: NodeRef<leptos::html::Div>, page_width: f64) -> f64 {
    let Some(stage) = stage_ref.get_untracked() else {
        return 1.0;
    };
    let stage: web_sys::HtmlElement = stage.unchecked_into();
    // .ppm-stage has 14px padding on each side plus a 1px border.
    let available = f64::from(stage.client_width()) - 30.0;
    if available <= 0.0 || page_width <= 0.0 {
        return 1.0;
    }
    (available / page_width).clamp(0.2, 1.0)
}

/// Page name for a URL hash: #documents, #contact, otherwise home.
fn page_from_hash() -> &'static str {
    let hash = web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .unwrap_or_default();
    match hash.trim_start_matches('#').to_ascii_lowercase().as_str() {
        "documents" => "documents",
        "contact" => "contact",
        _ => "home",
    }
}

/// Writes the page into the URL hash and adds a browser history entry, so
/// Refresh, Back, and Forward keep or restore the page.
fn push_page_hash(target: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let hash = match target {
        "documents" => "#documents",
        "contact" => "#contact",
        _ => "#home",
    };
    let current = window.location().hash().unwrap_or_default();
    if current == hash || (target == "home" && current.is_empty()) {
        return;
    }
    if let Ok(history) = window.history() {
        let _ = history.push_state_with_url(&JsValue::NULL, "", Some(hash));
    }
}

/// State shared by the header (Sign In / My Account / Sign Out), the sign-in panel and the intake.
#[derive(Clone, Copy)]
struct SessionUi {
    /// True while a session token is held. The intake keeps this in step with its own session.
    signed_in: RwSignal<bool>,
    /// The header sign-in panel is open.
    login_open: RwSignal<bool>,
    /// A message shown in the sign-in panel (for example after the session expired).
    login_notice: RwSignal<String>,
    /// Incremented when the header asks to sign out.
    signout_request: RwSignal<u32>,
    /// Incremented when the header asks to show the account area.
    account_request: RwSignal<u32>,
    /// Incremented by "Need an account? Start the intake".
    intake_request: RwSignal<u32>,
    /// Incremented when the header sign-in panel signed in successfully.
    login_done: RwSignal<u32>,
}

impl SessionUi {
    fn new() -> Self {
        Self {
            signed_in: RwSignal::new(!saved_token().is_empty()),
            login_open: RwSignal::new(false),
            login_notice: RwSignal::new(String::new()),
            signout_request: RwSignal::new(0),
            account_request: RwSignal::new(0),
            intake_request: RwSignal::new(0),
            login_done: RwSignal::new(0),
        }
    }
}

fn session_ui() -> SessionUi {
    use_context::<SessionUi>().expect("SessionUi context")
}

/// Scrolls to the account area when it is shown, otherwise to the intake.
fn scroll_to_account() {
    let doc = web_sys::window().and_then(|w| w.document());
    let el = doc.and_then(|d| {
        d.query_selector("section.intake .account").ok().flatten().or_else(|| d.query_selector("section.intake .finish-details").ok().flatten()).or_else(|| d.query_selector("section.intake").ok().flatten())
    });
    if let Some(el) = el {
        el.scroll_into_view();
    }
}

fn scroll_to_intake() {
    if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.query_selector("section.intake").ok().flatten()) {
        el.scroll_into_view();
    }
}

/// Header sign-in panel: email and password, plus Google/Apple when the worker has them configured.
#[component]
fn SignInPanel() -> impl IntoView {
    let ui = session_ui();
    let (email, set_email) = signal(String::new());
    let (password, set_password) = signal(String::new());
    let (email_err, set_email_err) = signal(String::new());
    let (pw_err, set_pw_err) = signal(String::new());
    let (msg, set_msg) = signal(String::new());
    let (busy, set_busy) = signal(false);
    let (providers, set_providers) = signal((false, false));
    let (provider_busy, set_provider_busy) = signal(String::new());
    let panel_ref = NodeRef::<leptos::html::Div>::new();
    let any_provider = move || { let (g, a) = providers.get(); g || a };

    // Opening: clear old entries, show any notice, load provider buttons, focus the email field.
    Effect::new(move |_| {
        let open = ui.login_open.get();
        if open {
            set_password.set(String::new());
            set_email_err.set(String::new());
            set_pw_err.set(String::new());
            set_msg.set(ui.login_notice.get_untracked());
            ui.login_notice.set(String::new());
            spawn_local(async move {
                set_providers.set(api_providers().await);
            });
            set_timeout(move || focus_id("s-email"), std::time::Duration::from_millis(30));
        }
        ()
    });

    let close = move || {
        if busy.get_untracked() || !provider_busy.get_untracked().is_empty() {
            return;
        }
        // Close after this event handler returns, so the handler is not dropped while it is still running.
        set_timeout(move || {
            ui.login_open.set(false);
            set_password.set(String::new());
        }, std::time::Duration::from_millis(0));
        // Focus goes back after the panel has been removed, so this click handler is not dropped mid-call.
        set_timeout(|| focus_id("header-signin"), std::time::Duration::from_millis(30));
    };

    let submit = move || {
        if busy.get_untracked() {
            return;
        }
        let e = email.get_untracked().trim().to_string();
        let pw = password.get_untracked();
        set_email_err.set(if e.is_empty() { "Enter your email.".into() } else if !valid_email(&e) { "Enter a valid email address.".into() } else { String::new() });
        set_pw_err.set(if pw.is_empty() { "Enter your password.".into() } else { String::new() });
        if !email_err.get_untracked().is_empty() {
            focus_id("s-email");
            return;
        }
        if !pw_err.get_untracked().is_empty() {
            focus_id("s-password");
            return;
        }
        set_busy.set(true);
        set_msg.set("Signing in...".into());
        spawn_local(async move {
            let result = api_login(&e, &pw).await;
            set_password.set(String::new());
            match result {
                Ok(session) => {
                    save_token(&session.token);
                    ui.signed_in.set(true);
                    ui.login_done.update(|n| *n += 1);
                    ui.login_open.set(false);
                    set_msg.set(String::new());
                }
                Err(err) => {
                    set_msg.set(match (err.status, err.code.as_str()) {
                        (0, "unreachable") => UNREACHABLE.to_string(),
                        (_, "bad_reply") => BAD_REPLY.to_string(),
                        (401, _) | (400, _) | (404, _) => {
                            if err.code == "provider_only" && !err.message.is_empty() { err.message.clone() } else { "The email or password is incorrect.".to_string() }
                        }
                        (429, _) => "Too many attempts. Please wait 15 minutes and try again.".to_string(),
                        _ if !err.message.is_empty() && err.status < 500 => err.message.clone(),
                        _ => "The intake service could not complete this request. Nothing was changed. Please try again later.".to_string(),
                    });
                    focus_id("s-password");
                }
            }
            set_busy.set(false);
        });
    };

    let start_provider = move |provider: &'static str| {
        if busy.get_untracked() || !provider_busy.get_untracked().is_empty() {
            return;
        }
        set_provider_busy.set(provider.to_string());
        set_msg.set(if provider == "google" { "Opening Google...".into() } else { "Opening Apple...".into() });
        spawn_local(async move {
            let bind = random_hex();
            let Some(bind_hash) = sha256_hex(&bind).await else {
                set_msg.set("This browser cannot start that sign-in. Please use an email and password.".into());
                set_provider_busy.set(String::new());
                return;
            };
            if let Some(st) = session_store() {
                let _ = st.set_item(BIND_KEY, &bind);
            }
            match api_auth_start(provider, &bind_hash, serde_json::json!({})).await {
                Ok(url) => {
                    if let Some(w) = web_sys::window() {
                        let _ = w.location().set_href(&url);
                    }
                }
                Err(e) => {
                    set_msg.set(match (e.status, e.code.as_str()) {
                        (0, "unreachable") => UNREACHABLE.to_string(),
                        _ if !e.message.is_empty() && e.status < 500 => e.message,
                        _ => "That sign-in option is not available right now. Please use an email and password.".to_string(),
                    });
                    set_provider_busy.set(String::new());
                }
            }
        });
    };

    let start_intake = move |_| {
        // Close after this click handler returns, so it is not dropped while still running.
        set_timeout(move || {
            ui.login_open.set(false);
            ui.intake_request.update(|n| *n += 1);
        }, std::time::Duration::from_millis(0));
    };

    // Escape closes; Tab stays inside the panel.
    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "Escape" {
            ev.prevent_default();
            close();
            return;
        }
        if ev.key() != "Tab" {
            return;
        }
        let Some(panel) = panel_ref.get_untracked() else { return };
        let Ok(list) = panel.get_elements_by_tag_name("*").dyn_into::<web_sys::HtmlCollection>() else { return };
        let mut items: Vec<web_sys::HtmlElement> = Vec::new();
        for i in 0..list.length() {
            if let Some(el) = list.item(i).and_then(|n| n.dyn_into::<web_sys::HtmlElement>().ok()) {
                let tag = el.tag_name();
                let focusable = tag == "INPUT" || tag == "BUTTON" || (tag == "A" && el.has_attribute("href"));
                let disabled = el.has_attribute("disabled");
                if focusable && !disabled {
                    items.push(el);
                }
            }
        }
        let active = web_sys::window().and_then(|w| w.document()).and_then(|d| d.active_element());
        let idx = active.and_then(|a| items.iter().position(|el| { let n: &web_sys::Node = el.unchecked_ref(); n.is_same_node(Some(a.unchecked_ref::<web_sys::Node>())) }));
        let last = items.len() - 1;
        let target = if ev.shift_key() {
            if idx.is_none() || idx == Some(0) { Some(last) } else { None }
        } else if idx == Some(last) || idx.is_none() {
            Some(0)
        } else {
            None
        };
        if let Some(t) = target {
            ev.prevent_default();
            let _ = items[t].focus();
        }
    };

    view! {
        <Show when=move || ui.login_open.get()>
            <div class="signin-backdrop" on:click=move |_| close()>
                <div class="signin-panel intake" role="dialog" aria-modal="true" aria-labelledby="signin-title" node_ref=panel_ref on:keydown=on_keydown on:click=move |ev| ev.stop_propagation()>
                    <div class="signin-head">
                        <h2 id="signin-title">"Sign In"</h2>
                        <button class="btn signin-close" type="button" aria-label="Close sign in" on:click=move |_| close()>"Close"</button>
                    </div>
                    <p>"Sign in with your email and password to see your account and uploaded documents."</p>
                    <form class="auth-form" novalidate on:submit=move |ev| { ev.prevent_default(); submit(); }>
                        <div class="field">
                            <label for="s-email">"Email"</label>
                            <input id="s-email" type="email" autocomplete="username" prop:value=move || email.get() on:input=move |ev| { set_email.set(event_target_value(&ev)); set_email_err.set(String::new()); } aria-invalid=move || (!email_err.get().is_empty()).to_string() aria-describedby="s-email-err" />
                            <p class="field-error" id="s-email-err">{move || email_err.get()}</p>
                        </div>
                        <div class="field">
                            <label for="s-password">"Password"</label>
                            <input id="s-password" type="password" autocomplete="current-password" prop:value=move || password.get() on:input=move |ev| { set_password.set(event_target_value(&ev)); set_pw_err.set(String::new()); } aria-invalid=move || (!pw_err.get().is_empty()).to_string() aria-describedby="s-password-err" />
                            <p class="field-error" id="s-password-err">{move || pw_err.get()}</p>
                        </div>
                        <div class="row" style="margin-top:8px;">
                            <button class="btn" type="submit" disabled=move || busy.get() || !provider_busy.get().is_empty()>{move || if busy.get() { "Please wait..." } else { "Sign in" }}</button>
                        </div>
                    </form>
                    <Show when=any_provider>
                        <div class="provider-block">
                            <div class="or-divider" role="separator"><span>"or"</span></div>
                            <div class="provider-buttons">
                                <Show when=move || providers.get().0>
                                    <button class="provider-btn google-btn" type="button" disabled=move || busy.get() || !provider_busy.get().is_empty() on:click=move |_| start_provider("google")>
                                        <span class="g-logo" aria-hidden="true">
                                            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" width="20" height="20">
                                                <path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z"/>
                                                <path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z"/>
                                                <path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z"/>
                                                <path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z"/>
                                            </svg>
                                        </span>
                                        <span>{move || if provider_busy.get() == "google" { "Opening Google..." } else { "Continue with Google" }}</span>
                                    </button>
                                </Show>
                                <Show when=move || providers.get().1>
                                    <button class="provider-btn apple-btn" type="button" disabled=move || busy.get() || !provider_busy.get().is_empty() on:click=move |_| start_provider("apple")>
                                        <span class="apple-logo" aria-hidden="true">
                                            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="20" height="20" fill="currentColor">
                                                <path d="M16.37 12.63c-.03-2.6 2.12-3.85 2.22-3.91-1.21-1.77-3.09-2.01-3.76-2.04-1.6-.16-3.12.94-3.93.94-.81 0-2.06-.92-3.39-.89-1.74.03-3.35 1.01-4.25 2.57-1.81 3.14-.46 7.79 1.3 10.34.86 1.25 1.89 2.65 3.24 2.6 1.3-.05 1.79-.84 3.36-.84 1.57 0 2.01.84 3.39.81 1.4-.02 2.29-1.27 3.14-2.53.99-1.45 1.4-2.85 1.42-2.92-.03-.01-2.72-1.04-2.74-4.13zM13.8 5.03c.72-.87 1.2-2.08 1.07-3.28-1.03.04-2.28.69-3.02 1.55-.66.77-1.24 2-1.09 3.18 1.15.09 2.32-.58 3.04-1.45z"/>
                                            </svg>
                                        </span>
                                        <span>{move || if provider_busy.get() == "apple" { "Opening Apple..." } else { "Continue with Apple" }}</span>
                                    </button>
                                </Show>
                            </div>
                        </div>
                    </Show>
                    <p class="toast" role="status" aria-live="polite">{move || msg.get()}</p>
                    <p class="note signin-link">"Need an account? " <button class="linkbtn" type="button" on:click=start_intake>"Start the intake"</button></p>
                </div>
            </div>
        </Show>
    }
}

/// Top navigation bar with a hamburger (burger) menu: Home, Documents, Contact.
/// The menu toggles open and closed, and closes when a link is clicked.
#[component]
fn SiteNav(page: ReadSignal<&'static str>, set_page: WriteSignal<&'static str>) -> impl IntoView {
    let (menu_open, set_menu_open) = signal(false);
    let ui = session_ui();
    let (signing_out, set_signing_out) = signal(false);
    let open_sign_in = move |_| {
        set_menu_open.set(false);
        ui.login_notice.set(String::new());
        ui.login_open.set(true);
    };
    let my_account = move |_| {
        set_menu_open.set(false);
        // The intake is on Home only, so go there first.
        set_page.set("home");
        push_page_hash("home");
        ui.account_request.update(|n| *n += 1);
        set_timeout(scroll_to_account, std::time::Duration::from_millis(120));
    };
    let sign_out = move |_| {
        if signing_out.get_untracked() {
            return;
        }
        set_menu_open.set(false);
        set_signing_out.set(true);
        let t = saved_token();
        spawn_local(async move {
            if !t.is_empty() {
                let _ = api_logout(&t).await;
            }
            forget_token();
            ui.signed_in.set(false);
            ui.signout_request.update(|n| *n += 1);
            set_signing_out.set(false);
        });
    };
    // Opens the public Treasury Balances page at /#treasury (/#ledger stays an alias).
    let go_ledger = move |_| {
        set_menu_open.set(false);
        if let Some(window) = web_sys::window() {
            let _ = window.location().set_hash("treasury");
            window.scroll_to_with_x_and_y(0.0, 0.0);
        }
    };
    let go = move |target: &'static str| {
        set_page.set(target);
        push_page_hash(target);
        set_menu_open.set(false);
        if let Some(window) = web_sys::window() {
            window.scroll_to_with_x_and_y(0.0, 0.0);
        }
    };
    let label = move || match page.get() {
        "documents" => "Documents",
        "contact" => "Contact",
        _ => "Home",
    };

    view! {
        <nav class="topbar" aria-label="Site sections">
            <span class="topbar-brand">"SUPPLY SHOCK TREASURY"</span>
            <span class="topbar-current">{label}</span>
            <div class="topbar-account">
                <Show
                    when=move || ui.signed_in.get()
                    fallback=move || view! { <button id="header-signin" class="btn topbar-btn" type="button" on:click=open_sign_in>"Sign In"</button> }
                >
                    <button id="header-account" class="btn topbar-btn topbar-myaccount" type="button" on:click=my_account>"My Account"</button>
                    <button id="header-signout" class="btn topbar-btn" type="button" disabled=move || signing_out.get() on:click=sign_out>{move || if signing_out.get() { "Signing out..." } else { "Sign Out" }}</button>
                </Show>
            </div>
            <button
                class="burger"
                class:open=move || menu_open.get()
                aria-label="Menu"
                aria-controls="site-menu"
                aria-expanded=move || menu_open.get().to_string()
                on:click=move |_| set_menu_open.update(|open| *open = !*open)
            >
                <span class="burger-line"></span>
                <span class="burger-line"></span>
                <span class="burger-line"></span>
            </button>
            <div id="site-menu" class="menu" class:open=move || menu_open.get() hidden=move || !menu_open.get()>
                <button class="menulink" class:on=move || page.get() == "home" aria-current=move || (page.get() == "home").then_some("page") on:click=move |_| go("home")>"Home"</button>
                <button class="menulink" class:on=move || page.get() == "documents" aria-current=move || (page.get() == "documents").then_some("page") on:click=move |_| go("documents")>"Documents"</button>
                <button class="menulink" class:on=move || page.get() == "contact" aria-current=move || (page.get() == "contact").then_some("page") on:click=move |_| go("contact")>"Contact"</button>
                <button class="menulink" type="button" on:click=go_ledger>"Treasury"</button>
                <Show when=move || ui.signed_in.get()>
                    <button class="menulink menu-myaccount" type="button" on:click=my_account>"My Account"</button>
                </Show>
            </div>
        </nav>
    }
}

const CONTACT_TOPICS: &[&str] = &[
    "Accredited Investor Inquiry",
    "General / Corporate Inquiry",
];
const CONTACT_STATES: &[&str] = &[
    "Alabama",
    "Alaska",
    "Arizona",
    "Arkansas",
    "California",
    "Colorado",
    "Connecticut",
    "Delaware",
    "Florida",
    "Georgia",
    "Hawaii",
    "Idaho",
    "Illinois",
    "Indiana",
    "Iowa",
    "Kansas",
    "Kentucky",
    "Louisiana",
    "Maine",
    "Maryland",
    "Massachusetts",
    "Michigan",
    "Minnesota",
    "Mississippi",
    "Missouri",
    "Montana",
    "Nebraska",
    "Nevada",
    "New Hampshire",
    "New Jersey",
    "New Mexico",
    "New York",
    "North Carolina",
    "North Dakota",
    "Ohio",
    "Oklahoma",
    "Oregon",
    "Pennsylvania",
    "Rhode Island",
    "South Carolina",
    "South Dakota",
    "Tennessee",
    "Texas",
    "Utah",
    "Vermont",
    "Virginia",
    "Washington",
    "West Virginia",
    "Wisconsin",
    "Wyoming",
    "District of Columbia",
    "Outside the US",
];
const CONTACT_RECEIVED: &str = "Thank you for contacting Supply Shock Treasury, Inc. Your inquiry has been received and is being reviewed in the order submitted. A member of our team will follow up with you directly.";
const CONTACT_TURNSTILE_NEEDED: &str = "Please complete the verification check, then send your message.";
const CONTACT_SEND_FAILED: &str = "The inquiry could not be sent. Please try again later.";

/// Contact page: corporate contact details plus an in-page inquiry form that
/// posts to the intake Worker. Nothing is opened in the visitor's email app.
#[component]
fn ContactPage() -> impl IntoView {
    let (name, set_name) = signal(String::new());
    let (email, set_email) = signal(String::new());
    let (topic, set_topic) = signal(CONTACT_TOPICS[0].to_string());
    let (state, set_state) = signal(String::new());
    let (message, set_message) = signal(String::new());
    let (name_err, set_name_err) = signal(String::new());
    let (email_err, set_email_err) = signal(String::new());
    let (topic_err, set_topic_err) = signal(String::new());
    let (message_err, set_message_err) = signal(String::new());
    let (ts_token, set_ts_token) = signal(String::new());
    let (ts_msg, set_ts_msg) = signal(String::new());
    let (busy, set_busy) = signal(false);
    let (error, set_error) = signal(String::new());
    let (sent, set_sent) = signal(false);
    let close_ref = NodeRef::<leptos::html::Button>::new();

    Effect::new(move |_| {
        if sent.get() {
            turnstile_remove();
            set_ts_token.set(String::new());
            set_ts_msg.set(String::new());
            set_timeout(
                move || {
                    if let Some(btn) = close_ref.get_untracked() {
                        let _ = btn.focus();
                    }
                },
                std::time::Duration::from_millis(0),
            );
        } else {
            set_ts_token.set(String::new());
            set_ts_msg.set(String::new());
            set_timeout(
                move || turnstile_start_contact(set_ts_token, set_ts_msg),
                std::time::Duration::from_millis(0),
            );
        }
    });
    on_cleanup(move || {
        turnstile_remove();
    });

    let send = move |_| {
        if busy.get_untracked() || sent.get_untracked() {
            return;
        }
        let n = name.get_untracked().trim().to_string();
        let e = email.get_untracked().trim().to_string();
        let t = topic.get_untracked().trim().to_string();
        let s = state.get_untracked();
        let m = message.get_untracked().trim().to_string();
        set_name_err.set(if n.is_empty() {
            "Enter your full name.".into()
        } else if n.chars().count() > 120 {
            "Please enter your name (up to 120 characters).".into()
        } else {
            String::new()
        });
        set_email_err.set(if e.is_empty() {
            "Enter your email address.".into()
        } else if !valid_email(&e) {
            "Enter a valid email address.".into()
        } else {
            String::new()
        });
        set_topic_err.set(if CONTACT_TOPICS.iter().any(|opt| *opt == t) {
            String::new()
        } else {
            "Select an inquiry topic.".into()
        });
        set_message_err.set(if m.is_empty() {
            "Enter a message.".into()
        } else if m.chars().count() < 5 {
            "Please enter a message between 5 and 5,000 characters.".into()
        } else if m.chars().count() > 5000 {
            "Please enter a message between 5 and 5,000 characters.".into()
        } else {
            String::new()
        });
        if !name_err.get_untracked().is_empty() {
            focus_id("c-name");
            return;
        }
        if !email_err.get_untracked().is_empty() {
            focus_id("c-email");
            return;
        }
        if !topic_err.get_untracked().is_empty() {
            focus_id("c-topic");
            return;
        }
        if !message_err.get_untracked().is_empty() {
            focus_id("c-message");
            return;
        }
        let ts = ts_token.get_untracked();
        if ts.is_empty() {
            if ts_msg.get_untracked().is_empty() {
                set_ts_msg.set(CONTACT_TURNSTILE_NEEDED.into());
            }
            return;
        }
        set_busy.set(true);
        set_error.set(String::new());
        spawn_local(async move {
            match api_contact(&n, &e, &t, &s, &m, &ts).await {
                Ok(_) => {
                    set_name.set(String::new());
                    set_email.set(String::new());
                    set_topic.set(CONTACT_TOPICS[0].to_string());
                    set_state.set(String::new());
                    set_message.set(String::new());
                    set_name_err.set(String::new());
                    set_email_err.set(String::new());
                    set_topic_err.set(String::new());
                    set_message_err.set(String::new());
                    set_error.set(String::new());
                    set_sent.set(true);
                }
                Err(err) => {
                    let msg = if err.message.trim().is_empty() {
                        CONTACT_SEND_FAILED.to_string()
                    } else {
                        err.message
                    };
                    set_error.set(msg);
                    set_ts_token.set(String::new());
                    turnstile_reset();
                }
            }
            set_busy.set(false);
        });
    };

    let close_received = move |_| {
        set_name.set(String::new());
        set_email.set(String::new());
        set_topic.set(CONTACT_TOPICS[0].to_string());
        set_state.set(String::new());
        set_message.set(String::new());
        set_name_err.set(String::new());
        set_email_err.set(String::new());
        set_topic_err.set(String::new());
        set_message_err.set(String::new());
        set_error.set(String::new());
        set_busy.set(false);
        set_sent.set(false);
    };

    let on_received_keydown = move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "Escape" {
            ev.prevent_default();
            close_received(());
        }
    };

    view! {
        <section class="card contact-page" id="contact">
            <h2>"Contact"</h2>
            <div class="contact-identity">
                <p class="contact-org">"Supply Shock Treasury, Inc."</p>
                <p>"Florida For-Profit Corporation"</p>
                <p>"DeFuniak Springs, FL"</p>
                <div class="row">
                    <a class="mono contact-email" href=format!("mailto:{CONTACT_EMAIL}")>{CONTACT_EMAIL}</a>
                    <CopyButton value=CONTACT_EMAIL.to_string() label="Copy" />
                </div>
            </div>

            <Show when=move || sent.get()>
                <div class="contact-modal-backdrop" on:click=move |_| close_received(())>
                    <div class="contact-modal" role="dialog" aria-modal="true" aria-labelledby="contact-received-text" tabindex="-1" on:keydown=on_received_keydown on:click=move |ev| ev.stop_propagation()>
                        <p id="contact-received-text">{CONTACT_RECEIVED}</p>
                        <button class="btn" id="contact-received-close" type="button" node_ref=close_ref on:click=move |_| close_received(())>"Close"</button>
                    </div>
                </div>
            </Show>

            <h3 class="contact-sub">"Inquiry"</h3>
            <Show when=move || !error.get().is_empty()>
                <p class="contact-error" role="alert">{move || error.get()}</p>
            </Show>
            <form class="contact-form" novalidate on:submit=move |ev| { ev.prevent_default(); send(()); }>
                    <div class="form-grid">
                        <div class="field">
                            <label for="c-name">"Full Name"</label>
                            <input id="c-name" type="text" autocomplete="name" prop:value=move || name.get() on:input=move |ev| { set_name.set(event_target_value(&ev)); set_name_err.set(String::new()); } aria-invalid=move || (!name_err.get().is_empty()).to_string() aria-describedby="c-name-err" disabled=move || busy.get() || sent.get() />
                            <p class="field-error" id="c-name-err" role="alert">{move || name_err.get()}</p>
                        </div>
                        <div class="field">
                            <label for="c-email">"Email Address"</label>
                            <input id="c-email" type="email" autocomplete="email" prop:value=move || email.get() on:input=move |ev| { set_email.set(event_target_value(&ev)); set_email_err.set(String::new()); } aria-invalid=move || (!email_err.get().is_empty()).to_string() aria-describedby="c-email-err" disabled=move || busy.get() || sent.get() />
                            <p class="field-error" id="c-email-err" role="alert">{move || email_err.get()}</p>
                        </div>
                    </div>
                    <div class="form-grid">
                        <div class="field">
                            <label for="c-topic">"Inquiry Topic"</label>
                            <select id="c-topic" prop:value=move || topic.get() on:change=move |ev| { set_topic.set(event_target_value(&ev)); set_topic_err.set(String::new()); } aria-invalid=move || (!topic_err.get().is_empty()).to_string() aria-describedby="c-topic-err" disabled=move || busy.get() || sent.get()>
                                {CONTACT_TOPICS.iter().map(|opt| {
                                    let opt = *opt;
                                    view! { <option value=opt selected=move || topic.get() == opt>{opt}</option> }
                                }).collect_view()}
                            </select>
                            <p class="field-error" id="c-topic-err" role="alert">{move || topic_err.get()}</p>
                        </div>
                        <div class="field">
                            <label for="c-state">"State"</label>
                            <select id="c-state" prop:value=move || state.get() on:change=move |ev| { set_state.set(event_target_value(&ev)); } disabled=move || busy.get() || sent.get()>
                                <option value="" selected=move || state.get().is_empty()>"Select state (optional)"</option>
                                {CONTACT_STATES.iter().map(|opt| {
                                    let opt = *opt;
                                    view! { <option value=opt selected=move || state.get() == opt>{opt}</option> }
                                }).collect_view()}
                            </select>
                        </div>
                    </div>
                    <label for="c-message">"Message"</label>
                    <textarea id="c-message" rows="6" prop:value=move || message.get() on:input=move |ev| { set_message.set(event_target_value(&ev)); set_message_err.set(String::new()); } aria-invalid=move || (!message_err.get().is_empty()).to_string() aria-describedby="c-message-err" disabled=move || busy.get() || sent.get()></textarea>
                    <p class="field-error" id="c-message-err" role="alert">{move || message_err.get()}</p>
                    <div class="turnstile-wrap">
                        <div id="turnstile-contact" class="turnstile-box"></div>
                        <p class="field-error" id="turnstile-contact-msg" role="status">{move || ts_msg.get()}</p>
                    </div>
                    <div class="row" style="margin-top:14px;">
                        <button class="btn" type="submit" disabled=move || busy.get() || sent.get()>{move || if busy.get() { "Sending..." } else { "Send Message" }}</button>
                    </div>
                </form>
                <p class="note">"Do not include a Social Security number, password, or bank details in this form."</p>
        </section>
    }
}

/// The unlocked viewer. Only mounted when DOCUMENTS_OPEN is true.
#[component]
fn DocumentViewer() -> impl IntoView {
    let (selected, set_selected) = signal(0usize);
    let (page_num, set_page_num) = signal(1u32);
    let (page_count, set_page_count) = signal(0u32);
    let (zoom, set_zoom) = signal(1.0f64);
    // Scale that fits the page to the viewer width (1.0 = 100% of CSS points).
    let (fit, set_fit) = signal(1.0f64);
    let (failed, set_failed) = signal(false);
    let (status, set_status) = signal("Loading viewer...".to_string());
    let (ready, set_ready) = signal(false);
    // Bumped on every open/render request so stale async results are ignored.
    let request_id = StoredValue::new(0u64);
    let canvas_ref = NodeRef::<leptos::html::Canvas>::new();
    let stage_ref = NodeRef::<leptos::html::Div>::new();

    let render_current = move || {
        if !ready.get_untracked() || page_count.get_untracked() == 0 {
            return;
        }
        let Some(canvas) = canvas_ref.get_untracked() else {
            return;
        };
        let page = page_num.get_untracked();
        let scale = zoom.get_untracked() * fit.get_untracked();
        let id = request_id.get_value() + 1;
        request_id.set_value(id);
        spawn_local(async move {
            let canvas: web_sys::HtmlCanvasElement = canvas.unchecked_into();
            let result = call_viewer(
                "render",
                &[
                    canvas.into(),
                    JsValue::from_f64(f64::from(page)),
                    JsValue::from_f64(scale),
                ],
            )
            .await;
            if request_id.get_value() != id {
                return;
            }
            match result {
                Ok(_) => {
                    set_failed.set(false);
                    set_status.set(String::new());
                }
                Err(msg) => {
                    set_failed.set(true);
                    set_status.set(format!("Could not show this page: {msg}"));
                }
            }
        });
    };

    let open_selected = move || {
        let item = &DOCUMENTS[selected.get_untracked().min(DOCUMENTS.len() - 1)];
        set_page_count.set(0);
        set_page_num.set(1);
        set_ready.set(false);
        set_failed.set(false);
        let id = request_id.get_value() + 1;
        request_id.set_value(id);
        let Some(path) = item.pdf_path else {
            set_status.set(format!("{} is not yet available.", item.title));
            if viewer_api().is_some() {
                spawn_local(async move {
                    let _ = call_viewer("close", &[]).await;
                });
            }
            if let Some(canvas) = canvas_ref.get_untracked() {
                let canvas: web_sys::HtmlCanvasElement = canvas.unchecked_into();
                canvas.set_width(0);
                canvas.set_height(0);
                let _ = web_sys::HtmlElement::style(&canvas).set_property("width", "0");
                let _ = web_sys::HtmlElement::style(&canvas).set_property("height", "0");
            }
            return;
        };
        set_status.set(format!("Loading {}...", item.title));
        spawn_local(async move {
            let opened = async {
                ensure_viewer_helper().await?;
                call_viewer("open", &[JsValue::from_str(path)]).await
            }
            .await;
            if request_id.get_value() != id {
                return;
            }
            match opened {
                Ok(count) => {
                    let count = count.as_f64().unwrap_or(0.0) as u32;
                    if count == 0 {
                        set_failed.set(true);
                        set_status
                            .set("This document could not be loaded: it has no pages.".to_string());
                        return;
                    }
                    let page_width = match call_viewer("pageSize", &[JsValue::from_f64(1.0)]).await
                    {
                        Ok(size) => js_sys::Reflect::get(&size, &JsValue::from_str("width"))
                            .ok()
                            .and_then(|w| w.as_f64())
                            .unwrap_or(612.0),
                        Err(_) => 612.0,
                    };
                    if request_id.get_value() != id {
                        return;
                    }
                    set_fit.set(fit_scale_for(stage_ref, page_width));
                    set_zoom.set(1.0);
                    set_page_count.set(count);
                    set_ready.set(true);
                    render_current();
                }
                Err(msg) => {
                    set_failed.set(true);
                    set_status.set(format!("This document could not be loaded: {msg}"));
                }
            }
        });
    };

    // Open the selected document when the viewer mounts and whenever the selection changes.
    Effect::new(move |_| {
        selected.get();
        open_selected();
    });

    // Re-render when the page or zoom changes.
    Effect::new(move |_| {
        page_num.get();
        zoom.get();
        render_current();
    });

    // Protections while the unlocked viewer is on screen: no right-click menu,
    // no dragging, and no Ctrl/Cmd+P (print) or Ctrl/Cmd+S (save).
    Effect::new(move |_| {
        let Some(stage) = stage_ref.get() else { return };
        let stage: web_sys::HtmlElement = stage.unchecked_into();
        if stage.dataset().get("protected").is_some() {
            return;
        }
        let _ = stage.dataset().set("protected", "1");
        let on_block =
            Closure::<dyn FnMut(web_sys::Event)>::new(|ev: web_sys::Event| block_event(&ev));
        let _ = stage
            .add_event_listener_with_callback("contextmenu", on_block.as_ref().unchecked_ref());
        let _ =
            stage.add_event_listener_with_callback("dragstart", on_block.as_ref().unchecked_ref());
        on_block.forget();
    });

    let key_handler =
        StoredValue::<Option<Closure<dyn FnMut(web_sys::KeyboardEvent)>>, LocalStorage>::new_local(
            None,
        );
    Effect::new(move |_| {
        if key_handler.with_value(|h| h.is_some()) {
            return;
        }
        let handler =
            Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(|ev: web_sys::KeyboardEvent| {
                let key = ev.key().to_ascii_lowercase();
                if (ev.ctrl_key() || ev.meta_key()) && (key == "p" || key == "s") {
                    ev.prevent_default();
                    ev.stop_propagation();
                }
            });
        if let Some(window) = web_sys::window() {
            let _ = window.add_event_listener_with_callback_and_bool(
                "keydown",
                handler.as_ref().unchecked_ref(),
                true,
            );
        }
        key_handler.set_value(Some(handler));
    });

    on_cleanup(move || {
        let handler = key_handler.try_update_value(|h| h.take()).flatten();
        if let Some(handler) = handler {
            if let Some(window) = web_sys::window() {
                let _ = window.remove_event_listener_with_callback_and_bool(
                    "keydown",
                    handler.as_ref().unchecked_ref(),
                    true,
                );
            }
        }
        if viewer_api().is_some() {
            spawn_local(async move {
                let _ = call_viewer("close", &[]).await;
            });
        }
    });

    let prev = move |_| set_page_num.update(|p| *p = (*p).saturating_sub(1).max(1));
    let next = move |_| {
        let count = page_count.get_untracked();
        set_page_num.update(|p| *p = (*p + 1).min(count.max(1)));
    };
    let zoom_out = move |_| set_zoom.update(|z| *z = (*z - ZOOM_STEP).max(MIN_ZOOM));
    let zoom_in = move |_| set_zoom.update(|z| *z = (*z + ZOOM_STEP).min(MAX_ZOOM));

    view! {
        <div class="doc-catalog" role="list" aria-label="Documents">
            {DOCUMENTS
                .iter()
                .enumerate()
                .map(|(i, item)| {
                    view! {
                        <button
                            id=format!("doc-{}", item.id)
                            class="doc-item"
                            class:on=move || selected.get() == i
                            role="listitem"
                            aria-pressed=move || (selected.get() == i).to_string()
                            on:click=move |_| set_selected.set(i)
                        >
                            <span class="doc-title">{item.title}</span>
                            <span class="doc-desc">{if item.pdf_path.is_some() { item.description } else { "Not yet available" }}</span>
                            {if item.id == "ppm" {
                                view! {
                                    <span class="ppm-draft ppm-draft-entry" role="note">
                                        <span class="ppm-draft-label">"DRAFT: FOR REVIEW ONLY"</span>
                                        <span class="ppm-draft-text">"This is not the final offering document and can't be signed or used to invest. The final memorandum is sent directly to verified investors by Supply Shock Treasury, Inc."</span>
                                    </span>
                                }.into_any()
                            } else {
                                ().into_any()
                            }}
                        </button>
                    }
                })
                .collect_view()}
        </div>

        <Show when=move || DOCUMENTS[selected.get().min(DOCUMENTS.len() - 1)].id == "ppm">
            <div class="ppm-draft ppm-draft-viewer" role="note">
                <span class="ppm-draft-label">"DRAFT: FOR REVIEW ONLY"</span>
                <span class="ppm-draft-text">"This is not the final offering document and can't be signed or used to invest. The final memorandum is sent directly to verified investors by Supply Shock Treasury, Inc."</span>
            </div>
        </Show>

        <div class="ppm-toolbar" role="toolbar" aria-label="Document viewer controls">
            <button class="btn" on:click=prev disabled=move || page_num.get() <= 1>"Previous"</button>
            <span class="ppm-pageinfo" aria-live="polite">
                {move || {
                    let count = page_count.get();
                    if count == 0 {
                        if failed.get() { "Document unavailable".to_string() } else { "Loading...".to_string() }
                    } else {
                        format!("Page {} of {}", page_num.get(), count)
                    }
                }}
            </span>
            <button class="btn" on:click=next disabled={move || page_num.get() >= page_count.get()}>"Next"</button>
            <span class="ppm-sep"></span>
            <button class="btn" on:click=zoom_out disabled=move || zoom.get() <= MIN_ZOOM>"Zoom -"</button>
            <span class="ppm-pageinfo">{move || format!("{}%", (zoom.get() * 100.0).round())}</span>
            <button class="btn" on:click=zoom_in disabled={move || zoom.get() >= MAX_ZOOM}>"Zoom +"</button>
        </div>

        <div class="ppm-stage" node_ref=stage_ref on:contextmenu=|ev| ev.prevent_default()>
            <canvas id="ppm-canvas" node_ref=canvas_ref aria-label=move || {
                let item = &DOCUMENTS[selected.get().min(DOCUMENTS.len() - 1)];
                format!("{} (view only, watermarked)", item.title)
            }></canvas>
            <div class="ppm-watermark" aria-hidden="true"></div>
        </div>
        <p class="toast" class:viewer-error=move || failed.get() role="status">{move || status.get()}</p>
        <p class="note">"View only. This document is confidential and watermarked. Downloading and printing are disabled."</p>
    }
}

/// Locked placeholder shown (blurred) behind the overlay. Contains no PDF path
/// and never loads the viewer helper, PDF.js, or any PDF.
#[component]
fn DocumentsPlaceholder() -> impl IntoView {
    view! {
        <div class="doc-catalog">
            {DOCUMENTS
                .iter()
                .map(|item| {
                    view! {
                        <div class="doc-item">
                            <span class="doc-title">{item.title}</span>
                            <span class="doc-desc">"Coming shortly"</span>
                        </div>
                    }
                })
                .collect_view()}
        </div>
        <div class="ppm-toolbar">
            <span class="btn">"Previous"</span>
            <span class="ppm-pageinfo">"Page - of -"</span>
            <span class="btn">"Next"</span>
        </div>
        <div class="ppm-stage ppm-stage-empty">
            <div class="ppm-watermark" aria-hidden="true"></div>
        </div>
    }
}

#[component]
fn DocumentsPage() -> impl IntoView {
    view! {
        <section class="card elig documents-page" class:locked=!DOCUMENTS_OPEN>
            <div class="elig-lock" aria-hidden=DOCUMENTS_OPEN.to_string()>
                <h2>"Documents"</h2>
                <div class="badge">"PPM In Review – Coming Shortly"</div>
                <p class="doc-preview" role="note"><span class="preview-pill">PREVIEW</span><span>"Preview only — not for execution or distribution."</span></p>
                <p class="doc-change-notice" role="note">"Sale date has not been determined. The site will be updated at least 24 hours before the sale date. Submit the form if you want an email when the date is set."</p>
                <p class="coming">"The Private Placement Memorandum and other offering documents are under final review. They are not on this site yet and are not available for request or download. When released, they will be view only and shared only with investors the Company has verified under Rule 501(a) for a Rule 506(c) offering."</p>
            </div>
            <div class="elig-body" inert=(!DOCUMENTS_OPEN).then_some("") aria-hidden=(!DOCUMENTS_OPEN).to_string()>
                <h2>"Documents"</h2>
                <p class="doc-preview" role="note"><span class="preview-pill">PREVIEW</span><span>"Preview only — not for execution or distribution."</span></p>
                <p class="doc-change-notice" role="note">"Sale date has not been determined. The site will be updated at least 24 hours before the sale date. Submit the form if you want an email when the date is set."</p>
                <p class="note">{WATERMARK_TEXT}</p>
                {if DOCUMENTS_OPEN {
                    view! { <DocumentViewer /> }.into_any()
                } else {
                    view! { <DocumentsPlaceholder /> }.into_any()
                }}
            </div>
        </section>
        <p class="ppm-print-notice">"Printing disabled for confidential documents."</p>
    }
}

const RLUSD_QR: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAUoAAAFKAQAAAABTUiuoAAACTElEQVR4nO2bQY7jIBBFfwWkLEHKAXIUfIM569zAHCUHaMksI2H9WVA47lmMkoXHSF0srKZ5iy+Vqgo+RIg3R768SwKGGmroBSiiYyoiOo2ryFQ8+pIfRKuhcCRJLYk5AuTjSs6hAokkuRwrwNCPUM2eUCETHPV/EWipNh0uwNDP0eJBskLkXsH5/wsw9AM0kDIBQHr4UwQY+u/RovLaxjMLwBwhRPEVCARQjhNg6IfRWkUn5VYlLbsPkNuaO0yAoR+g4G4sjpzhqC0r7Nc4n67V0AtQPNoBS+4VMoXnlmoeMmEVZDtvjYGiZRQXtE0gyQpNqy3V2l+nazVUw5MWx/ZBqK066hSOLXgWrfNRqFEBzSOkV/MKGjLrW6OgGq3UPxoyVgA9ZPo5XauhrRJqy1q06rWVRPUJNd9O12rolltbRm19a9vBo2XZ6VoN3aGciwfS40o1eftVinnwA6GtM+3t914ENctE7nUQrT8cbT6hICxgju7bWokQhC+vjuHpWg3te4s23P6VRtsibleS1reGQIOejruN0YvgDEegXAkUc56GQdWDF4l9q5EjIBPWfm18sABD3xweWv8qWntKy61qMsFVoESh3W8Ngm7OE7QcvvymzYgyn3AUtHvwzbIA+hG5e/DbqkVrGLS/eSKR5dpvI7GKSNxePw2i1VAdxYNzeIq+ogkVnLH26VhafyT699sm0UA9hfnXVzs22yuasdDXUUs9qNcpq4ggm/M0Bvr9zVME0u8bgQJIWiIIrD39TtdqqNgvggw19BD0D6piohcPfmOnAAAAAElFTkSuQmCC";

const CSS: &str = r#"
:root { --navy:#071426; --card:#0c1f3a; --gold:#c5a059; --text:#f4f1ea; --muted:#b7c0cc; --line:rgba(197,160,89,.35); }
* { box-sizing:border-box; }
html, body { margin:0; background:var(--navy); color:var(--text); font-family:"Times New Roman", Times, serif; }
a { color:var(--gold); text-decoration:none; }
a:hover { text-decoration:underline; }
.wrap { max-width:1080px; margin:0 auto; padding:28px 20px 64px; }
header.site { display:flex; gap:22px; align-items:center; border-bottom:1px solid var(--line); padding-bottom:22px; margin-bottom:28px; }
.logo { width:150px; height:150px; object-fit:cover; border:2px solid var(--gold); background:var(--navy); flex:0 0 150px; }
.brand h1 { margin:0 0 6px; font-size:28px; letter-spacing:.08em; font-weight:700; color:var(--gold); }
.brand .sub { margin:0; color:var(--muted); font-size:15px; line-height:1.45; }
.offer-min { display:flex; align-items:center; flex-wrap:nowrap; gap:10px 14px; margin:0 0 14px; padding:14px 18px; border:1px solid var(--gold); border-radius:6px; background:linear-gradient(180deg, rgba(197,160,89,.22), rgba(197,160,89,.08)); box-shadow:0 0 0 1px rgba(197,160,89,.18), 0 10px 28px rgba(0,0,0,.22); }
.offer-min-label { color:#f0d48a; font-size:22px; line-height:1.2; letter-spacing:.14em; font-weight:700; text-transform:uppercase; white-space:nowrap; }
.offer-min-badge { display:inline-flex; align-items:center; justify-content:center; padding:8px 18px; border-radius:999px; background:linear-gradient(180deg, #f0d48a, #c5a059); color:#071426; border:1px solid #f6e2a8; font-size:20px; line-height:1.15; letter-spacing:.04em; font-weight:700; box-shadow:0 0 18px rgba(197,160,89,.45); white-space:nowrap; }
.card { background:var(--card); border:1px solid var(--line); border-radius:6px; padding:18px 20px; margin:16px 0; }
.card h2, .card h3 { margin:0 0 10px; color:var(--gold); letter-spacing:.04em; font-size:18px; }
.section-title { margin:22px 0 4px; color:var(--gold); letter-spacing:.04em; font-size:18px; }
.row { display:flex; align-items:center; gap:10px; flex-wrap:wrap; margin:8px 0; }
.mono { font-family:ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size:13.5px; background:#08192c; border:1px solid var(--line); padding:8px 10px; border-radius:4px; word-break:break-all; color:var(--text); }
button.copy, a.btn, button.btn { appearance:none; border:1px solid var(--gold); background:transparent; color:var(--gold); font-family:inherit; font-size:13px; letter-spacing:.04em; padding:8px 12px; border-radius:4px; cursor:pointer; }
button.copy:hover, a.btn:hover, button.btn:hover { background:rgba(197,160,89,.12); text-decoration:none; }
.grid { display:grid; grid-template-columns:repeat(2, minmax(0,1fr)); gap:14px; }
.tile h3 { font-size:16px; }
.pct { color:var(--gold); font-weight:700; font-size:20px; margin-bottom:6px; }
.tile p, .note, .card p { margin:6px 0 0; color:var(--muted); font-size:14.5px; line-height:1.45; }
.ops { display:flex; flex-wrap:wrap; gap:10px; margin-top:12px; }
.chip { border:1px solid var(--line); border-radius:4px; padding:8px 12px; color:var(--muted); font-size:13.5px; }
.chip b { color:var(--gold); font-weight:700; }
.net { display:inline-block; margin:0 0 10px; padding:4px 10px; border:1px solid #f5d400; border-radius:999px; color:#f5d400; letter-spacing:.08em; font-size:12px; text-transform:uppercase; }
.card p.verified { margin:0 0 10px; color:var(--gold); font-size:13px; letter-spacing:.06em; }
.pay { display:flex; gap:16px; align-items:center; flex-wrap:wrap; margin-top:8px; }
.qrbox { background:#fff; padding:6px; border-radius:4px; }
.qrbox img { width:140px; height:140px; display:block; }
.qrcap { margin:4px 0 0; color:var(--muted); font-size:12px; }
.alert { display:flex; gap:14px; align-items:flex-start; border:1px solid #e6c200; background:rgba(230,194,0,.12); border-radius:6px; padding:14px 16px; margin:16px 0; }
.tri { width:0; height:0; margin-top:4px; border-left:16px solid transparent; border-right:16px solid transparent; border-bottom:28px solid #f5d400; flex:0 0 auto; position:relative; }
.tri:after { content:"!"; position:absolute; left:-4px; top:6px; color:#071426; font-weight:700; font-size:16px; }
.alert h2 { margin:0 0 6px; color:#f5d400; letter-spacing:.04em; font-size:18px; }
.alert p { margin:6px 0 0; color:var(--text); font-size:14.5px; line-height:1.5; }
label { display:block; margin:12px 0 4px; color:var(--gold); font-size:13px; letter-spacing:.04em; }
input[type=text], input[type=email], select { width:100%; background:#08192c; color:var(--text); border:1px solid var(--line); border-radius:4px; padding:8px 10px; font-family:inherit; font-size:14px; }
.check { display:flex; gap:10px; align-items:flex-start; margin:10px 0; color:var(--muted); }
.check input { margin-top:4px; }
.form-grid { display:grid; grid-template-columns:1fr 1fr; gap:0 14px; }
.steps { display:flex; gap:8px; margin:8px 0 14px; }
.step { border:1px solid var(--line); color:var(--muted); border-radius:999px; padding:4px 10px; font-size:12px; letter-spacing:.06em; }
.step.on { border-color:var(--gold); color:var(--gold); }
.result { border:1px solid var(--gold); border-radius:6px; padding:12px 14px; margin:12px 0; }
.disclaimer { margin-top:28px; border-top:1px solid var(--line); padding-top:16px; color:var(--muted); font-size:12.5px; line-height:1.5; }
.xrow { display:flex; align-items:center; gap:12px; margin:0 0 14px; }
.xlink { display:inline-flex; align-items:center; gap:10px; border:1px solid var(--gold); color:var(--gold); border-radius:999px; padding:8px 14px; letter-spacing:.08em; font-size:13px; text-transform:uppercase; }
.xlink:hover { background:rgba(197,160,89,.12); text-decoration:none; }
.xmark { width:16px; height:16px; display:block; }
.toast { color:var(--gold); font-size:12.5px; min-height:1.2em; }
.badge { display:inline-block; margin:4px 0 12px; padding:6px 12px; border:1px solid var(--gold); border-radius:999px; color:var(--gold); letter-spacing:.12em; font-size:12px; text-transform:uppercase; }
.coming { margin:0; color:var(--muted); font-size:15px; line-height:1.5; }
.elig { position:relative; overflow:hidden; }
.elig-lock { display:none; }
.elig.locked .elig-lock { display:flex; flex-direction:column; align-items:center; justify-content:center; text-align:center; position:absolute; inset:0; z-index:2; padding:18px 20px; background:rgba(12,31,58,.72); }
.elig.locked .elig-lock .coming { max-width:720px; }
.elig.locked .elig-body { filter:blur(5px); opacity:.45; pointer-events:none; user-select:none; }
input[type=file] { width:100%; color:var(--muted); font-family:inherit; font-size:14px; }
button.btn:disabled { opacity:.55; cursor:default; }

/* Top navigation bar and hamburger menu */
.topbar { position:sticky; top:0; z-index:20; display:flex; align-items:center; gap:14px; padding:10px 20px; background:#06101f; border-bottom:1px solid var(--line); }
.topbar-brand { color:var(--gold); letter-spacing:.12em; font-size:14px; font-weight:700; }
.topbar-current { color:var(--muted); font-size:13px; letter-spacing:.08em; text-transform:uppercase; margin-left:auto; }
button.burger { appearance:none; display:flex; flex-direction:column; justify-content:center; gap:5px; width:44px; height:40px; padding:8px 9px; border:1px solid var(--gold); border-radius:4px; background:transparent; cursor:pointer; }
button.burger:hover, button.burger.open { background:rgba(197,160,89,.12); }
.burger-line { display:block; height:2px; width:100%; background:var(--gold); border-radius:2px; transition:transform .18s ease, opacity .18s ease; }
button.burger.open .burger-line:nth-child(1) { transform:translateY(7px) rotate(45deg); }
button.burger.open .burger-line:nth-child(2) { opacity:0; }
button.burger.open .burger-line:nth-child(3) { transform:translateY(-7px) rotate(-45deg); }
.menu { position:absolute; right:20px; top:calc(100% + 6px); min-width:220px; display:flex; flex-direction:column; background:var(--card); border:1px solid var(--gold); border-radius:6px; box-shadow:0 8px 24px rgba(0,0,0,.45); overflow:hidden; }
.menu[hidden] { display:none; }
button.menulink { appearance:none; text-align:left; border:0; border-bottom:1px solid var(--line); background:transparent; color:var(--text); font-family:inherit; font-size:15px; letter-spacing:.1em; text-transform:uppercase; padding:13px 18px; cursor:pointer; }
button.menulink:last-child { border-bottom:0; }
button.menulink:hover, button.menulink.on { background:rgba(197,160,89,.12); color:var(--gold); }

/* Header account buttons and the sign-in panel */
/* Leave room for the sticky top bar when My Account scrolls to the account area. */
section.intake, section.intake .account { scroll-margin-top:76px; }
.topbar-account { display:flex; align-items:center; gap:8px; flex:0 0 auto; }
button.topbar-btn { appearance:none; border:1px solid var(--gold); background:transparent; color:var(--gold); font-family:inherit; font-size:13px; letter-spacing:.08em; text-transform:uppercase; padding:8px 12px; border-radius:4px; cursor:pointer; white-space:nowrap; line-height:1.2; }
button.topbar-btn:hover { background:rgba(197,160,89,.12); }
button.topbar-btn:disabled { opacity:.55; cursor:default; }
.menu button.menu-myaccount { display:none; }
.signin-backdrop { position:fixed; inset:0; z-index:50; background:rgba(3,8,18,.72); display:flex; align-items:flex-start; justify-content:center; padding:80px 16px 16px; overflow:auto; }
.signin-panel { width:100%; max-width:440px; background:var(--card); border:1px solid var(--gold); border-radius:6px; box-shadow:0 12px 32px rgba(0,0,0,.55); padding:18px 20px 16px; color:var(--text); }
.signin-panel h2 { margin:0; color:var(--gold); font-size:20px; letter-spacing:.06em; }
.signin-head { display:flex; align-items:center; justify-content:space-between; gap:12px; margin-bottom:6px; }
.signin-panel label { display:block; margin:10px 0 4px; color:var(--gold); font-size:13px; letter-spacing:.04em; }
.signin-panel input[type=email] { width:100%; background:#08192c; color:var(--text); border:1px solid var(--line); border-radius:4px; padding:8px 10px; font-family:inherit; font-size:14px; }
.signin-panel p { margin:8px 0; }
@media (max-width:760px) {
  .topbar { gap:8px; padding:10px 12px; }
  .topbar-brand { font-size:12px; letter-spacing:.06em; }
  .topbar-current { display:none; }
  button.topbar-btn { font-size:12px; padding:8px 9px; letter-spacing:.05em; }
  button.topbar-myaccount { display:none; }
  .menu button.menu-myaccount { display:block; }
}
@media (max-width:350px) {
  .topbar-brand { font-size:11px; letter-spacing:.03em; }
}

/* Contact page */
.contact-email { display:inline-block; font-size:16px; }
.contact-sub { margin:22px 0 4px; color:var(--gold); letter-spacing:.04em; font-size:16px; }
.contact-identity { margin:4px 0 8px; padding:14px 16px; border:1px solid var(--line); border-radius:6px; background:#08192c; }
.contact-identity p { margin:4px 0 0; }
.contact-org { margin:0 !important; color:var(--gold) !important; letter-spacing:.04em; font-size:16px !important; }
.contact-form { margin-top:4px; }
.contact-page .field-error { margin:4px 0 0; color:#f5d400; font-size:13px; line-height:1.3; }
.contact-page .field-error:empty { display:none; }
.contact-page input[aria-invalid=true], .contact-page select[aria-invalid=true], .contact-page textarea[aria-invalid=true] { border-color:#f5d400; }
.contact-error { margin:10px 0 4px; padding:10px 12px; border:1px solid #f5d400; border-radius:6px; background:rgba(230,194,0,.12); color:#f5d400; font-size:14.5px; line-height:1.45; }
.contact-modal-backdrop { position:fixed; inset:0; z-index:60; background:rgba(3,8,18,.72); display:flex; align-items:center; justify-content:center; padding:16px; }
.contact-modal { width:100%; max-width:480px; background:var(--card); border:1px solid var(--gold); border-radius:6px; box-shadow:0 12px 32px rgba(0,0,0,.55); padding:22px 24px 18px; color:var(--text); }
.contact-modal p { margin:0 0 16px; color:var(--text); font-size:15.5px; line-height:1.55; }
.contact-modal .btn { min-width:96px; }
textarea { width:100%; background:#08192c; color:var(--text); border:1px solid var(--line); border-radius:4px; padding:8px 10px; font-family:inherit; font-size:14px; resize:vertical; }

/* Documents page and view-only viewer */
.doc-change-notice { margin:6px 0 12px; padding:10px 14px; border:1px solid #f5d400; border-radius:6px; background:rgba(230,194,0,.12); color:#f5d400; font-weight:700; font-size:15px; letter-spacing:.02em; text-align:center; }
.elig.locked .elig-lock .doc-change-notice { max-width:720px; }
.doc-preview { display:flex; align-items:center; justify-content:center; gap:10px; flex-wrap:wrap; margin:6px 0 8px; padding:8px 14px; border:1px dashed var(--gold); border-radius:6px; color:var(--gold); font-size:15px; font-weight:700; letter-spacing:.02em; text-align:center; }
.preview-pill { display:inline-block; padding:3px 12px; border-radius:999px; background:var(--gold); color:#071426; font-size:12px; font-weight:700; letter-spacing:.16em; text-transform:uppercase; }
.elig.locked .elig-lock .doc-preview { max-width:720px; }
/* Draft notice for the PPM only, in its catalog entry and above the viewer. */
.ppm-draft { display:flex; flex-direction:column; align-items:flex-start; gap:6px; border:1px solid var(--gold); border-left:4px solid var(--gold); border-radius:6px; background:rgba(197,160,89,.10); padding:10px 12px; text-align:left; }
.ppm-draft-label { display:inline-block; padding:3px 10px; border-radius:999px; background:var(--gold); color:#071426; font-size:12px; font-weight:700; letter-spacing:.12em; }
.ppm-draft-text { color:var(--text); font-size:14.5px; line-height:1.45; font-weight:400; letter-spacing:0; }
.ppm-draft-entry { margin-top:8px; }
.ppm-draft-viewer { margin:12px 0 4px; }
.turnstile-wrap { margin:12px 0 4px; max-width:100%; }
.turnstile-box { min-height:65px; max-width:100%; }
.turnstile-box iframe { max-width:100%; }
.doc-catalog { display:grid; grid-template-columns:repeat(3, minmax(0,1fr)); gap:12px; margin:12px 0; }
.doc-item { appearance:none; display:flex; flex-direction:column; gap:4px; text-align:left; border:1px solid var(--line); border-radius:6px; background:#08192c; color:var(--text); font-family:inherit; padding:12px 14px; cursor:pointer; }
button.doc-item:hover, .doc-item.on { border-color:var(--gold); }
.doc-item.on { background:rgba(197,160,89,.12); }
.doc-title { color:var(--gold); font-size:15px; letter-spacing:.03em; }
.doc-desc { color:var(--muted); font-size:12.5px; }
.ppm-toolbar { display:flex; align-items:center; gap:10px; flex-wrap:wrap; margin:10px 0; }
.ppm-pageinfo { color:var(--muted); font-size:13.5px; min-width:90px; text-align:center; }
.ppm-sep { flex:1 1 auto; }
.ppm-stage { position:relative; overflow:auto; max-height:80vh; min-height:420px; background:#1a1a1a; border:1px solid var(--line); border-radius:6px; padding:14px; text-align:center; -webkit-user-select:none; user-select:none; -webkit-touch-callout:none; }
.ppm-stage canvas { display:inline-block; background:#fff; box-shadow:0 2px 12px rgba(0,0,0,.5); max-width:none; -webkit-user-drag:none; user-select:none; }
.ppm-watermark { pointer-events:none; position:absolute; inset:0; z-index:3; background-repeat:repeat; background-image:url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='560' height='240'%3E%3Ctext x='280' y='120' transform='rotate(-30 280 120)' text-anchor='middle' dominant-baseline='middle' font-family='Times New Roman, Times, serif' font-weight='bold' font-size='22' fill='rgba(139,26,26,0.09)'%3ECONFIDENTIAL %E2%80%A2 NOT FOR DISTRIBUTION %E2%80%A2 SST%3C/text%3E%3C/svg%3E"); }
.ppm-print-notice { display:none; }
.toast.viewer-error { color:#f5d400; border:1px solid #f5d400; border-radius:6px; padding:10px 12px; margin-top:10px; font-weight:700; }


/* Eligibility intake (account, uploads, file list) */
.intake .steps { list-style:none; padding:0; flex-wrap:wrap; }
.intake .step { display:inline-block; }
.intake button.btn.on { background:rgba(197,160,89,.22); }
.intake input[type=password] { width:100%; background:#08192c; color:var(--text); border:1px solid var(--line); border-radius:4px; padding:8px 10px; font-family:inherit; font-size:14px; }
.intake input[aria-invalid=true] { border-color:#f5d400; }
.intake .field-error { margin:4px 0 0; color:#f5d400; font-size:13px; line-height:1.3; }
.intake .field-error:empty { display:none; }
.intake .auth-stack { grid-template-columns:1fr; }
.intake .auth-form .details-grid > .field:last-child { grid-column:1 / -1; }
.intake .cats { border:0; margin:8px 0 0; padding:0; min-width:0; }
.intake .cats legend { padding:0; margin:12px 0 4px; color:var(--gold); font-size:13px; letter-spacing:.04em; }
.intake .sr-only { position:absolute; width:1px; height:1px; overflow:hidden; clip:rect(0 0 0 0); white-space:nowrap; }
.intake button.linkbtn { appearance:none; border:0; background:transparent; padding:0; color:var(--gold); font-family:inherit; font-size:inherit; cursor:pointer; text-decoration:underline; }
.intake .signin-link { margin-top:10px; }
.intake .account-head { justify-content:space-between; margin-top:4px; }
.intake .account-who { margin:0; color:var(--muted); font-size:14.5px; word-break:break-all; }
.intake .account-who b { color:var(--text); }
.intake .account-sub { margin:18px 0 4px; color:var(--gold); letter-spacing:.04em; font-size:16px; }
.intake h4.account-sub { font-size:15px; }
.intake .upload-results, .intake .file-list { list-style:none; padding:0; margin:8px 0; }
.intake .upload-results li { font-size:13.5px; margin:4px 0; overflow-wrap:anywhere; }
.intake .upload-ok { color:var(--text); }
.intake .upload-bad { color:#f5d400; }
.intake .file-row { display:flex; align-items:center; justify-content:space-between; gap:10px; padding:8px 10px; margin:6px 0; background:#08192c; border:1px solid var(--line); border-radius:4px; }
.intake .file-info { display:flex; flex-direction:column; gap:2px; min-width:0; }
.intake .fname { overflow-wrap:anywhere; }
.intake .file-meta { color:var(--muted); font-size:12.5px; }
.intake .empty-state { padding:10px 12px; border:1px dashed var(--line); border-radius:4px; }
.intake :focus-visible { outline:2px solid var(--gold); outline-offset:2px; }
/* Sign-in providers (Google and Apple branding on the dark card) */
.intake .provider-block { margin-top:14px; }
.intake .or-divider { display:flex; align-items:center; gap:12px; color:var(--muted); font-size:13.5px; margin:4px 0 12px; }
.intake .or-divider::before, .intake .or-divider::after { content:""; flex:1 1 auto; border-top:1px solid var(--line); }
.intake .provider-buttons { display:flex; flex-direction:column; gap:10px; max-width:360px; }
.intake .provider-btn { appearance:none; display:flex; align-items:center; justify-content:center; gap:10px; width:100%; height:42px; border-radius:4px; font-family:inherit; font-size:15px; font-weight:500; cursor:pointer; padding:0 12px; }
.intake .provider-btn:disabled { opacity:.6; cursor:default; }
.intake .google-btn { background:#131314; border:1px solid #8E918F; color:#E3E3E3; }
.intake .google-btn .g-logo { display:inline-flex; align-items:center; justify-content:center; width:24px; height:24px; background:#fff; border-radius:50%; }
.intake .apple-btn { background:#fff; border:1px solid #fff; color:#000; }
.intake .provider-btn svg { display:block; }
.intake .unsubmitted-notice { border-color:#f5d400; }
.intake select { width:100%; }
@media (max-width:760px) {
  .intake .file-row { align-items:flex-start; }
}

@media print {
  .documents-page, .ppm-stage, .ppm-toolbar, .doc-catalog { display:none !important; }
  .ppm-print-notice { display:block !important; color:#000; font-size:16px; font-weight:700; }
}

@media (max-width:760px) {
  .doc-catalog { grid-template-columns:1fr; }

  header.site { flex-direction:column; align-items:flex-start; }
  .logo { width:120px; height:120px; }
  .grid, .form-grid { grid-template-columns:1fr; }
  .brand h1 { font-size:22px; }
  .offer-min { flex-wrap:nowrap; justify-content:space-between; padding:11px 12px; gap:8px; }
  .offer-min-label { font-size:14px; letter-spacing:.02em; }
  .offer-min-badge { font-size:14px; padding:6px 11px; }
}
"#;

fn copy_text(value: String, flag: WriteSignal<String>) {
    spawn_local(async move {
        let ok = copy_to_clipboard(&value).await;
        flag.set(if ok {
            "Copied".to_string()
        } else {
            "Copy failed".to_string()
        });
    });
}

async fn copy_to_clipboard(text: &str) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    wasm_bindgen_futures::JsFuture::from(window.navigator().clipboard().write_text(text))
        .await
        .is_ok()
}

#[component]
fn CopyButton(value: String, label: &'static str) -> impl IntoView {
    let (status, set_status) = signal(String::new());
    let value_for_click = value.clone();
    view! {
        <button class="copy" on:click=move |_| copy_text(value_for_click.clone(), set_status)>{label}</button>
        <span class="toast">{move || status.get()}</span>
    }
}

// ---------------------------------------------------------------------------
// Intake API: every endpoint, field name, storage key, and limit lives here, so
// the contract with the sst-intake worker can be changed in one place.
//
//   POST /register       JSON {email, password_key, title, first_name, middle_name, last_name, suffix,
//                              street, apt, city, state, zip, phone, categories} -> 201 {ok, token, profile}
//   POST /login          JSON {email, password_key}        -> 200 {ok, token, profile}
//   password_key = hex(PBKDF2-SHA256(password, "sst-intake-pw-v1:" + email.trim().toLowerCase(), 600000)).
//   The browser derives it; the raw password is never sent.
//   POST /logout         Bearer                            -> 200 {ok}
//   GET  /files          Bearer                            -> 200 {ok, files:[...], profile, status, has_unsubmitted_changes, ...}
//   POST /upload         Bearer, raw file as body, X-File-Name: encodeURIComponent(name) -> 201 {ok, file}
//   GET  /files/{id}     Bearer                            -> 200 file bytes (owner only)
//   POST /profile        Bearer, JSON profile fields + wallet + categories -> 200 {ok, profile, ...}
//   POST /submit         Bearer, JSON profile fields + wallet + categories -> 200 {ok, status, ...}
//   GET  /auth/providers                                   -> 200 {ok, google, apple}
//   POST /auth/start     JSON {provider, bind_hash, draft} -> 200 {ok, url}
//   POST /auth/exchange  JSON {code, bind}                 -> 200 {ok, token, profile, draft, account}
//   errors               JSON {ok:false, error:<code>, message:<text>, fields?:{field: message}}
//   back from Google/Apple: site URL + "#sst_auth=<one-time code>" or "#sst_auth_error=<reason>"
// ---------------------------------------------------------------------------

/// Production API. The deploy workflow builds with plain "trunk build --release".
#[cfg_attr(feature = "local-intake", allow(dead_code))]
const INTAKE_API: &str = "https://intake.supplyshocktreasury.com";

/// Local test API (the sst-intake worker under "wrangler dev"). Used only when the
/// crate is built with "--features local-intake", which the deploy workflow never does.
#[cfg(feature = "local-intake")]
const LOCAL_INTAKE_API: &str = "http://127.0.0.1:8787";

fn api_base() -> &'static str {
    #[cfg(feature = "local-intake")]
    {
        LOCAL_INTAKE_API
    }
    #[cfg(not(feature = "local-intake"))]
    {
        INTAKE_API
    }
}

const EP_REGISTER: &str = "/register";
const EP_LOGIN: &str = "/login";
const EP_LOGOUT: &str = "/logout";
const EP_FILES: &str = "/files";
const EP_UPLOAD: &str = "/upload";
const EP_PROFILE: &str = "/profile";
const EP_SUBMIT: &str = "/submit";
const EP_PROVIDERS: &str = "/auth/providers";
const EP_AUTH_START: &str = "/auth/start";
const EP_AUTH_EXCHANGE: &str = "/auth/exchange";
const EP_CONTACT: &str = "/api/contact";
/// Download path for one file: EP_FILES + "/" + id.
fn ep_file(id: &str) -> String {
    format!("{EP_FILES}/{}", String::from(js_sys::encode_uri_component(id)))
}

/// Browser storage for the session token (never the password, never in a URL).
const TOKEN_KEY: &str = "sst_intake_session";
/// Tab storage for the secret that binds a Google/Apple sign-in to this browser.
const BIND_KEY: &str = "sst_intake_oauth_bind";
const RETURN_CODE_KEY: &str = "sst_auth";
const RETURN_ERROR_KEY: &str = "sst_auth_error";

const MAX_UPLOAD_BYTES: f64 = 10.0 * 1024.0 * 1024.0;
const MIN_PASSWORD_LEN: usize = 8;

const UNREACHABLE: &str = "Could not reach the intake service. Nothing was sent. Please try again later.";
const BAD_REPLY: &str = "The intake service sent an unexpected reply, so this was not confirmed. Please try again later.";
const EXPIRED: &str = "Your session has expired. Please sign in again.";

const TITLES: [&str; 5] = ["Mr.", "Mrs.", "Ms.", "Mx.", "Dr."];
const SUFFIXES: [&str; 5] = ["Jr.", "Sr.", "II", "III", "IV"];

/// Accredited investor categories, in display order. "value" is what is sent to the worker.
const CATEGORIES: [(&str, &str, &str); 5] = [
    (
        "income",
        "Income over $200,000",
        "Individual income over $200,000 in each of the two most recent years, and I expect the same this year.",
    ),
    (
        "joint",
        "Joint income over $300,000",
        "Joint income with my spouse over $300,000 in each of the two most recent years, and we expect the same this year.",
    ),
    (
        "worth",
        "Net worth over $1,000,000 excluding primary residence",
        "Net worth over $1,000,000, alone or with my spouse, not counting my primary residence.",
    ),
    (
        "license",
        "Series 7, 65, or 82 in good standing",
        "I hold a Series 7, Series 65, or Series 82 license in good standing.",
    ),
    (
        "entity",
        "Entity with $5,000,000 in assets, or all owners accredited",
        "I am signing for an entity with at least $5,000,000 in assets that was not formed to buy these tokens, or every equity owner is accredited.",
    ),
];

/// Basic info collected at step 3 (and editable in the account view).
#[derive(Clone, Debug, Default, PartialEq)]
struct Details {
    title: String,
    first_name: String,
    middle_name: String,
    last_name: String,
    suffix: String,
    street: String,
    apt: String,
    city: String,
    state: String,
    zip: String,
    phone: String,
}

impl Details {
    fn get(&self, key: &str) -> String {
        match key {
            "title" => self.title.clone(),
            "first_name" => self.first_name.clone(),
            "middle_name" => self.middle_name.clone(),
            "last_name" => self.last_name.clone(),
            "suffix" => self.suffix.clone(),
            "street" => self.street.clone(),
            "apt" => self.apt.clone(),
            "city" => self.city.clone(),
            "state" => self.state.clone(),
            "zip" => self.zip.clone(),
            "phone" => self.phone.clone(),
            _ => String::new(),
        }
    }
    fn set(&mut self, key: &str, value: String) {
        let slot = match key {
            "title" => &mut self.title,
            "first_name" => &mut self.first_name,
            "middle_name" => &mut self.middle_name,
            "last_name" => &mut self.last_name,
            "suffix" => &mut self.suffix,
            "street" => &mut self.street,
            "apt" => &mut self.apt,
            "city" => &mut self.city,
            "state" => &mut self.state,
            "zip" => &mut self.zip,
            "phone" => &mut self.phone,
            _ => return,
        };
        *slot = value;
    }
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "title": self.title.trim(),
            "first_name": self.first_name.trim(),
            "middle_name": self.middle_name.trim(),
            "last_name": self.last_name.trim(),
            "suffix": self.suffix.trim(),
            "street": self.street.trim(),
            "apt": self.apt.trim(),
            "city": self.city.trim(),
            "state": self.state.trim(),
            "zip": self.zip.trim(),
            "phone": self.phone.trim(),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Profile {
    email: String,
    name: String,
    details: Details,
    wallet: String,
    categories: String,
    status: String,
    submitted_at: String,
    last_submitted_at: String,
    submission_count: u64,
    profile_complete: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct StoredFile {
    id: String,
    name: String,
    size: Option<f64>,
    uploaded_at: String,
    submitted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct AccountData {
    files: Vec<StoredFile>,
    profile: Profile,
    has_unsubmitted_changes: bool,
    unsubmitted_files: u64,
    details_changed: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Session {
    token: String,
    profile: Profile,
}

#[derive(Clone, Debug, PartialEq)]
struct ApiError {
    status: u16,
    code: String,
    message: String,
    fields: Vec<(String, String)>,
}

impl ApiError {
    fn local(message: &str) -> Self {
        ApiError { status: 0, code: String::new(), message: message.to_string(), fields: Vec::new() }
    }
    fn unreachable() -> Self {
        ApiError { status: 0, code: "unreachable".into(), message: UNREACHABLE.to_string(), fields: Vec::new() }
    }
    fn is_auth(&self) -> bool {
        self.status == 401
    }
}

fn jstr(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}
fn jbool(v: &serde_json::Value, key: &str) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(false)
}

fn parse_profile(v: &serde_json::Value) -> Profile {
    let p = v.get("profile").unwrap_or(v);
    let mut status = jstr(p, "status");
    if status.is_empty() {
        status = jstr(v, "status");
    }
    let mut details = Details::default();
    for k in ["title", "first_name", "middle_name", "last_name", "suffix", "street", "apt", "city", "state", "zip", "phone"] {
        details.set(k, jstr(p, k));
    }
    Profile {
        email: jstr(p, "email"),
        name: jstr(p, "name"),
        details,
        wallet: jstr(p, "wallet"),
        categories: jstr(p, "categories"),
        status,
        submitted_at: jstr(p, "submitted_at"),
        last_submitted_at: jstr(p, "last_submitted_at"),
        submission_count: p.get("submission_count").and_then(|x| x.as_u64()).unwrap_or(0),
        // Older replies without the flag are treated as complete.
        profile_complete: p.get("profile_complete").and_then(|x| x.as_bool()).unwrap_or(true),
    }
}

fn parse_account(v: &serde_json::Value) -> AccountData {
    let list = if v.is_array() { Some(v) } else { v.get("files") };
    let files = list
        .and_then(|l| l.as_array())
        .map(|arr| arr.iter().filter_map(parse_file).collect())
        .unwrap_or_default();
    AccountData {
        files,
        profile: parse_profile(v),
        has_unsubmitted_changes: jbool(v, "has_unsubmitted_changes"),
        unsubmitted_files: v.get("unsubmitted_files").and_then(|x| x.as_u64()).unwrap_or(0),
        details_changed: jbool(v, "details_changed"),
    }
}

fn parse_file(v: &serde_json::Value) -> Option<StoredFile> {
    if let Some(name) = v.as_str() {
        return Some(StoredFile { id: String::new(), name: name.to_string(), size: None, uploaded_at: String::new(), submitted: true });
    }
    let name = ["name", "filename", "file_name"]
        .iter()
        .map(|k| jstr(v, k))
        .find(|s| !s.is_empty())?;
    let id = ["id", "file_id", "key"].iter().map(|k| jstr(v, k)).find(|s| !s.is_empty()).unwrap_or_default();
    let size = v.get("size").and_then(|s| s.as_f64());
    let uploaded_at = ["uploaded_at", "created_at", "date"]
        .iter()
        .map(|k| jstr(v, k))
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let submitted = v.get("submitted").and_then(|x| x.as_bool()).unwrap_or(true);
    Some(StoredFile { id, name, size, uploaded_at, submitted })
}

/// Reads a reply. Success requires a 2xx status AND a JSON body that is not marked ok:false.
/// A 200 HTML page (for example a fallback page) is never treated as success.
async fn read_json_reply(response: gloo_net::http::Response) -> Result<serde_json::Value, ApiError> {
    let status = response.status();
    let ctype = response.headers().get("content-type").unwrap_or_default().to_ascii_lowercase();
    let text = response.text().await.map_err(|_| ApiError::local(BAD_REPLY))?;
    let parsed: Option<serde_json::Value> = if ctype.contains("json") || text.trim_start().starts_with(['{', '[']) {
        serde_json::from_str(&text).ok()
    } else {
        None
    };
    if (200..300).contains(&status) {
        match parsed {
            Some(v) if v.get("ok").and_then(|o| o.as_bool()) != Some(false) && (v.is_object() || v.is_array()) => Ok(v),
            _ => Err(ApiError { status, code: "bad_reply".into(), message: BAD_REPLY.to_string(), fields: Vec::new() }),
        }
    } else {
        let (code, message, fields) = parsed
            .as_ref()
            .map(|v| {
                let fields = v
                    .get("fields")
                    .and_then(|f| f.as_object())
                    .map(|o| o.iter().filter_map(|(k, m)| m.as_str().map(|m| (k.clone(), m.to_string()))).collect())
                    .unwrap_or_default();
                (jstr(v, "error"), jstr(v, "message"), fields)
            })
            .unwrap_or_default();
        Err(ApiError { status, code, message, fields })
    }
}

fn auth_header(token: &str) -> String {
    format!("Bearer {token}")
}

async fn post_json(url: String, token: Option<&str>, body: String) -> Result<serde_json::Value, ApiError> {
    let mut req = gloo_net::http::Request::post(&url).header("Content-Type", "application/json");
    if let Some(t) = token {
        req = req.header("Authorization", &auth_header(t));
    }
    let request = req.body(body).map_err(|_| ApiError::local("Could not prepare the request. Nothing was sent."))?;
    let response = request.send().await.map_err(|_| ApiError::unreachable())?;
    read_json_reply(response).await
}

fn session_from(v: &serde_json::Value) -> Result<Session, ApiError> {
    let token = jstr(v, "token");
    if token.is_empty() {
        return Err(ApiError::local("The intake service did not start a session, so you are not signed in. Please try again."));
    }
    Ok(Session { token, profile: parse_profile(v) })
}

/// Salt for the browser-side password derivation. Must match the worker's documentation exactly:
/// JavaScript String.prototype.trim and toLowerCase are used so both sides normalize identically.
const PASSWORD_SALT_PREFIX: &str = "sst-intake-pw-v1:";
const PASSWORD_ITERATIONS: u32 = 600_000;

fn normalize_email(email: &str) -> String {
    js_sys::JsString::from(email).trim().to_lower_case().into()
}

/// Derives the 64-hex password key in the browser. None if WebCrypto is unavailable (for example on plain http).
async fn derive_password_key(email: &str, password: &str) -> Option<String> {
    let subtle = web_sys::window()?.crypto().ok()?.subtle();
    let salt = js_sys::Uint8Array::from(format!("{PASSWORD_SALT_PREFIX}{}", normalize_email(email)).as_bytes());
    let pw = js_sys::Uint8Array::from(password.as_bytes());
    let usages = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str("deriveBits"));
    let base_val = wasm_bindgen_futures::JsFuture::from(subtle.import_key_with_str("raw", &pw, "PBKDF2", false, &usages).ok()?).await.ok()?;
    let base: web_sys::CryptoKey = wasm_bindgen::JsCast::dyn_into(base_val).ok()?;
    let params = web_sys::Pbkdf2Params::new_with_str("PBKDF2", "SHA-256", PASSWORD_ITERATIONS, &salt);
    let bits = wasm_bindgen_futures::JsFuture::from(subtle.derive_bits_with_object(&params, &base, 256).ok()?).await.ok()?;
    Some(js_sys::Uint8Array::new(&bits).to_vec().iter().map(|b| format!("{b:02x}")).collect())
}

fn derive_failed() -> ApiError {
    ApiError::local("This browser could not secure your password. Nothing was sent. Please try a current browser.")
}

async fn api_register(email: &str, password: &str, details: &Details, categories: &str, turnstile_token: &str) -> Result<Session, ApiError> {
    let key = derive_password_key(email, password).await.ok_or_else(derive_failed)?;
    let mut body = details.to_json();
    body["email"] = serde_json::json!(email);
    body["password_key"] = serde_json::json!(key);
    body["categories"] = serde_json::json!(categories);
    body["turnstile_token"] = serde_json::json!(turnstile_token);
    let v = post_json(format!("{}{EP_REGISTER}", api_base()), None, body.to_string()).await?;
    session_from(&v)
}

/// Posts a public inquiry to the intake Worker. Success is HTTP 200 with `{ok:true, message}`.
async fn api_contact(name: &str, email: &str, topic: &str, state: &str, message: &str, turnstile_token: &str) -> Result<String, ApiError> {
    let body = serde_json::json!({
        "name": name,
        "email": email,
        "topic": topic,
        "state": state,
        "message": message,
        "turnstile_token": turnstile_token,
    })
    .to_string();
    let v = post_json(format!("{}{EP_CONTACT}", api_base()), None, body).await?;
    Ok(jstr(&v, "message"))
}

async fn api_login(email: &str, password: &str) -> Result<Session, ApiError> {
    let key = derive_password_key(email, password).await.ok_or_else(derive_failed)?;
    let body = serde_json::json!({ "email": email, "password_key": key }).to_string();
    let v = post_json(format!("{}{EP_LOGIN}", api_base()), None, body.to_string()).await?;
    session_from(&v)
}

async fn api_logout(token: &str) -> Result<(), ApiError> {
    let request = gloo_net::http::Request::post(&format!("{}{EP_LOGOUT}", api_base()))
        .header("Authorization", &auth_header(token))
        .build()
        .map_err(|_| ApiError::local("Could not prepare the request."))?;
    let response = request.send().await.map_err(|_| ApiError::unreachable())?;
    read_json_reply(response).await.map(|_| ())
}

async fn api_files(token: &str) -> Result<AccountData, ApiError> {
    let request = gloo_net::http::Request::get(&format!("{}{EP_FILES}", api_base()))
        .header("Authorization", &auth_header(token))
        .build()
        .map_err(|_| ApiError::local("Could not prepare the request."))?;
    let response = request.send().await.map_err(|_| ApiError::unreachable())?;
    let v = read_json_reply(response).await?;
    Ok(parse_account(&v))
}

async fn api_upload(token: &str, file: &web_sys::File) -> Result<(), ApiError> {
    // The raw file is the body, so the browser sends Content-Length and the worker can stream it.
    let request = gloo_net::http::Request::post(&format!("{}{EP_UPLOAD}", api_base()))
        .header("Authorization", &auth_header(token))
        .header("Content-Type", "application/octet-stream")
        .header("X-File-Name", &String::from(js_sys::encode_uri_component(&file.name())))
        .body(file.clone())
        .map_err(|_| ApiError::local("Could not prepare the upload. Nothing was sent."))?;
    let response = request.send().await.map_err(|_| {
        ApiError { status: 0, code: "unreachable".into(), message: "Could not reach the intake service. This file was not uploaded.".into(), fields: Vec::new() }
    })?;
    read_json_reply(response).await.map(|_| ())
}

async fn api_save_profile(token: &str, details: &Details, wallet: &str, categories: &str) -> Result<AccountData, ApiError> {
    let mut body = details.to_json();
    body["wallet"] = serde_json::json!(wallet);
    body["categories"] = serde_json::json!(categories);
    let v = post_json(format!("{}{EP_PROFILE}", api_base()), Some(token), body.to_string()).await?;
    if v.get("saved").and_then(|x| x.as_bool()) != Some(true) {
        return Err(ApiError::local("The intake service did not confirm that your details were saved."));
    }
    Ok(parse_account(&v))
}

async fn api_submit(token: &str, details: &Details, wallet: &str, categories: &str) -> Result<(AccountData, bool), ApiError> {
    let mut body = details.to_json();
    body["wallet"] = serde_json::json!(wallet);
    body["categories"] = serde_json::json!(categories);
    let v = post_json(format!("{}{EP_SUBMIT}", api_base()), Some(token), body.to_string()).await?;
    let data = parse_account(&v);
    if data.profile.status != "submitted" {
        return Err(ApiError::local("The intake service did not confirm the submission. Please check your account and try again."));
    }
    let already = v.get("already_submitted").and_then(|x| x.as_bool()).unwrap_or(false);
    Ok((data, already))
}

/// Which sign-in providers the worker has configured. Any failure means no provider buttons.
async fn api_providers() -> (bool, bool) {
    let Ok(request) = gloo_net::http::Request::get(&format!("{}{EP_PROVIDERS}", api_base())).build() else { return (false, false) };
    let Ok(response) = request.send().await else { return (false, false) };
    match read_json_reply(response).await {
        Ok(v) => (jbool(&v, "google"), jbool(&v, "apple")),
        Err(_) => (false, false),
    }
}

async fn api_auth_start(provider: &str, bind_hash: &str, draft: serde_json::Value) -> Result<String, ApiError> {
    let body = serde_json::json!({ "provider": provider, "bind_hash": bind_hash, "draft": draft }).to_string();
    let v = post_json(format!("{}{EP_AUTH_START}", api_base()), None, body).await?;
    let url = jstr(&v, "url");
    if !(url.starts_with("https://") || url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:")) {
        return Err(ApiError::local(BAD_REPLY));
    }
    Ok(url)
}

struct ExchangeResult {
    session: Session,
    draft: serde_json::Value,
    account: AccountData,
}

async fn api_auth_exchange(code: &str, bind: &str) -> Result<ExchangeResult, ApiError> {
    let body = serde_json::json!({ "code": code, "bind": bind }).to_string();
    let v = post_json(format!("{}{EP_AUTH_EXCHANGE}", api_base()), None, body).await?;
    let session = session_from(&v)?;
    let account = parse_account(v.get("account").unwrap_or(&v));
    Ok(ExchangeResult { session, draft: v.get("draft").cloned().unwrap_or(serde_json::Value::Null), account })
}

/// Fetches one stored file with the Bearer token and returns it as a blob.
async fn api_download(token: &str, id: &str) -> Result<web_sys::Blob, ApiError> {
    let request = gloo_net::http::Request::get(&format!("{}{}", api_base(), ep_file(id)))
        .header("Authorization", &auth_header(token))
        .build()
        .map_err(|_| ApiError::local("Could not prepare the request."))?;
    let response = request.send().await.map_err(|_| ApiError {
        status: 0,
        code: "unreachable".into(),
        message: "Could not reach the intake service. The file was not opened.".into(),
        fields: Vec::new(),
    })?;
    let status = response.status();
    if !(200..300).contains(&status) {
        return Err(read_json_reply(response).await.err().unwrap_or(ApiError { status, code: String::new(), message: String::new(), fields: Vec::new() }));
    }
    let ctype = response.headers().get("content-type").unwrap_or_default().to_ascii_lowercase();
    if ctype.contains("json") || ctype.contains("text/html") {
        return Err(ApiError::local(BAD_REPLY));
    }
    let bytes = response.binary().await.map_err(|_| ApiError::local("The file could not be read."))?;
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(bytes.as_slice()));
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(if ctype.is_empty() { "application/octet-stream" } else { &ctype });
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts)
        .map_err(|_| ApiError::local("The file could not be read."))?;
    if blob.size() <= 0.0 {
        return Err(ApiError::local("The file came back empty."));
    }
    Ok(blob)
}

fn local_store() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}
fn session_store() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.session_storage().ok().flatten())
}
fn saved_token() -> String {
    local_store().and_then(|s| s.get_item(TOKEN_KEY).ok().flatten()).unwrap_or_default()
}
fn save_token(token: &str) {
    if let Some(s) = local_store() {
        let _ = s.set_item(TOKEN_KEY, token);
    }
}
fn forget_token() {
    if let Some(s) = local_store() {
        let _ = s.remove_item(TOKEN_KEY);
    }
}

fn random_hex() -> String {
    let mut bytes = [0u8; 32];
    if let Some(c) = web_sys::window().and_then(|w| w.crypto().ok()) {
        let _ = c.get_random_values_with_u8_array(&mut bytes);
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

async fn sha256_hex(text: &str) -> Option<String> {
    let subtle = web_sys::window()?.crypto().ok()?.subtle();
    let data = js_sys::Uint8Array::from(text.as_bytes());
    let buf = wasm_bindgen_futures::JsFuture::from(subtle.digest_with_str_and_buffer_source("SHA-256", &data).ok()?).await.ok()?;
    Some(js_sys::Uint8Array::new(&buf).to_vec().iter().map(|b| format!("{b:02x}")).collect())
}

/// Reads "#sst_auth=..." / "#sst_auth_error=..." from the URL and removes it from the address bar.
fn take_auth_return() -> Option<(String, String)> {
    let window = web_sys::window()?;
    let hash = window.location().hash().ok()?;
    let body = hash.trim_start_matches('#');
    let (key, value) = body.split_once('=')?;
    if key != RETURN_CODE_KEY && key != RETURN_ERROR_KEY {
        return None;
    }
    let value = String::from(js_sys::decode_uri_component(value).ok()?.as_string()?);
    if let Ok(history) = window.history() {
        let _ = history.replace_state_with_url(&JsValue::NULL, "", Some("#home"));
    }
    Some((key.to_string(), value))
}

fn focus_id(id: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = el.focus();
    }
}

/// Opens a blob in a new tab through a temporary object URL (no token, no public link).
/// If the browser blocks the new tab, the file is downloaded instead.
fn open_blob(blob: &web_sys::Blob, filename: &str) {
    let Ok(url) = web_sys::Url::create_object_url_with_blob(blob) else { return };
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
    let opened = web_sys::window()
        .and_then(|w| w.open_with_url_and_target(&url, "_blank").ok().flatten())
        .is_some();
    if !opened {
        if let Ok(a) = document.create_element("a") {
            let _ = a.set_attribute("href", &url);
            let _ = a.set_attribute("download", filename);
            if let Some(a) = a.dyn_ref::<web_sys::HtmlElement>() {
                a.click();
            }
        }
    }
    let revoke = Closure::once_into_js(move || {
        let _ = web_sys::Url::revoke_object_url(&url);
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 60_000);
    }
}

fn format_size(bytes: f64) -> String {
    if bytes >= 1024.0 * 1024.0 {
        format!("{:.1} MB", bytes / (1024.0 * 1024.0))
    } else if bytes >= 1024.0 {
        format!("{:.0} KB", bytes / 1024.0)
    } else {
        format!("{bytes:.0} bytes")
    }
}

/// "2026-12-23T06:29:16.000Z" -> "2026-12-23". Anything else is shown as sent.
fn format_date(s: &str) -> String {
    if s.len() >= 10 && s.as_bytes().get(4) == Some(&b'-') {
        s[..10].to_string()
    } else {
        s.to_string()
    }
}

fn valid_email(e: &str) -> bool {
    let e = e.trim();
    match e.split_once('@') {
        Some((user, domain)) => {
            !user.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !e.contains(char::is_whitespace)
        }
        None => false,
    }
}

/// Lenient US phone check: 10 digits, or 11 digits starting with 1. Punctuation is ignored.
fn valid_phone(p: &str) -> bool {
    let digits: String = p.chars().filter(|c| c.is_ascii_digit()).collect();
    let others_ok = p.chars().all(|c| c.is_ascii_digit() || " ()-.+".contains(c));
    others_ok && (digits.len() == 10 || (digits.len() == 11 && digits.starts_with('1')))
}

/// ZIP: 5 digits, optionally followed by "-" and 4 digits.
fn valid_zip(z: &str) -> bool {
    let z = z.trim();
    let b = z.as_bytes();
    match b.len() {
        5 => b.iter().all(|c| c.is_ascii_digit()),
        10 => b[..5].iter().all(|c| c.is_ascii_digit()) && b[5] == b'-' && b[6..].iter().all(|c| c.is_ascii_digit()),
        _ => false,
    }
}

/// Best-effort split of the step 1 legal name into first, middle, last, and suffix.
fn split_legal_name(full: &str) -> (String, String, String, String) {
    let mut parts: Vec<String> = full.split_whitespace().map(|s| s.to_string()).collect();
    let mut suffix = String::new();
    if parts.len() > 2 {
        let last = parts.last().unwrap().trim_end_matches('.').to_ascii_lowercase();
        if ["jr", "sr", "ii", "iii", "iv"].contains(&last.as_str()) {
            let s = parts.pop().unwrap();
            let s = s.trim_end_matches(',').trim_end_matches('.').to_string();
            suffix = SUFFIXES.iter().find(|x| x.trim_end_matches('.').eq_ignore_ascii_case(&s)).map(|x| x.to_string()).unwrap_or_default();
        }
    }
    if let Some(last) = parts.last_mut() {
        *last = last.trim_end_matches(',').to_string();
    }
    match parts.len() {
        0 => (String::new(), String::new(), String::new(), suffix),
        1 => (parts[0].clone(), String::new(), String::new(), suffix),
        2 => (parts[0].clone(), String::new(), parts[1].clone(), suffix),
        _ => (parts[0].clone(), parts[1..parts.len() - 1].join(" "), parts[parts.len() - 1].clone(), suffix),
    }
}

/// Checks the first bytes of a file: %PDF-, PNG signature, or JPEG SOI.
async fn file_signature_ok(file: &web_sys::File) -> bool {
    let head = file.slice_with_f64_and_f64(0.0, 8.0).ok();
    let Some(head) = head else { return false };
    let Ok(buf) = wasm_bindgen_futures::JsFuture::from(head.array_buffer()).await else { return false };
    let bytes = js_sys::Uint8Array::new(&buf).to_vec();
    bytes.starts_with(b"%PDF-")
        || bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a])
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
}

fn has_allowed_extension(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".pdf") || n.ends_with(".jpg") || n.ends_with(".jpeg") || n.ends_with(".png")
}

fn files_from_input(input: &web_sys::HtmlInputElement) -> Vec<web_sys::File> {
    match input.files() {
        Some(list) => (0..list.length()).filter_map(|i| list.get(i)).collect(),
        None => Vec::new(),
    }
}

/// Basic XRP Ledger classic address check: starts with r, 25 to 35 characters,
/// Base58 alphabet (no 0, O, I, or l).
fn looks_like_xrpl_address(s: &str) -> bool {
    const B58: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    s.starts_with('r') && (25..=35).contains(&s.len()) && s.chars().all(|c| B58.contains(c))
}

#[derive(Clone, Copy, PartialEq)]
enum AuthMode {
    Create,
    #[allow(dead_code)]
    SignIn,
}

#[derive(Clone, Debug, PartialEq)]
struct UploadResult {
    name: String,
    ok: bool,
    message: String,
}

/// One text field of the basic info form. "prefix" is "p-" or "a-" so step 3 and the account view have separate ids.
#[component]
fn TextField(
    prefix: &'static str,
    key: &'static str,
    label: &'static str,
    autocomplete: &'static str,
    #[prop(optional)] optional: bool,
    #[prop(optional)] inputmode: &'static str,
    details: ReadSignal<Details>,
    set_details: WriteSignal<Details>,
    errors: ReadSignal<Vec<(String, String)>>,
    set_errors: WriteSignal<Vec<(String, String)>>,
    #[prop(optional)] disabled: Signal<bool>,
) -> impl IntoView {
    let id = format!("{}{}", prefix, key.replace('_', "-"));
    let err_id = format!("{id}-err");
    let value = move || details.get().get(key);
    let error = move || errors.get().iter().find(|(k, _)| k == key).map(|(_, m)| m.clone()).unwrap_or_default();
    let error2 = error.clone();
    let has_error = move || !error().is_empty();
    view! {
        <div class="field">
            <label for=id.clone()>{label}{optional.then_some(" (optional)")}</label>
            <input id=id.clone() r#type="text" autocomplete=autocomplete inputmode=inputmode
                prop:value=value
                aria-invalid=move || has_error().to_string()
                aria-describedby=err_id.clone()
                disabled=move || disabled.get()
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    set_details.update(|d| d.set(key, v));
                    set_errors.update(|e| e.retain(|(k, _)| k != key));
                } />
            <p class="field-error" id=err_id role="alert">{error2}</p>
        </div>
    }
}

/// The basic info form: title, names, address, phone.
#[component]
fn DetailsFields(
    prefix: &'static str,
    details: ReadSignal<Details>,
    set_details: WriteSignal<Details>,
    errors: ReadSignal<Vec<(String, String)>>,
    set_errors: WriteSignal<Vec<(String, String)>>,
    disabled: Signal<bool>,
) -> impl IntoView {
    let sel = move |key: &'static str, label: &'static str, autocomplete: &'static str, options: &'static [&'static str]| {
        let id = format!("{}{}", prefix, key.replace('_', "-"));
        view! {
            <div class="field">
                <label for=id.clone()>{label}" (optional)"</label>
                <select id=id autocomplete=autocomplete disabled=move || disabled.get()
                    on:change=move |ev| { let v = event_target_value(&ev); set_details.update(|d| d.set(key, v)); }>
                    <option value="" selected=move || details.get().get(key).is_empty()>""</option>
                    {options.iter().map(|o| {
                        let o = *o;
                        view! { <option value=o selected=move || details.get().get(key) == o>{o}</option> }
                    }).collect_view()}
                </select>
            </div>
        }
    };
    view! {
        <div class="form-grid details-grid">
            {sel("title", "Title", "honorific-prefix", &TITLES)}
            <TextField prefix key="first_name" label="First name" autocomplete="given-name" details set_details errors set_errors disabled />
            <TextField prefix key="middle_name" label="Middle name" autocomplete="additional-name" optional=true details set_details errors set_errors disabled />
            <TextField prefix key="last_name" label="Last name" autocomplete="family-name" details set_details errors set_errors disabled />
            {sel("suffix", "Suffix", "honorific-suffix", &SUFFIXES)}
            <TextField prefix key="street" label="Street address" autocomplete="address-line1" details set_details errors set_errors disabled />
            <TextField prefix key="apt" label="Apt / unit" autocomplete="address-line2" optional=true details set_details errors set_errors disabled />
            <TextField prefix key="city" label="City" autocomplete="address-level2" details set_details errors set_errors disabled />
            <TextField prefix key="state" label="State" autocomplete="address-level1" details set_details errors set_errors disabled />
            <TextField prefix key="zip" label="ZIP code" autocomplete="postal-code" inputmode="numeric" details set_details errors set_errors disabled />
            <TextField prefix key="phone" label="Phone" autocomplete="tel" inputmode="tel" details set_details errors set_errors disabled />
        </div>
    }
}

fn provider_message(reason: &str) -> &'static str {
    match reason {
        "cancelled" => "Sign-in was cancelled. You can try again or use an email and password.",
        "expired" => "The sign-in took too long or has expired. Please try again.",
        "bad_state" | "bad_code" => "That sign-in could not be confirmed. Please start again from this page.",
        "bad_nonce" | "bad_signature" | "bad_audience" | "bad_issuer" | "expired_token" | "bad_token" => {
            "The sign-in from the provider could not be verified. You are not signed in. Please try again."
        }
        "use_password" => "An account already exists for this email with a password. Sign in with your email and password instead.",
        "use_other_provider" => "An account already exists for this email with a different sign-in method. Use that method to sign in.",
        "no_email" => "The provider did not share an email address. Please create an account with your email and a password.",
        "email_unverified" => "The provider has not confirmed that email address. Please create an account with your email and a password.",
        "not_configured" | "provider_unavailable" | "token_exchange_failed" => "That sign-in option is not available right now. Please use an email and password.",
        "rate_limited" => "Too many attempts. Please wait 15 minutes and try again.",
        _ => "Sign-in did not complete. You are not signed in. Please try again.",
    }
}

// ---------------------------------------------------------------------------
// Cloudflare Turnstile on Create Account and the Contact inquiry form.
// ---------------------------------------------------------------------------

/// Public site key of the Turnstile widget for supplyshocktreasury.com.
const TURNSTILE_SITEKEY: &str = "0x4AAAAAAG951pzGeyN1I5z2";
const TURNSTILE_SCRIPT: &str = "https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit";
const TURNSTILE_BOX_ID: &str = "turnstile-signup";
const TURNSTILE_CONTACT_BOX_ID: &str = "turnstile-contact";
const TURNSTILE_LOAD_FAILED: &str = "The verification check could not load. Please refresh the page, or email info@supplyshocktreasury.com.";
const TURNSTILE_NEEDED: &str = "Please complete the verification check above the Create account button, then try again.";
const TURNSTILE_NOT_PASSED: &str = "The verification check did not pass. Please try again, or email info@supplyshocktreasury.com.";

thread_local! {
    static TS_WIDGET: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static TS_CALLBACKS: std::cell::RefCell<Vec<Closure<dyn FnMut(JsValue)>>> = const { std::cell::RefCell::new(Vec::new()) };
    static TS_BOX: std::cell::RefCell<&'static str> = const { std::cell::RefCell::new(TURNSTILE_BOX_ID) };
    static TS_ACTION: std::cell::RefCell<&'static str> = const { std::cell::RefCell::new("signup") };
}

fn turnstile_box_id() -> &'static str {
    TS_BOX.with(|b| *b.borrow())
}

fn turnstile_action() -> &'static str {
    TS_ACTION.with(|a| *a.borrow())
}

/// Local test builds only: ?tskey=<Cloudflare test site key> picks a test key.
fn turnstile_sitekey() -> String {
    #[cfg(feature = "local-intake")]
    {
        if let Some(search) = web_sys::window().and_then(|w| w.location().search().ok()) {
            for pair in search.trim_start_matches('?').split('&') {
                if let Some(v) = pair.strip_prefix("tskey=") {
                    if !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric()) {
                        return v.to_string();
                    }
                }
            }
        }
        // Cloudflare's "always passes" test key, unless ?tskey= picks another.
        return "1x00000000000000000000AA".to_string();
    }
    #[cfg(not(feature = "local-intake"))]
    TURNSTILE_SITEKEY.to_string()
}

fn turnstile_api() -> Option<JsValue> {
    let w = web_sys::window()?;
    let api = js_sys::Reflect::get(&w, &JsValue::from_str("turnstile")).ok()?;
    (api.is_object()).then_some(api)
}

fn turnstile_call(name: &str, args: &[JsValue]) -> Option<JsValue> {
    let api = turnstile_api()?;
    let f = js_sys::Reflect::get(&api, &JsValue::from_str(name)).ok()?.dyn_into::<js_sys::Function>().ok()?;
    let argv = js_sys::Array::new();
    for a in args {
        argv.push(a);
    }
    f.apply(&api, &argv).ok()
}

fn turnstile_remove() {
    let id = TS_WIDGET.with(|w| w.borrow_mut().take());
    if let Some(id) = id {
        let _ = turnstile_call("remove", &[JsValue::from_str(&id)]);
    }
    TS_CALLBACKS.with(|c| c.borrow_mut().clear());
}

fn turnstile_reset() {
    let id = TS_WIDGET.with(|w| w.borrow().clone());
    match id {
        Some(id) => {
            let _ = turnstile_call("reset", &[JsValue::from_str(&id)]);
        }
        None => {
            let _ = turnstile_call("reset", &[]);
        }
    }
}

fn turnstile_callback(f: impl FnMut(JsValue) + 'static) -> JsValue {
    let c = Closure::<dyn FnMut(JsValue)>::new(f);
    let v = c.as_ref().clone();
    TS_CALLBACKS.with(|list| list.borrow_mut().push(c));
    v
}

fn turnstile_render(set_token: WriteSignal<String>, set_msg: WriteSignal<String>) -> bool {
    let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id(turnstile_box_id())) else {
        return false;
    };
    if turnstile_api().is_none() {
        return false;
    }
    turnstile_remove();
    let opts = js_sys::Object::new();
    let set = |k: &str, v: JsValue| {
        let _ = js_sys::Reflect::set(&opts, &JsValue::from_str(k), &v);
    };
    set("sitekey", JsValue::from_str(&turnstile_sitekey()));
    set("theme", JsValue::from_str("dark"));
    set("size", JsValue::from_str("normal"));
    set("action", JsValue::from_str(turnstile_action()));
    set(
        "callback",
        turnstile_callback(move |t| {
            set_token.set(t.as_string().unwrap_or_default());
            set_msg.set(String::new());
        }),
    );
    set(
        "expired-callback",
        turnstile_callback(move |_| {
            set_token.set(String::new());
            set_msg.set("The verification check expired. Please complete it again.".into());
        }),
    );
    set(
        "timeout-callback",
        turnstile_callback(move |_| {
            set_token.set(String::new());
        }),
    );
    set(
        "error-callback",
        turnstile_callback(move |_| {
            set_token.set(String::new());
            set_msg.set(TURNSTILE_NOT_PASSED.into());
        }),
    );
    match turnstile_call("render", &[el.into(), opts.into()]) {
        Some(id) => {
            TS_WIDGET.with(|w| *w.borrow_mut() = id.as_string());
            true
        }
        None => false,
    }
}

/// Loads the Turnstile script once, then renders the widget into its box.
fn turnstile_start(set_token: WriteSignal<String>, set_msg: WriteSignal<String>) {
    turnstile_mount(TURNSTILE_BOX_ID, "signup", set_token, set_msg);
}

/// Same Turnstile mount used by Create Account, targeted at the Contact form.
fn turnstile_start_contact(set_token: WriteSignal<String>, set_msg: WriteSignal<String>) {
    turnstile_mount(TURNSTILE_CONTACT_BOX_ID, "contact", set_token, set_msg);
}

fn turnstile_mount(box_id: &'static str, action: &'static str, set_token: WriteSignal<String>, set_msg: WriteSignal<String>) {
    TS_BOX.with(|b| *b.borrow_mut() = box_id);
    TS_ACTION.with(|a| *a.borrow_mut() = action);
    if turnstile_api().is_some() {
        if !turnstile_render(set_token, set_msg) {
            set_msg.set(TURNSTILE_LOAD_FAILED.into());
        }
        return;
    }
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    let script = match doc.get_element_by_id("turnstile-script") {
        Some(s) => s,
        None => {
            let Ok(s) = doc.create_element("script") else { return };
            let _ = s.set_attribute("id", "turnstile-script");
            let _ = s.set_attribute("src", TURNSTILE_SCRIPT);
            let _ = s.set_attribute("async", "");
            let _ = s.set_attribute("defer", "");
            if let Some(head) = doc.head() {
                let _ = head.append_child(&s);
            }
            s
        }
    };
    let onload = Closure::<dyn FnMut()>::once(move || {
        // The box may have gone away if the visitor left the step meanwhile.
        let present = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id(box_id)).is_some();
        if present && !turnstile_render(set_token, set_msg) {
            set_msg.set(TURNSTILE_LOAD_FAILED.into());
        }
    });
    let onerror = Closure::<dyn FnMut()>::once(move || {
        set_msg.set(TURNSTILE_LOAD_FAILED.into());
    });
    let _ = script.add_event_listener_with_callback("load", onload.as_ref().unchecked_ref());
    let _ = script.add_event_listener_with_callback("error", onerror.as_ref().unchecked_ref());
    onload.forget();
    onerror.forget();
    // If the script never arrives, say so after a while.
    set_timeout(
        move || {
            let present = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id(box_id)).is_some();
            let rendered = TS_WIDGET.with(|w| w.borrow().is_some());
            if present && !rendered && turnstile_api().is_none() {
                set_msg.set(TURNSTILE_LOAD_FAILED.into());
            }
        },
        std::time::Duration::from_millis(15000),
    );
}

#[component]
fn Portal() -> impl IntoView {
    let ui = session_ui();
    let (step, set_step) = signal(1u8);
    let (name, set_name) = signal(String::new());
    let (email, set_email) = signal(String::new());
    let (state, set_state) = signal(String::new());
    let (cats, set_cats) = signal([false; 5]);
    let (wallet, set_wallet) = signal(String::new());

    let (name_err, set_name_err) = signal(String::new());
    let (email_err, set_email_err) = signal(String::new());
    let (state_err, set_state_err) = signal(String::new());
    let (cats_err, set_cats_err) = signal(String::new());
    let (wallet_err, set_wallet_err) = signal(String::new());
    let (acct_email_err, set_acct_email_err) = signal(String::new());
    let (pw_err, set_pw_err) = signal(String::new());

    let (mode, set_mode) = signal(AuthMode::Create);
    let (acct_email, set_acct_email) = signal(String::new());
    let (password, set_password) = signal(String::new());
    let (password2, set_password2) = signal(String::new());
    let (pw2_err, set_pw2_err) = signal(String::new());
    let (auth_busy, set_auth_busy) = signal(false);
    let (auth_msg, set_auth_msg) = signal(String::new());
    // Step 3 basic info (id prefix "p-") and its inline errors.
    let (details, set_details) = signal(Details::default());
    let (detail_errs, set_detail_errs) = signal(Vec::<(String, String)>::new());
    // Account view / finish-your-details basic info (id prefix "a-").
    let (adetails, set_adetails) = signal(Details::default());
    let (adetail_errs, set_adetail_errs) = signal(Vec::<(String, String)>::new());
    let (providers, set_providers) = signal((false, false));
    let (provider_busy, set_provider_busy) = signal(String::new());
    let (returning, set_returning) = signal(false);
    // Turnstile token for Create Account, and a message if the check fails to load or expires.
    let (ts_token, set_ts_token) = signal(String::new());
    let (ts_msg, set_ts_msg) = signal(String::new());
    let (needs_details, set_needs_details) = signal(false);
    let (saving, set_saving) = signal(false);
    let (save_msg, set_save_msg) = signal(String::new());
    let (prefilled, set_prefilled) = signal(false);

    let (token, set_token) = signal(String::new());
    let (loading, set_loading) = signal(false);
    let (account_email, set_account_email) = signal(String::new());
    let (files, set_files) = signal(Vec::<StoredFile>::new());
    let (files_loaded, set_files_loaded) = signal(false);
    let (files_error, set_files_error) = signal(String::new());
    let (submitted_at, set_submitted_at) = signal(String::new());
    let (last_submitted_at, set_last_submitted_at) = signal(String::new());
    let (submission_count, set_submission_count) = signal(0u64);
    let (submitted, set_submitted) = signal(false);
    let (has_unsubmitted, set_has_unsubmitted) = signal(false);
    let (unsubmitted_files, set_unsubmitted_files) = signal(0u64);
    let (details_changed, set_details_changed) = signal(false);

    let (uploading, set_uploading) = signal(false);
    let (upload_results, set_upload_results) = signal(Vec::<UploadResult>::new());
    let (opening, set_opening) = signal(String::new());
    let (file_msg, set_file_msg) = signal(String::new());
    let (submitting, set_submitting) = signal(false);
    let (submit_msg, set_submit_msg) = signal(String::new());
    let (signing_out, _set_signing_out) = signal(false);

    let qualifies = move || cats.get().iter().any(|c| *c);
    let signed_in = move || !token.get().is_empty();
    let busy = move || uploading.get() || submitting.get() || signing_out.get() || saving.get() || !opening.get().is_empty();
    let form_busy = Signal::derive(move || auth_busy.get() || !provider_busy.get().is_empty() || returning.get());
    let acct_form_busy = Signal::derive(move || busy());
    let show_details = move || signed_in() && needs_details.get();
    let show_account = move || signed_in() && !needs_details.get();
    let any_provider = move || { let (g, a) = providers.get(); g || a };

    let chosen_categories = move || {
        let c = cats.get_untracked();
        CATEGORIES
            .iter()
            .zip(c.iter())
            .filter(|(_, on)| **on)
            .map(|(cat, _)| cat.1)
            .collect::<Vec<_>>()
            .join("; ")
    };
    let set_cats_from = move |categories: &str| {
        let mut next = [false; 5];
        for (i, cat) in CATEGORIES.iter().enumerate() {
            next[i] = categories.split("; ").any(|s| s.trim() == cat.1);
        }
        set_cats.set(next);
    };

    // Checks the basic info. "require_all" is true when creating an account or finishing details.
    let validate_details = move |d: &Details, require_all: bool| -> Vec<(String, String)> {
        let mut errs = Vec::new();
        let req = |key: &str, value: &str, msg: &str, errs: &mut Vec<(String, String)>| {
            if require_all && value.trim().is_empty() {
                errs.push((key.to_string(), msg.to_string()));
            }
        };
        req("first_name", &d.first_name, "Enter your first name.", &mut errs);
        req("last_name", &d.last_name, "Enter your last name.", &mut errs);
        req("street", &d.street, "Enter your street address.", &mut errs);
        req("city", &d.city, "Enter your city.", &mut errs);
        req("state", &d.state, "Enter your state.", &mut errs);
        if d.zip.trim().is_empty() {
            if require_all {
                errs.push(("zip".into(), "Enter your ZIP code.".into()));
            }
        } else if !valid_zip(&d.zip) {
            errs.push(("zip".into(), "Enter a 5-digit ZIP code, or ZIP+4.".into()));
        }
        if d.phone.trim().is_empty() {
            if require_all {
                errs.push(("phone".into(), "Enter your phone number.".into()));
            }
        } else if !valid_phone(&d.phone) {
            errs.push(("phone".into(), "Enter a 10-digit US phone number.".into()));
        }
        errs
    };

    // Ends the local session and returns to the sign-in form.
    let end_session = move |message: String| {
        forget_token();
        set_token.set(String::new());
        set_files.set(Vec::new());
        set_files_loaded.set(false);
        set_upload_results.set(Vec::new());
        set_file_msg.set(String::new());
        set_submit_msg.set(String::new());
        set_save_msg.set(String::new());
        set_submitted.set(false);
        set_submitted_at.set(String::new());
        set_has_unsubmitted.set(false);
        set_needs_details.set(false);
        set_adetails.set(Details::default());
        set_adetail_errs.set(Vec::new());
        set_password.set(String::new());
        set_password2.set(String::new());
        set_pw2_err.set(String::new());
        set_wallet.set(String::new());
        set_mode.set(AuthMode::Create);
        set_step.set(3);
        let expired = message == EXPIRED;
        set_auth_msg.set(message.clone());
        ui.signed_in.set(false);
        if expired {
            // Offer the header sign-in straight away, with the reason.
            ui.login_notice.set(message);
            ui.login_open.set(true);
        }
    };

    // Applies an account payload to the view. "replace" overwrites the editable fields with saved values.
    let apply_account = move |data: AccountData, replace: bool| {
        let p = data.profile.clone();
        if !p.email.is_empty() {
            set_account_email.set(p.email.clone());
        }
        if replace {
            set_adetails.set(p.details.clone());
            set_wallet.set(p.wallet.clone());
            set_cats_from(&p.categories);
        } else {
            // Saved values fill anything the visitor has not typed in this visit.
            set_adetails.update(|d| {
                for k in ["title", "first_name", "middle_name", "last_name", "suffix", "street", "apt", "city", "state", "zip", "phone"] {
                    let saved = p.details.get(k);
                    if d.get(k).trim().is_empty() && !saved.is_empty() {
                        d.set(k, saved);
                    }
                }
            });
            if wallet.get_untracked().trim().is_empty() && !p.wallet.is_empty() {
                set_wallet.set(p.wallet.clone());
            }
            if !p.categories.is_empty() && !cats.get_untracked().iter().any(|c| *c) {
                set_cats_from(&p.categories);
            }
        }
        set_submitted.set(p.status == "submitted");
        set_submitted_at.set(p.submitted_at);
        set_last_submitted_at.set(p.last_submitted_at);
        set_submission_count.set(p.submission_count);
        set_has_unsubmitted.set(data.has_unsubmitted_changes);
        set_unsubmitted_files.set(data.unsubmitted_files);
        set_details_changed.set(data.details_changed);
        set_files.set(data.files);
        set_files_loaded.set(true);
        set_needs_details.set(!p.profile_complete);
    };

    // Loads the file list and saved profile for the signed-in account.
    let load_account = move |t: String, keep_entered: bool| {
        set_loading.set(true);
        set_files_error.set(String::new());
        spawn_local(async move {
            match api_files(&t).await {
                Ok(data) => apply_account(data, !keep_entered),
                Err(e) if e.is_auth() => end_session(EXPIRED.to_string()),
                Err(e) => {
                    set_files_error.set(if e.status == 0 && e.code == "unreachable" {
                        "Could not reach the intake service to load your files. Nothing was changed.".to_string()
                    } else if e.message.is_empty() {
                        "Your files could not be loaded. Please try again.".to_string()
                    } else {
                        e.message
                    });
                }
            }
            set_loading.set(false);
        });
    };

    // Restores the step 1-3 answers kept on the server across a Google/Apple redirect.
    let restore_draft = move |draft: &serde_json::Value| {
        if !draft.is_object() {
            return;
        }
        let d_name = jstr(draft, "legal_name");
        if !d_name.is_empty() {
            set_name.set(d_name);
        }
        let d_email = jstr(draft, "email");
        if !d_email.is_empty() {
            set_email.set(d_email);
        }
        if let Some(list) = draft.get("categories").and_then(|c| c.as_array()) {
            let mut next = [false; 5];
            for (i, cat) in CATEGORIES.iter().enumerate() {
                next[i] = list.iter().any(|c| c.as_str() == Some(cat.1));
            }
            if next.iter().any(|c| *c) {
                set_cats.set(next);
            }
        }
        set_details.update(|d| {
            for k in ["title", "first_name", "middle_name", "last_name", "suffix", "street", "apt", "city", "state", "zip", "phone"] {
                let v = jstr(draft, k);
                if !v.is_empty() {
                    d.set(k, v);
                }
            }
        });
    };

    // Page load: finish a Google/Apple return, or reopen a saved session.
    Effect::new(move |_| {
        let auth_return = take_auth_return();
        let saved = saved_token();
        spawn_local(async move {
            set_providers.set(api_providers().await);
        });
        match auth_return {
            Some((key, value)) if key == RETURN_ERROR_KEY => {
                set_step.set(3);
                set_mode.set(AuthMode::Create);
                ui.login_notice.set(provider_message(&value).to_string());
                ui.login_open.set(true);
                if !saved.is_empty() {
                    set_token.set(saved.clone());
                    load_account(saved, false);
                }
            }
            Some((_, code)) => {
                let bind = session_store().and_then(|s| s.get_item(BIND_KEY).ok().flatten()).unwrap_or_default();
                if let Some(s) = session_store() {
                    let _ = s.remove_item(BIND_KEY);
                }
                set_step.set(3);
                if bind.is_empty() {
                    set_mode.set(AuthMode::Create);
                    ui.login_notice.set("This sign-in was started in a different browser or tab. Please try signing in again.".into());
                    ui.login_open.set(true);
                    return;
                }
                set_returning.set(true);
                set_auth_msg.set("Finishing sign-in...".into());
                spawn_local(async move {
                    match api_auth_exchange(&code, &bind).await {
                        Ok(res) => {
                            save_token(&res.session.token);
                            restore_draft(&res.draft);
                            set_account_email.set(res.session.profile.email.clone());
                            let mut account = res.account;
                            // Answers from before the redirect fill anything the account does not have yet.
                            let p = &mut account.profile;
                            for k in ["title", "first_name", "middle_name", "last_name", "suffix", "street", "apt", "city", "state", "zip", "phone"] {
                                let v = jstr(&res.draft, k);
                                if p.details.get(k).is_empty() && !v.is_empty() {
                                    p.details.set(k, v);
                                }
                            }
                            if p.categories.is_empty() {
                                let c = chosen_categories();
                                if !c.is_empty() {
                                    p.categories = c;
                                }
                            }
                            apply_account(account, true);
                            set_token.set(res.session.token);
                            set_auth_msg.set(String::new());
                        }
                        Err(e) => {
                            set_mode.set(AuthMode::Create);
                            ui.login_notice.set(match (e.status, e.code.as_str()) {
                                (0, "unreachable") => "Could not reach the intake service to finish signing in. You are not signed in. Please try again.".to_string(),
                                (_, "invalid_code") if !e.message.is_empty() => e.message,
                                _ if !e.message.is_empty() && e.status < 500 => e.message,
                                _ => "Sign-in did not complete. You are not signed in. Please try again.".to_string(),
                            });
                            ui.login_open.set(true);
                        }
                    }
                    set_returning.set(false);
                });
            }
            _ => {
                if !saved.is_empty() {
                    set_token.set(saved.clone());
                    set_step.set(3);
                    load_account(saved, false);
                }
            }
        }
    });

    let next_from_1 = move |_| {
        let n = name.get_untracked().trim().to_string();
        let e = email.get_untracked().trim().to_string();
        let s = state.get_untracked().trim().to_string();
        set_name_err.set(if n.is_empty() { "Enter your legal name.".into() } else { String::new() });
        set_email_err.set(if e.is_empty() {
            "Enter your email.".into()
        } else if !valid_email(&e) {
            "Enter a valid email address.".into()
        } else {
            String::new()
        });
        set_state_err.set(if s.is_empty() { "Enter your state of residence.".into() } else { String::new() });
        if n.is_empty() {
            focus_id("p-name");
        } else if e.is_empty() || !valid_email(&e) {
            focus_id("p-email");
        } else if s.is_empty() {
            focus_id("p-state");
        } else {
            set_step.set(2);
        }
    };

    // Prefills step 3 from step 1. Anything already typed in step 3 is kept (step 3 values win).
    let prefill_step3 = move || {
        if acct_email.get_untracked().trim().is_empty() {
            set_acct_email.set(email.get_untracked().trim().to_string());
        }
        let (first, middle, last, suffix) = split_legal_name(&name.get_untracked());
        let s1 = state.get_untracked().trim().to_string();
        let first_time = !prefilled.get_untracked();
        set_details.update(|d| {
            let fill = |d: &mut Details, k: &str, v: String| {
                if d.get(k).trim().is_empty() && !v.is_empty() {
                    d.set(k, v);
                }
            };
            if first_time || (d.first_name.trim().is_empty() && d.last_name.trim().is_empty()) {
                fill(d, "first_name", first);
                fill(d, "middle_name", middle);
                fill(d, "last_name", last);
                fill(d, "suffix", suffix);
            }
            fill(d, "state", s1);
        });
        set_prefilled.set(true);
    };

    let next_from_2 = move |_| {
        if qualifies() {
            set_cats_err.set(String::new());
            prefill_step3();
            set_mode.set(AuthMode::Create);
            set_auth_msg.set(String::new());
            set_step.set(3);
        } else {
            set_cats_err.set("Check a category to continue. If none applies, this offering is not open to you.".into());
        }
    };

    // Turnstile: render when the Create Account step is shown, remove it when leaving.
    Effect::new(move |_| {
        let show = step.get() == 3 && !signed_in() && !returning.get();
        if show {
            set_ts_token.set(String::new());
            set_ts_msg.set(String::new());
            set_timeout(move || turnstile_start(set_ts_token, set_ts_msg), std::time::Duration::from_millis(0));
        } else {
            turnstile_remove();
            set_ts_token.set(String::new());
        }
    });

    let do_auth = move |_| {
        if !ELIGIBILITY_OPEN || form_busy.get_untracked() {
            return;
        }
        let m = mode.get_untracked();
        let e = acct_email.get_untracked().trim().to_string();
        let pw = password.get_untracked();
        set_acct_email_err.set(if e.is_empty() {
            "Enter your email.".into()
        } else if !valid_email(&e) {
            "Enter a valid email address.".into()
        } else {
            String::new()
        });
        set_pw_err.set(if pw.is_empty() {
            "Enter your password.".into()
        } else if m == AuthMode::Create && pw.chars().count() < MIN_PASSWORD_LEN {
            format!("Use a password with at least {MIN_PASSWORD_LEN} characters.")
        } else {
            String::new()
        });
        let pw2 = password2.get_untracked();
        set_pw2_err.set(if m == AuthMode::Create && (pw2.is_empty() || pw2 != pw) {
            "Passwords do not match.".into()
        } else {
            String::new()
        });
        let d = details.get_untracked();
        let errs = if m == AuthMode::Create { validate_details(&d, true) } else { Vec::new() };
        set_detail_errs.set(errs.clone());
        if m == AuthMode::Create {
            if let Some((k, _)) = errs.first() {
                set_auth_msg.set("Please fix the fields marked above.".into());
                focus_id(&format!("p-{}", k.replace('_', "-")));
                return;
            }
        }
        if !acct_email_err.get_untracked().is_empty() {
            focus_id("p-acct-email");
            return;
        }
        if !pw_err.get_untracked().is_empty() {
            focus_id("p-password");
            return;
        }
        if !pw2_err.get_untracked().is_empty() {
            focus_id("p-password2");
            return;
        }
        let ts = ts_token.get_untracked();
        if m == AuthMode::Create && ts.is_empty() {
            // Show the message once, under the verification check.
            if ts_msg.get_untracked().is_empty() {
                set_ts_msg.set(TURNSTILE_NEEDED.into());
            }
            set_auth_msg.set(String::new());
            return;
        }
        set_auth_busy.set(true);
        set_auth_msg.set(if m == AuthMode::Create { "Creating your account...".into() } else { "Signing in...".into() });
        spawn_local(async move {
            let result = if m == AuthMode::Create {
                api_register(&e, &pw, &d, &chosen_categories(), &ts).await
            } else {
                api_login(&e, &pw).await
            };
            set_password.set(String::new());
            set_password2.set(String::new());
            match result {
                Ok(session) => {
                    save_token(&session.token);
                    set_account_email.set(if session.profile.email.is_empty() { e.clone() } else { session.profile.email.clone() });
                    set_token.set(session.token.clone());
                    set_auth_msg.set(String::new());
                    set_needs_details.set(!session.profile.profile_complete);
                    load_account(session.token, m == AuthMode::Create);
                    if m == AuthMode::Create {
                        // Show what was just entered until the saved profile loads.
                        set_adetails.set(d.clone());
                    }
                }
                Err(err) => {
                    if m == AuthMode::Create && !err.fields.is_empty() {
                        set_detail_errs.set(err.fields.clone());
                    }
                    let msg = match (m, err.status, err.code.as_str()) {
                        (_, 0, "unreachable") => UNREACHABLE.to_string(),
                        (_, _, "bad_reply") => BAD_REPLY.to_string(),
                        (AuthMode::Create, 400, "invalid_fields") => "Please fix the fields marked above.".to_string(),
                        // The worker says "Sign in instead."; point to the header Sign In instead.
                        (AuthMode::Create, 409, "account_exists") => "An account already exists for this email. Use Sign In at the top of the page.".to_string(),
                        (AuthMode::Create, 409, _) if !err.message.is_empty() => err.message.clone(),
                        (AuthMode::Create, 409, _) => "An account already exists for this email. Use Sign In at the top of the page.".to_string(),
                        (AuthMode::SignIn, 401, _) | (AuthMode::SignIn, 400, _) | (AuthMode::SignIn, 404, _) => {
                            if err.code == "provider_only" && !err.message.is_empty() { err.message.clone() } else { "The email or password is incorrect.".to_string() }
                        }
                        (_, 429, _) => "Too many attempts. Please wait 15 minutes and try again.".to_string(),
                        _ if !err.message.is_empty() && err.status < 500 => err.message.clone(),
                        _ => "The intake service could not complete this request. Nothing was changed. Please try again later.".to_string(),
                    };
                    set_auth_msg.set(msg);
                    if m == AuthMode::Create {
                        // Turnstile tokens are single use: get a fresh one for the next try.
                        set_ts_token.set(String::new());
                        turnstile_reset();
                    }
                }
            }
            set_auth_busy.set(false);
        });
    };

    // Starts Google or Apple sign-in. The step 1-3 answers are kept on the server, not in the URL.
    let start_provider = move |provider: &'static str| {
        if form_busy.get_untracked() {
            return;
        }
        set_provider_busy.set(provider.to_string());
        set_auth_msg.set(if provider == "google" { "Opening Google...".into() } else { "Opening Apple...".into() });
        spawn_local(async move {
            let bind = random_hex();
            let Some(bind_hash) = sha256_hex(&bind).await else {
                set_auth_msg.set("This browser cannot start that sign-in. Please use an email and password.".into());
                set_provider_busy.set(String::new());
                return;
            };
            let mut draft = details.get_untracked().to_json();
            draft["legal_name"] = serde_json::json!(name.get_untracked().trim());
            draft["email"] = serde_json::json!(if email.get_untracked().trim().is_empty() { acct_email.get_untracked().trim().to_string() } else { email.get_untracked().trim().to_string() });
            let c = cats.get_untracked();
            draft["categories"] = serde_json::json!(CATEGORIES.iter().zip(c.iter()).filter(|(_, on)| **on).map(|(cat, _)| cat.1).collect::<Vec<_>>());
            if let Some(s) = session_store() {
                let _ = s.set_item(BIND_KEY, &bind);
            }
            match api_auth_start(provider, &bind_hash, draft).await {
                Ok(url) => {
                    if let Some(w) = web_sys::window() {
                        let _ = w.location().set_href(&url);
                    }
                }
                Err(e) => {
                    set_auth_msg.set(match (e.status, e.code.as_str()) {
                        (0, "unreachable") => UNREACHABLE.to_string(),
                        _ if !e.message.is_empty() && e.status < 500 => e.message,
                        _ => "That sign-in option is not available right now. Please use an email and password.".to_string(),
                    });
                    set_provider_busy.set(String::new());
                }
            }
        });
    };

    let on_files_chosen = move |ev: web_sys::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let chosen = files_from_input(&input);
        input.set_value("");
        let t = token.get_untracked();
        if chosen.is_empty() || t.is_empty() || uploading.get_untracked() {
            return;
        }
        set_uploading.set(true);
        set_file_msg.set(String::new());
        set_upload_results.set(Vec::new());
        spawn_local(async move {
            let mut results = Vec::new();
            let mut uploaded_any = false;
            let mut session_ended = false;
            for file in chosen {
                let fname = file.name();
                let problem = if !has_allowed_extension(&fname) || !file_signature_ok(&file).await {
                    Some("Not uploaded. Only PDF, JPG, and PNG files are accepted.".to_string())
                } else if file.size() > MAX_UPLOAD_BYTES {
                    Some(format!("Not uploaded. This file is too large ({}). Each file must be 10 MB or smaller.", format_size(file.size())))
                } else if file.size() <= 0.0 {
                    Some("Not uploaded. This file is empty.".to_string())
                } else {
                    None
                };
                if let Some(message) = problem {
                    results.push(UploadResult { name: fname, ok: false, message });
                    continue;
                }
                match api_upload(&t, &file).await {
                    Ok(()) => {
                        uploaded_any = true;
                        results.push(UploadResult { name: fname, ok: true, message: "Uploaded.".into() });
                    }
                    Err(e) if e.is_auth() => {
                        session_ended = true;
                        break;
                    }
                    Err(e) => {
                        let message = match (e.status, e.code.as_str()) {
                            (0, "unreachable") => "Not uploaded. Could not reach the intake service.".to_string(),
                            (_, "bad_reply") => "Not confirmed. The intake service sent an unexpected reply.".to_string(),
                            (413, _) => "Not uploaded. This file is too large.".to_string(),
                            (415, _) => "Not uploaded. Only PDF, JPG, and PNG files are accepted.".to_string(),
                            // The worker's own message already says the file was not uploaded: show it once.
                            (_, _) if e.message.starts_with("This file was not uploaded") => e.message.clone(),
                            (_, _) if !e.message.is_empty() => format!("Not uploaded. {}", e.message),
                            _ => format!("Not uploaded. The intake service refused the upload (HTTP {}).", e.status),
                        };
                        results.push(UploadResult { name: fname, ok: false, message });
                    }
                }
            }
            if session_ended {
                set_uploading.set(false);
                end_session(EXPIRED.to_string());
                return;
            }
            let failed = results.iter().filter(|r| !r.ok).count();
            let ok = results.len() - failed;
            set_file_msg.set(match (ok, failed) {
                (0, f) => format!("No files were uploaded. {f} could not be uploaded."),
                (o, 0) => format!("{o} file(s) uploaded."),
                (o, f) => format!("{o} file(s) uploaded. {f} could not be uploaded."),
            });
            set_upload_results.set(results);
            set_uploading.set(false);
            if uploaded_any {
                set_submit_msg.set(String::new());
                load_account(t, true);
            }
        });
    };

    let open_file = move |id: String, fname: String| {
        let t = token.get_untracked();
        if t.is_empty() || id.is_empty() || !opening.get_untracked().is_empty() {
            return;
        }
        set_opening.set(id.clone());
        set_file_msg.set(String::new());
        spawn_local(async move {
            match api_download(&t, &id).await {
                Ok(blob) => open_blob(&blob, &fname),
                Err(e) if e.is_auth() => end_session(EXPIRED.to_string()),
                Err(e) if e.status == 404 => set_file_msg.set("That file could not be opened. It may have been removed.".into()),
                Err(e) => set_file_msg.set(if e.message.is_empty() { "That file could not be opened. Please try again.".into() } else { e.message }),
            }
            set_opening.set(String::new());
        });
    };

    // Saves details, wallet and categories without submitting. "finishing" is the finish-your-details screen.
    let save_details = move |finishing: bool| {
        let t = token.get_untracked();
        if t.is_empty() || busy() || loading.get_untracked() {
            return;
        }
        let d = adetails.get_untracked();
        let w = wallet.get_untracked().trim().to_string();
        let mut errs = validate_details(&d, true);
        set_wallet_err.set(if finishing && w.is_empty() {
            String::new()
        } else if w.is_empty() || looks_like_xrpl_address(&w) {
            String::new()
        } else {
            "Enter the XRP Ledger r-address you control.".into()
        });
        if finishing {
            set_cats_err.set(if qualifies() { String::new() } else { "Check at least one category.".into() });
            if !qualifies() && errs.is_empty() {
                errs.push(("categories".into(), String::new()));
            }
        }
        set_adetail_errs.set(errs.clone());
        if !errs.is_empty() || !wallet_err.get_untracked().is_empty() {
            set_save_msg.set("Please fix the fields marked above. Nothing was saved.".into());
            if let Some((k, _)) = errs.iter().find(|(k, _)| k != "categories") {
                focus_id(&format!("a-{}", k.replace('_', "-")));
            }
            return;
        }
        set_saving.set(true);
        set_save_msg.set("Saving...".into());
        spawn_local(async move {
            match api_save_profile(&t, &d, &w, &chosen_categories()).await {
                Ok(data) => {
                    let complete = data.profile.profile_complete;
                    apply_account(data, true);
                    if finishing && !complete {
                        set_needs_details.set(true);
                        set_save_msg.set("Saved, but some required details are still missing. Please check the fields above.".into());
                    } else {
                        set_save_msg.set("Your details are saved.".into());
                        if finishing {
                            set_submit_msg.set(String::new());
                        }
                    }
                }
                Err(e) if e.is_auth() => end_session(EXPIRED.to_string()),
                Err(e) => {
                    if !e.fields.is_empty() {
                        set_adetail_errs.set(e.fields.clone());
                    }
                    set_save_msg.set(match (e.status, e.code.as_str()) {
                        (0, "unreachable") => "Could not reach the intake service. Your details were not saved.".to_string(),
                        (_, "bad_reply") => "The intake service did not confirm that your details were saved. Please try again.".to_string(),
                        _ if !e.message.is_empty() => format!("Not saved. {}", e.message),
                        _ => format!("Not saved. The intake service refused the change (HTTP {}).", e.status),
                    });
                }
            }
            set_saving.set(false);
        });
    };

    let submit_review = move |_| {
        let t = token.get_untracked();
        if t.is_empty() || busy() || loading.get_untracked() {
            return;
        }
        let d = adetails.get_untracked();
        let w = wallet.get_untracked().trim().to_string();
        let errs = validate_details(&d, true);
        set_wallet_err.set(if looks_like_xrpl_address(&w) { String::new() } else { "Enter the XRP Ledger r-address you control.".into() });
        set_cats_err.set(if qualifies() { String::new() } else { "Check at least one category.".into() });
        set_adetail_errs.set(errs.clone());
        if !errs.is_empty() || !looks_like_xrpl_address(&w) || !qualifies() {
            set_submit_msg.set("Please fix the fields marked above before submitting.".into());
            return;
        }
        if files.get_untracked().is_empty() {
            set_submit_msg.set("Upload at least one proof document before you submit for review.".into());
            return;
        }
        let cats_str = chosen_categories();
        set_submitting.set(true);
        set_submit_msg.set("Submitting...".into());
        spawn_local(async move {
            match api_submit(&t, &d, &w, &cats_str).await {
                Ok((data, already)) => {
                    apply_account(data, true);
                    set_submit_msg.set(if already { "Your packet is already submitted for review. Nothing new has changed since then.".into() } else { String::new() });
                    set_save_msg.set(String::new());
                    load_account(t, true);
                }
                Err(e) if e.is_auth() => end_session(EXPIRED.to_string()),
                Err(e) if e.status == 409 && e.code == "submit_in_progress" => {
                    // Another click is still being processed. Check the account and show its real state, calmly.
                    match api_files(&t).await {
                        Ok(data) => {
                            let done = data.profile.status == "submitted" && !data.has_unsubmitted_changes;
                            apply_account(data, true);
                            set_submit_msg.set(if done { "Your packet is submitted for review.".into() } else { "Your submission is still being processed. Please wait a moment, then check this page again.".into() });
                        }
                        Err(e2) if e2.is_auth() => end_session(EXPIRED.to_string()),
                        Err(_) => set_submit_msg.set("Your submission is still being processed. Please wait a moment, then check this page again.".into()),
                    }
                }
                Err(e) => {
                    if !e.fields.is_empty() {
                        set_adetail_errs.set(e.fields.clone());
                    }
                    set_submit_msg.set(match (e.status, e.code.as_str()) {
                        (0, "unreachable") => "Could not reach the intake service. Your package was not submitted for review.".to_string(),
                        (_, "bad_reply") => "The intake service did not confirm the submission. Please try again later.".to_string(),
                        _ if !e.message.is_empty() => format!("Not submitted. {}", e.message),
                        _ => format!("Not submitted. The intake service refused the submission (HTTP {}).", e.status),
                    })
                }
            }
            set_submitting.set(false);
        });
    };

    Effect::new(move |_| {
        ui.signed_in.set(signed_in());
    });

    // Header "Sign Out".
    Effect::new(move |prev: Option<u32>| {
        let n = ui.signout_request.get();
        if prev.is_some() && prev != Some(n) {
            end_session("You are signed out.".into());
        }
        n
    });

    // Header sign-in panel signed in: open that account here.
    Effect::new(move |prev: Option<u32>| {
        let n = ui.login_done.get();
        if prev.is_some() && prev != Some(n) {
            let saved = saved_token();
            if !saved.is_empty() {
                set_auth_msg.set(String::new());
                set_step.set(3);
                set_token.set(saved.clone());
                load_account(saved, false);
                set_timeout(scroll_to_intake, std::time::Duration::from_millis(80));
            }
        }
        n
    });

    // Header "My Account".
    Effect::new(move |prev: Option<u32>| {
        let n = ui.account_request.get();
        if prev.is_some() && prev != Some(n) {
            set_timeout(scroll_to_intake, std::time::Duration::from_millis(80));
        }
        n
    });

    // "Need an account? Start the intake".
    Effect::new(move |prev: Option<u32>| {
        let n = ui.intake_request.get();
        if prev.is_some() && prev != Some(n) && token.get_untracked().is_empty() {
            set_step.set(1);
            set_timeout(|| { scroll_to_intake(); focus_id("p-name"); }, std::time::Duration::from_millis(80));
        }
        n
    });

    let step_class = move |n: u8| step.get() == n || (n == 3 && signed_in());
    let submit_done = move || submitted.get() && !has_unsubmitted.get();

    let provider_buttons = move || view! {
        <Show when=any_provider>
            <div class="provider-block">
                <div class="or-divider" role="separator"><span>"or"</span></div>
                <div class="provider-buttons">
                    <Show when=move || providers.get().0>
                        <button class="provider-btn google-btn" type="button" disabled=move || form_busy.get() on:click=move |_| start_provider("google")>
                            <span class="g-logo" aria-hidden="true">
                                <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" width="20" height="20">
                                    <path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z"/>
                                    <path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z"/>
                                    <path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z"/>
                                    <path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z"/>
                                </svg>
                            </span>
                            <span>{move || if provider_busy.get() == "google" { "Opening Google..." } else { "Continue with Google" }}</span>
                        </button>
                    </Show>
                    <Show when=move || providers.get().1>
                        <button class="provider-btn apple-btn" type="button" disabled=move || form_busy.get() on:click=move |_| start_provider("apple")>
                            <span class="apple-logo" aria-hidden="true">
                                <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="20" height="20" fill="currentColor">
                                    <path d="M16.37 12.63c-.03-2.6 2.12-3.85 2.22-3.91-1.21-1.77-3.09-2.01-3.76-2.04-1.6-.16-3.12.94-3.93.94-.81 0-2.06-.92-3.39-.89-1.74.03-3.35 1.01-4.25 2.57-1.81 3.14-.46 7.79 1.3 10.34.86 1.25 1.89 2.65 3.24 2.6 1.3-.05 1.79-.84 3.36-.84 1.57 0 2.01.84 3.39.81 1.4-.02 2.29-1.27 3.14-2.53.99-1.45 1.4-2.85 1.42-2.92-.03-.01-2.72-1.04-2.74-4.13zM13.8 5.03c.72-.87 1.2-2.08 1.07-3.28-1.03.04-2.28.69-3.02 1.55-.66.77-1.24 2-1.09 3.18 1.15.09 2.32-.58 3.04-1.45z"/>
                                </svg>
                            </span>
                            <span>{move || if provider_busy.get() == "apple" { "Opening Apple..." } else { "Continue with Apple" }}</span>
                        </button>
                    </Show>
                </div>
            </div>
        </Show>
    };

    view! {
        <section class="card elig intake" class:locked=!ELIGIBILITY_OPEN>
            <div class="elig-lock" aria-hidden=ELIGIBILITY_OPEN.to_string()>
                <h2>"Eligibility"</h2>
                <div class="badge">"Sale date to be determined."</div>
                <p class="doc-change-notice" role="note">"Sale date has not been determined. The site will be updated at least 24 hours before the sale date. Submit the form if you want an email when the date is set."</p>
            </div>

            <div class="elig-body" inert=(!ELIGIBILITY_OPEN).then_some("") aria-hidden=(!ELIGIBILITY_OPEN).to_string()>
            <Show when=move || ELIGIBILITY_OPEN>
                <h2>"Eligibility"</h2>
                <div class="badge">"Sale date to be determined."</div>
                <p class="doc-change-notice" role="note">"Sale date has not been determined. The site will be updated at least 24 hours before the sale date. Submit the form if you want an email when the date is set."</p>
            </Show>
            <ol class="steps" aria-label="Eligibility steps">
                <li class="step" class:on=move || step_class(1) aria-current=move || (step.get()==1 && !signed_in()).then_some("step")>"1  Identify"</li>
                <li class="step" class:on=move || step_class(2) aria-current=move || (step.get()==2 && !signed_in()).then_some("step")>"2  Qualify"</li>
                <li class="step" class:on=move || step_class(3) aria-current=move || (step.get()==3 || signed_in()).then_some("step")>"3  Create Account"</li>
            </ol>
            <p>"Step 3 is where you create an account or sign in. Then you upload your proof documents and submit them for review. This does not verify you, and it does not buy SST."</p>

            <Show when=move || step.get()==1 && !signed_in()>
                <form novalidate on:submit=move |ev| { ev.prevent_default(); next_from_1(()); }>
                <div class="form-grid">
                    <div>
                        <label for="p-name">"Legal name"</label>
                        <input id="p-name" type="text" autocomplete="name" prop:value=move || name.get() on:input=move |ev| { set_name.set(event_target_value(&ev)); set_name_err.set(String::new()); } aria-invalid=move || (!name_err.get().is_empty()).to_string() aria-describedby="p-name-err" />
                        <p class="field-error" id="p-name-err">{move || name_err.get()}</p>
                    </div>
                    <div>
                        <label for="p-email">"Email"</label>
                        <input id="p-email" type="email" autocomplete="email" prop:value=move || email.get() on:input=move |ev| { set_email.set(event_target_value(&ev)); set_email_err.set(String::new()); } aria-invalid=move || (!email_err.get().is_empty()).to_string() aria-describedby="p-email-err" />
                        <p class="field-error" id="p-email-err">{move || email_err.get()}</p>
                    </div>
                    <div>
                        <label for="p-state">"State of residence"</label>
                        <input id="p-state" type="text" autocomplete="address-level1" prop:value=move || state.get() on:input=move |ev| { set_state.set(event_target_value(&ev)); set_state_err.set(String::new()); } aria-invalid=move || (!state_err.get().is_empty()).to_string() aria-describedby="p-state-err" />
                        <p class="field-error" id="p-state-err">{move || state_err.get()}</p>
                    </div>
                </div>
                <div class="row" style="margin-top:8px;">
                    <button class="btn" type="submit">"Continue"</button>
                </div>
                </form>
                <p class="note signin-link">"Already have an account? " <button class="linkbtn" type="button" on:click=move |_| { ui.login_notice.set(String::new()); ui.login_open.set(true); }>"Sign In at the top of the page"</button></p>
            </Show>

            <Show when=move || step.get()==2 && !signed_in()>
                <form novalidate on:submit=move |ev| { ev.prevent_default(); next_from_2(()); }>
                <p>"Check every category that applies. One is enough to continue. None of these is proof."</p>
                <fieldset class="cats" aria-describedby="p-cats-err">
                    <legend class="sr-only">"Accredited investor categories"</legend>
                    {CATEGORIES.iter().enumerate().map(|(i, cat)| {
                        let text = cat.2;
                        view! {
                            <label class="check"><input type="checkbox" prop:checked=move || cats.get()[i] on:change=move |ev| { let on = event_target_checked(&ev); set_cats.update(|c| c[i] = on); set_cats_err.set(String::new()); } />{text}</label>
                        }
                    }).collect_view()}
                </fieldset>
                <p class="field-error" id="p-cats-err" role="alert">{move || cats_err.get()}</p>
                <div class="row">
                    <button class="btn" type="button" on:click=move |_| set_step.set(1)>"Back"</button>
                    <button class="btn" type="submit">"See if I can continue"</button>
                </div>
                <Show when=move || !qualifies() && cats_err.get().is_empty()>
                    <p class="note">"Check a category to continue. If none applies, this offering is not open to you."</p>
                </Show>
                </form>
            </Show>

            <Show when=move || returning.get() && !signed_in()>
                <p class="toast" role="status" aria-live="polite">"Finishing sign-in..."</p>
            </Show>

            <Show when=move || step.get()==3 && !signed_in() && !returning.get()>
                <Show when=move || mode.get()==AuthMode::Create>
                    <p>"Enter your basic information and choose a password. After that you can upload proof documents over more than one visit and submit them for review when you are ready."</p>
                </Show>
                <form class="auth-form" novalidate on:submit=move |ev| { ev.prevent_default(); do_auth(()); }>
                <Show when=move || mode.get()==AuthMode::Create>
                    <DetailsFields prefix="p-" details set_details errors=detail_errs set_errors=set_detail_errs disabled=form_busy />
                </Show>
                <div class="form-grid auth-stack">
                    <div class="field">
                        <label for="p-acct-email">"Email"</label>
                        <input id="p-acct-email" type="email" autocomplete="email" prop:value=move || acct_email.get() on:input=move |ev| { set_acct_email.set(event_target_value(&ev)); set_acct_email_err.set(String::new()); } aria-invalid=move || (!acct_email_err.get().is_empty()).to_string() aria-describedby="p-acct-email-err" />
                        <p class="field-error" id="p-acct-email-err">{move || acct_email_err.get()}</p>
                    </div>
                    <div class="field">
                        <label for="p-password">"Password (you choose, 8+ characters)"</label>
                        <input id="p-password" type="password" autocomplete="new-password" prop:value=move || password.get() on:input=move |ev| { set_password.set(event_target_value(&ev)); set_pw_err.set(String::new()); if password2.get_untracked() == password.get_untracked() { set_pw2_err.set(String::new()); } } aria-invalid=move || (!pw_err.get().is_empty()).to_string() aria-describedby="p-password-err" />
                        <p class="field-error" id="p-password-err">{move || pw_err.get()}</p>
                    </div>
                    <Show when=move || mode.get()==AuthMode::Create>
                        <div class="field">
                            <label for="p-password2">"Re-enter password"</label>
                            <input id="p-password2" type="password" autocomplete="new-password" prop:value=move || password2.get() on:input=move |ev| { set_password2.set(event_target_value(&ev)); if password2.get_untracked() == password.get_untracked() { set_pw2_err.set(String::new()); } } aria-invalid=move || (!pw2_err.get().is_empty()).to_string() aria-describedby="p-password2-err" />
                            <p class="field-error" id="p-password2-err">{move || pw2_err.get()}</p>
                        </div>
                    </Show>
                </div>
                <div class="turnstile-wrap">
                    <div id="turnstile-signup" class="turnstile-box"></div>
                    <p class="field-error" id="turnstile-msg" role="status">{move || ts_msg.get()}</p>
                </div>
                <div class="row" style="margin-top:8px;">
                    <button class="btn" type="button" disabled=move || form_busy.get() on:click=move |_| set_step.set(2)>"Back"</button>
                    <button class="btn" type="submit" disabled=move || form_busy.get()>
                        {move || if auth_busy.get() { "Please wait..." } else { "Create account" }}
                    </button>
                </div>
                </form>
                {provider_buttons()}
                <p class="toast" role="status" aria-live="polite">{move || auth_msg.get()}</p>
            </Show>

            <Show when=show_details>
                <div class="account finish-details">
                <div class="row account-head">
                    <p class="account-who">"Signed in as " <b>{move || account_email.get()}</b></p>
                </div>
                <h3 class="account-sub">"Finish your details"</h3>
                <p>"Before you upload documents, please complete your basic information. Required fields must be filled in. After this you can upload proof documents and submit them for review."</p>
                <form novalidate on:submit=move |ev| { ev.prevent_default(); save_details(true); }>
                <DetailsFields prefix="a-" details=adetails set_details=set_adetails errors=adetail_errs set_errors=set_adetail_errs disabled=acct_form_busy />
                <Show when=move || !qualifies()>
                    <fieldset class="cats" aria-describedby="a-cats-err">
                        <legend>"How you qualify"</legend>
                        {CATEGORIES.iter().enumerate().map(|(i, cat)| {
                            let text = cat.2;
                            view! {
                                <label class="check"><input type="checkbox" prop:checked=move || cats.get()[i] on:change=move |ev| { let on = event_target_checked(&ev); set_cats.update(|c| c[i] = on); set_cats_err.set(String::new()); } />{text}</label>
                            }
                        }).collect_view()}
                    </fieldset>
                    <p class="field-error" id="a-cats-err" role="alert">{move || cats_err.get()}</p>
                </Show>
                <label for="a-wallet">"XRP Ledger wallet you control (r-address). Not an exchange. Not a DEX."</label>
                <input id="a-wallet" type="text" autocomplete="off" spellcheck="false" placeholder="r... on the XRP Ledger" prop:value=move || wallet.get() on:input=move |ev| { set_wallet.set(event_target_value(&ev)); set_wallet_err.set(String::new()); } disabled=move || acct_form_busy.get() aria-invalid=move || (!wallet_err.get().is_empty()).to_string() aria-describedby="a-wallet-hint a-wallet-err" />
                <p class="note" id="a-wallet-hint">"Optional for now. You can add it later from your account, but it is needed before you submit for review."</p>
                <p class="field-error" id="a-wallet-err">{move || wallet_err.get()}</p>
                <div class="row" style="margin-top:8px;">
                    <button class="btn" type="submit" disabled=move || busy()>{move || if saving.get() { "Saving..." } else { "Save and continue" }}</button>
                </div>
                </form>
                <p class="toast" role="status" aria-live="polite">{move || save_msg.get()}</p>
                </div>
            </Show>

            <Show when=show_account>
                <div class="account">
                <div class="row account-head">
                    <p class="account-who">"Signed in as " <b>{move || account_email.get()}</b></p>
                </div>

                <Show when=move || submitted.get()>
                    <div class="result submitted" role="status">
                        <b>"Submitted for review"</b>
                        {move || { let d = format_date(&submitted_at.get()); if d.is_empty() { ".".to_string() } else { format!(" on {d}.") } }}
                        {move || if submission_count.get() > 1 {
                            let d = format_date(&last_submitted_at.get());
                            if d.is_empty() { String::new() } else { format!(" Last submitted on {d}.") }
                        } else { String::new() }}
                        " The Company reviews the documents. Submitting does not verify you, authorize a wallet, or accept a subscription. You can still upload more documents and submit again."
                    </div>
                </Show>
                <Show when=move || submitted.get() && has_unsubmitted.get()>
                    <div class="result unsubmitted-notice" role="status">
                        {move || {
                            let mut parts = Vec::new();
                            let n = unsubmitted_files.get();
                            if n == 1 { parts.push("1 newly added file has".to_string()); }
                            else if n > 1 { parts.push(format!("{n} newly added files have")); }
                            if details_changed.get() { parts.push(if parts.is_empty() { "Your saved details have".to_string() } else { "and your saved details have".to_string() }); }
                            format!("{} not been submitted yet. Click Submit for Review to send {} to the Company.", parts.join(" "), if n > 0 { "them" } else { "the change" })
                        }}
                    </div>
                </Show>
                <Show when=move || !submitted.get()>
                    <div class="result">"You may meet a Rule 501(a) category. That is not verification. Attach the matching proof below. The memorandum is still not available from this page."</div>
                </Show>
                <p>"Send IRS forms, statements dated within three months, license proof, entity evidence, or a third-party letter. Do not put a Social Security number in the form."</p>

                <h3 class="account-sub">"Your details"</h3>
                <DetailsFields prefix="a-" details=adetails set_details=set_adetails errors=adetail_errs set_errors=set_adetail_errs disabled=acct_form_busy />
                <label for="p-wallet">"XRP Ledger wallet you control (r-address). Not an exchange. Not a DEX."</label>
                <input id="p-wallet" type="text" autocomplete="off" spellcheck="false" placeholder="r... on the XRP Ledger" prop:value=move || wallet.get() on:input=move |ev| { set_wallet.set(event_target_value(&ev)); set_wallet_err.set(String::new()); } aria-invalid=move || (!wallet_err.get().is_empty()).to_string() aria-describedby="p-wallet-err" />
                <p class="field-error" id="p-wallet-err">{move || wallet_err.get()}</p>
                <fieldset class="cats" aria-describedby="a-cats-err">
                    <legend>"How you qualify"</legend>
                    {CATEGORIES.iter().enumerate().map(|(i, cat)| {
                        let text = cat.2;
                        view! {
                            <label class="check"><input type="checkbox" prop:checked=move || cats.get()[i] on:change=move |ev| { let on = event_target_checked(&ev); set_cats.update(|c| c[i] = on); set_cats_err.set(String::new()); } />{text}</label>
                        }
                    }).collect_view()}
                </fieldset>
                <p class="field-error" id="a-cats-err">{move || cats_err.get()}</p>
                <div class="row" style="margin-top:8px;">
                    <button class="btn" type="button" disabled=move || busy() || loading.get() on:click=move |_| save_details(false)>{move || if saving.get() { "Saving..." } else { "Save details" }}</button>
                </div>
                <p class="toast" role="status" aria-live="polite">{move || save_msg.get()}</p>

                <h3 class="account-sub">"Your documents"</h3>
                <label for="p-files">"Proof documents (PDF, JPG, or PNG)"</label>
                <input id="p-files" type="file" multiple accept=".pdf,.jpg,.jpeg,.png,application/pdf,image/jpeg,image/png" disabled=move || busy() on:change=on_files_chosen />
                <p class="note">"Each file must be 10 MB or smaller. Files are saved to your account, so you can add more on another visit."</p>
                <Show when=move || uploading.get()>
                    <p class="toast" role="status">"Uploading..."</p>
                </Show>
                <ul class="upload-results" aria-live="polite">
                    {move || upload_results.get().into_iter().map(|r| {
                        let class = if r.ok { "upload-ok" } else { "upload-bad" };
                        view! { <li class=class><span class="fname">{r.name}</span>" — "{r.message}</li> }
                    }).collect_view()}
                </ul>

                <h4 class="account-sub">"Files you have uploaded"</h4>
                <Show when=move || loading.get()>
                    <p class="note" role="status">"Loading your files..."</p>
                </Show>
                <Show when=move || !files_error.get().is_empty()>
                    <p class="field-error" role="alert">{move || files_error.get()}</p>
                    <button class="btn" type="button" disabled=move || loading.get() on:click=move |_| load_account(token.get_untracked(), true)>"Try again"</button>
                </Show>
                <Show when=move || files_loaded.get() && files.get().is_empty() && files_error.get().is_empty()>
                    <p class="note empty-state">"No documents uploaded yet. Choose a PDF, JPG, or PNG above to add your first proof document."</p>
                </Show>
                <ul class="file-list">
                    {move || files.get().into_iter().map(|f| {
                        let id = f.id.clone();
                        let fname = f.name.clone();
                        let id_for_busy = StoredValue::new(f.id.clone());
                        let mut meta = Vec::new();
                        if let Some(size) = f.size { meta.push(format_size(size)); }
                        if !f.uploaded_at.is_empty() { meta.push(format!("Uploaded {}", format_date(&f.uploaded_at))); }
                        if submitted.get() { meta.push(if f.submitted { "Submitted".to_string() } else { "Not submitted yet".to_string() }); }
                        let meta = meta.join(" · ");
                        let can_open = !f.id.is_empty();
                        view! {
                            <li class="file-row">
                                <div class="file-info">
                                    <span class="fname">{f.name}</span>
                                    <span class="file-meta">{meta}</span>
                                </div>
                                <Show when=move || can_open>
                                    <button class="btn" type="button" disabled=move || busy() aria-label=format!("Open {}", fname) on:click={
                                        let id = id.clone();
                                        let fname = fname.clone();
                                        move |_| open_file(id.clone(), fname.clone())
                                    }>{move || if opening.get() == id_for_busy.get_value() { "Opening..." } else { "Open" }}</button>
                                </Show>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                <p class="toast" role="status" aria-live="polite">{move || file_msg.get()}</p>

                <div class="row" style="margin-top:16px;">
                    <button class="btn" type="button" disabled=move || busy() || loading.get() || submit_done() on:click=submit_review>
                        {move || if submit_done() { "Submitted" } else if submitting.get() { "Submitting..." } else { "Submit for Review" }}
                    </button>
                </div>
                <p class="toast" role="status" aria-live="polite">{move || submit_msg.get()}</p>
                <p class="note">"This sends your details and documents to the Company. Sending them does not authorize a wallet and does not accept a subscription."</p>
                </div>
            </Show>
            </div>
        </section>
    }
}

#[component]
fn App() -> impl IntoView {
    #[cfg(feature = "private-portal")]
    {
        let (portal_tick, set_portal_tick) = signal(0u32);
        let on_portal_hash = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            set_portal_tick.update(|n| *n = n.wrapping_add(1));
        });
        if let Some(window) = web_sys::window() {
            let _ = window.add_event_listener_with_callback(
                "hashchange",
                on_portal_hash.as_ref().unchecked_ref(),
            );
            let _ = window.add_event_listener_with_callback(
                "popstate",
                on_portal_hash.as_ref().unchecked_ref(),
            );
        }
        on_portal_hash.forget();
        return view! {
            {move || {
                let _ = portal_tick.get();
                if investor_portal::portal_route_active() {
                    view! { <investor_portal::PortalRoot /> }.into_any()
                } else {
                    public_or_ledger().into_any()
                }
            }}
        }
        .into_any();
    }
    #[cfg(not(feature = "private-portal"))]
    {
        public_or_ledger().into_any()
    }
}

fn public_or_ledger() -> impl IntoView {
    #[cfg(feature = "private-ledger")]
    {
        view! { <ledger::PrivateRoot /> }
    }
    #[cfg(not(feature = "private-ledger"))]
    {
        view! { <PublicSite /> }
    }
}

/// Public marketing site: Home, Documents, and Contact. Unchanged when the
/// private ledger feature is off.
#[component]
pub(crate) fn PublicSite() -> impl IntoView {
    let (page, set_page) = signal(page_from_hash());
    let ui = SessionUi::new();
    provide_context(ui);
    // Check a saved session with the worker, so the header falls back to Sign In when it has expired.
    if !saved_token().is_empty() {
        spawn_local(async move {
            if let Err(e) = api_files(&saved_token()).await {
                if e.is_auth() {
                    forget_token();
                    ui.signed_in.set(false);
                }
            }
        });
    }
    // Header requests that change the page: show the account area, or start the intake, on Home.
    Effect::new(move |prev: Option<(u32, u32)>| {
        let a = ui.account_request.get();
        let i = ui.intake_request.get();
        if let Some((pa, pi)) = prev {
            if a != pa || i != pi {
                set_page.set("home");
                push_page_hash("home");
            }
        }
        (a, i)
    });
    let on_location = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        set_page.set(page_from_hash());
    });
    if let Some(window) = web_sys::window() {
        let _ = window
            .add_event_listener_with_callback("hashchange", on_location.as_ref().unchecked_ref());
        let _ = window
            .add_event_listener_with_callback("popstate", on_location.as_ref().unchecked_ref());
    }
    // The app lives for the lifetime of the page, so keep the listener.
    on_location.forget();
    view! {
        <style>{CSS}</style>
        <SiteNav page=page set_page=set_page />
        <SignInPanel />
        <div class="wrap">
            <header class="site">
                <img class="logo" src="/sts-logo.png" width="150" height="150" alt="Supply Shock Treasury crest" />
                <div class="brand">
                    <h1>"SUPPLY SHOCK TREASURY, INC."</h1>
                    <p class="sub">"Florida For-Profit Corporation | Doc. No. P26000053379 | EIN 43-2801485 | DeFuniak Springs, FL."</p>
                </div>
            </header>


            <Show when=move || page.get() == "documents">
                <DocumentsPage />
            </Show>

            <Show when=move || page.get() == "contact">
                <ContactPage />
            </Show>

            <Show when=move || page.get() == "home">
            <p class="offer-min" role="note"><span class="offer-min-label">"MINIMUM SUBSCRIPTION"</span><span class="offer-min-badge">"5,000 RLUSD"</span></p>
            <section class="alert">
                <div class="tri"></div>
                <div>
                    <h2>"12-Month Hold"</h2>
                    <p>{HOLD_PERIOD_COPY}</p>
                </div>
            </section>

            <section class="card">
                <h2>"On-Chain Verification"</h2>
                <p class="verified">"Last verified: December 26, 2026"</p>
                <div class="net">"Network: XRP Ledger only"</div>
                <p>"These addresses are on the XRP Ledger. A payment on any other network cannot be recovered."</p>
                <div class="row"><strong>"Token Currency Code: "</strong><span class="mono">"SST"</span><span>"(Fixed Supply: 12,500,000 SST)"</span></div>
                <div>
                    <strong>"Official SST Issuer Account - XRP Ledger"</strong>
                    <div class="row">
                        <span class="mono">{ISSUER}</span>
                        <CopyButton value=ISSUER.to_string() label="Copy" />
                        <a class="btn" href=format!("https://xrpscan.com/account/{ISSUER}") target="_blank" rel="noopener noreferrer">"View on XRPScan"</a>
                    </div>
                </div>
                <p>"On-Chain Compliance Controls: RequireAuth and Allow Trust Line Clawback Enabled. Zero Public Exchange or DEX Pools."</p>
                <div>
                    <strong>"RLUSD Receivable - XRP Ledger only"</strong>
                    <div class="pay">
                        <div>
                            <div class="row"><span class="mono">{RLUSD}</span><CopyButton value=RLUSD.to_string() label="Copy" /></div>
                            <p class="qrcap">"Scan on the XRP Ledger only."</p>
                        </div>
                        <div class="qrbox">
                            <img src=RLUSD_QR alt="QR for the XRP Ledger RLUSD receivable" />
                        </div>
                    </div>
                </div>
                <p>"RLUSD must be the XRP Ledger RLUSD. RLUSD on any other network is not a payment."</p>
            </section>

            <section class="alert">
                <div class="tri"></div>
                <div>
                    <h2>"Where SST Can Be Sent"</h2>
                    <p>"Network is the XRP Ledger. SST cannot be transferred to just any wallet. RequireAuth is on. The Company can issue or transfer SST only to an XRP Ledger r-address it has reviewed and authorized. An exchange deposit address, a custodial account you do not control, a DEX address, or any wallet that has not been authorized cannot hold SST. Name that wallet in the eligibility section. If the Company later accepts you, it authorizes that wallet before any tokens are sent. Sending RLUSD on the XRP Ledger is an offer. It is not acceptance."</p>
                </div>
            </section>

                        <h2 class="section-title">"Use of Proceeds"</h2>
            <p class="note">"Targets if the full $5,000,000 is raised. Same dollars as the Private Placement Memorandum. Targets, not a budget lock. The Board may reallocate among these disclosed categories only."</p>
            <div class="grid">
                <article class="card tile"><h3>"Debt-Free Real Estate"</h3><div class="pct">"42.45%"</div><p>"$2,122,500. Florence, Alabama headquarters, income-producing residential and commercial property, and the DeFuniak Springs hub. Debt-free title."</p></article>
                <article class="card tile"><h3>"Commercial Loan Pool"</h3><div class="pct">"17.00%"</div><p>"$850,000. Self-funded commercial, business-purpose loans secured by digital assets, target initial loan-to-value 50% or less, 72-hour margin-call cure."</p></article>
                <article class="card tile"><h3>"Digital Asset Reserve"</h3><div class="pct">"18.25%"</div><p>"$912,500. Digital asset and crypto holdings reserve, held in offline cold storage."</p></article>
                <article class="card tile"><h3>"Lending-Portal Build and Audit"</h3><div class="pct">"8.00%"</div><p>"$400,000. Build and security audit of the Rust lending portal."</p></article>
                <article class="card tile"><h3>"Working Capital"</h3><div class="pct">"3.00%"</div><p>"$150,000. Counsel, CPA, and staff: outside counsel on retainer, a certified public accountant, and payroll and payroll taxes for employees."</p></article>
                <article class="card tile"><h3>"Validator and Node Stakes"</h3><div class="pct">"8.00%"</div><p>"$400,000. Allocated to buying and running the nodes: Cosmos ATOM, XDC, and Flare FLR."</p></article>
                <article class="card tile"><h3>"Hardware, Counsel, and Filings"</h3><div class="pct">"2.00%"</div><p>"$100,000. Enterprise hardware, securities counsel, Form D, Blue Sky, and closings."</p></article>
            </div>
            <div class="ops">
                <span class="chip">"Year 1 officer W-2  "<b>"$65,000 | 1.30%"</b></span>
            </div>

            <Portal />

            <footer class="disclaimer">
                <div class="xrow">
                    <a class="xlink" href="https://x.com/SupplyShockTR" target="_blank" rel="noopener noreferrer">
                        <svg class="xmark" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M18.244 2.25h3.308l-7.227 8.26 8.502 11.24H16.17l-4.714-6.231-5.401 6.231H2.744l7.727-8.835L1.254 2.25H8.08l4.253 5.622L18.244 2.25zm-1.161 17.52h1.833L7.084 4.126H5.117z"/></svg>
                        "@SupplyShockTR"
                    </a>
                </div>
                <p>"SEC Regulation D, Rule 506(c). SST tokens are restricted non-voting securities. They have not been registered under the Securities Act of 1933 or any state securities law. They are not common stock and do not convert into common stock. They are not listed on any public exchange or decentralized exchange. SST must be held for 12 months under Rule 144. This offering is made only to verified accredited investors. You may lose your entire investment. Funds may be spent as soon as a subscription is accepted. The SEC has not approved or disapproved this offering. Any representation to the contrary is a criminal offense."</p>
                <p>"Supply Shock Treasury, Inc. | P26000053379 | EIN 43-2801485 | DeFuniak Springs, Florida"</p>
                <EmployeeLoginLink />
            </footer>
            </Show>
        </div>
    }
}

/// Employee Login link for the site footer only (never the hamburger menu).
/// Compiled only with the default-off `private-portal` feature, so the default
/// production build contains no link and no portal strings.
#[component]
fn EmployeeLoginLink() -> impl IntoView {
    #[cfg(feature = "private-portal")]
    {
        view! { <p class="employee-login"><a href="#portal-admin">"Employee Login"</a></p> }.into_any()
    }
    #[cfg(not(feature = "private-portal"))]
    {
        ().into_any()
    }
}

/// Crawlers receive the semantic homepage in `index.html`. Leptos CSR appends
/// into `<body>`, so drop that static shell before the interactive app mounts.
fn remove_static_shell() {
    if let Some(shell) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("sst-static-shell"))
    {
        shell.remove();
    }
}

fn main() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Warn);
    remove_static_shell();
    mount_to_body(App);
}
