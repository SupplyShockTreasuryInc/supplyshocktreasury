use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;

const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
const RLUSD: &str = "rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj";
const INTAKE_WORKER: &str = "https://sst-intake.supplyshocktreas.workers.dev/";
const ELIGIBILITY_OPEN: bool = false;
const MAX_FILES: usize = 10;
const MAX_TOTAL_BYTES: f64 = 25.0 * 1024.0 * 1024.0;
// ---------------------------------------------------------------------------
// Documents page: watermarked, view-only PDF.js viewer with a data-driven catalog.
// ---------------------------------------------------------------------------

/// Opens the Documents page and its view-only viewer. Independent of the
/// eligibility lock: Jonny asked for the watermarked PPM preview on the
/// Documents page while the Home eligibility form stays locked.
const DOCUMENTS_OPEN: bool = true;

/// PDF.js helper, served from public/ppm-viewer.js. Injected only when unlocked.
const VIEWER_HELPER_JS: &str = "/ppm-viewer.js?v=2";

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
        pdf_path: Some("/documents/officer-biography.pdf"),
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

/// Top navigation bar with a hamburger (burger) menu: Home, Documents, Contact.
/// The menu toggles open and closed, and closes when a link is clicked.
#[component]
fn SiteNav(page: ReadSignal<&'static str>, set_page: WriteSignal<&'static str>) -> impl IntoView {
    let (menu_open, set_menu_open) = signal(false);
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
            </div>
        </nav>
    }
}

/// Contact page: direct email link plus a simple subject/message form that opens
/// the visitor's email app with a prepared message to the Company.
#[component]
fn ContactPage() -> impl IntoView {
    let (subject, set_subject) = signal(String::new());
    let (message, set_message) = signal(String::new());
    let mailto = move || {
        let subject = subject.get();
        let message = message.get();
        let mut href = format!("mailto:{CONTACT_EMAIL}");
        let mut params = Vec::new();
        if !subject.trim().is_empty() {
            params.push(format!(
                "subject={}",
                String::from(js_sys::encode_uri_component(subject.trim()))
            ));
        }
        if !message.trim().is_empty() {
            params.push(format!(
                "body={}",
                String::from(js_sys::encode_uri_component(message.trim()))
            ));
        }
        if !params.is_empty() {
            href.push('?');
            href.push_str(&params.join("&"))
        }
        href
    };

    view! {
        <section class="card contact-page">
            <h2>"Contact"</h2>
            <p>"Email Supply Shock Treasury, Inc. directly:"</p>
            <div class="row">
                <a class="mono contact-email" href=format!("mailto:{CONTACT_EMAIL}")>{CONTACT_EMAIL}</a>
                <CopyButton value=CONTACT_EMAIL.to_string() label="Copy" />
            </div>

            <h3 class="contact-sub">"Write a message"</h3>
            <label for="c-subject">"Subject"</label>
            <input id="c-subject" type="text" prop:value=move || subject.get() on:input=move |ev| set_subject.set(event_target_value(&ev)) />
            <label for="c-message">"Message"</label>
            <textarea id="c-message" rows="6" prop:value=move || message.get() on:input=move |ev| set_message.set(event_target_value(&ev))></textarea>
            <div class="row" style="margin-top:14px;">
                <a class="btn" href=mailto>"Open in email app"</a>
            </div>
            <p class="note">"This opens your own email app with the message addressed to the Company. Nothing is sent from this page. Do not include a Social Security number or bank details in email."</p>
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
            Closure::<dyn FnMut(web_sys::Ev