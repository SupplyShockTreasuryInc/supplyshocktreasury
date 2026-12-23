use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;

const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
const RLUSD: &str = "rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj";
const INTAKE_WORKER: &str = "https://sst-intake.supplyshocktreas.workers.dev/";
const ELIGIBILITY_OPEN: bool = true;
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
        "portal" => "portal",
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
        "portal" => "#portal",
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
        "portal" => "Portal",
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
                <button class="menulink" class:on=move || page.get() == "portal" aria-current=move || (page.get() == "portal").then_some("page") on:click=move |_| go("portal")>"Portal"</button>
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
                        </button>
                    }
                })
                .collect_view()}
        </div>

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

/* Contact page */
.contact-email { display:inline-block; font-size:16px; }
.contact-sub { margin:22px 0 4px; color:var(--gold); letter-spacing:.04em; font-size:16px; }
textarea { width:100%; background:#08192c; color:var(--text); border:1px solid var(--line); border-radius:4px; padding:8px 10px; font-family:inherit; font-size:14px; resize:vertical; }

/* Documents page and view-only viewer */
.doc-change-notice { margin:6px 0 12px; padding:10px 14px; border:1px solid #f5d400; border-radius:6px; background:rgba(230,194,0,.12); color:#f5d400; font-weight:700; font-size:15px; letter-spacing:.02em; text-align:center; }
.elig.locked .elig-lock .doc-change-notice { max-width:720px; }
.doc-preview { display:flex; align-items:center; justify-content:center; gap:10px; flex-wrap:wrap; margin:6px 0 8px; padding:8px 14px; border:1px dashed var(--gold); border-radius:6px; color:var(--gold); font-size:15px; font-weight:700; letter-spacing:.02em; text-align:center; }
.preview-pill { display:inline-block; padding:3px 12px; border-radius:999px; background:var(--gold); color:#071426; font-size:12px; font-weight:700; letter-spacing:.16em; text-transform:uppercase; }
.elig.locked .elig-lock .doc-preview { max-width:720px; }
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

fn val(id: &str) -> String {
    let Some(window) = web_sys::window() else {
        return String::new();
    };
    let Some(doc) = window.document() else {
        return String::new();
    };
    doc.get_element_by_id(id)
        .and_then(|el| el.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|el| el.value())
        .unwrap_or_default()
}

/// Files chosen in the step 3 upload input.
fn chosen_files() -> Vec<web_sys::File> {
    let Some(window) = web_sys::window() else {
        return Vec::new();
    };
    let Some(doc) = window.document() else {
        return Vec::new();
    };
    let Some(list) = doc
        .get_element_by_id("p-files")
        .and_then(|el| el.dyn_into::<web_sys::HtmlInputElement>().ok())
        .and_then(|input| input.files())
    else {
        return Vec::new();
    };
    (0..list.length()).filter_map(|i| list.get(i)).collect()
}

/// Basic XRP Ledger classic address check: starts with r, 25 to 35 characters,
/// Base58 alphabet (no 0, O, I, or l).
fn looks_like_xrpl_address(s: &str) -> bool {
    const B58: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    s.starts_with('r') && (25..=35).contains(&s.len()) && s.chars().all(|c| B58.contains(c))
}

struct Intake {
    name: String,
    email: String,
    state: String,
    wallet: String,
    categories: String,
    files: Vec<web_sys::File>,
}

/// Posts the intake as multipart/form-data. Content-Type is not set by hand,
/// so the browser adds the multipart boundary itself.
async fn submit_intake(intake: Intake) -> Result<(), String> {
    let form = web_sys::FormData::new().map_err(|_| "Could not prepare the form.".to_string())?;
    let append = |key: &str, value: &str| {
        form.append_with_str(key, value)
            .map_err(|_| format!("Could not add {key}."))
    };
    append("name", &intake.name)?;
    append("email", &intake.email)?;
    append("state", &intake.state)?;
    append("wallet", &intake.wallet)?;
    append("categories", &intake.categories)?;
    for file in &intake.files {
        form.append_with_blob_and_filename("files", file, &file.name())
            .map_err(|_| format!("Could not attach {}.", file.name()))?;
    }

    let request = gloo_net::http::Request::post(INTAKE_WORKER)
        .body(form)
        .map_err(|_| "Could not prepare the request.".to_string())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Could not reach the intake service. Please try again.".to_string())?;
    if response.ok() {
        Ok(())
    } else {
        Err(format!(
            "The intake service refused the submission (HTTP {}).",
            response.status()
        ))
    }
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

#[component]
fn Portal() -> impl IntoView {
    let (step, set_step) = signal(1u8);
    let (income, set_income) = signal(false);
    let (joint, set_joint) = signal(false);
    let (worth, set_worth) = signal(false);
    let (license, set_license) = signal(false);
    let (entity, set_entity) = signal(false);
    let qualifies =
        move || income.get() || joint.get() || worth.get() || license.get() || entity.get();

    let (status, set_status) = signal(String::new());
    let (sending, set_sending) = signal(false);
    let (sent, set_sent) = signal(false);

    let submit = move |_| {
        // Hard stop while the section is locked, even if the cover is removed.
        if !ELIGIBILITY_OPEN || sending.get_untracked() || sent.get_untracked() {
            return;
        }
        let name = val("p-name").trim().to_string();
        let email = val("p-email").trim().to_string();
        let state = val("p-state").trim().to_string();
        let wallet = val("p-wallet").trim().to_string();

        if name.is_empty() || email.is_empty() || state.is_empty() {
            set_status.set(
                "Go back to step 1 and fill in your legal name, email, and state of residence."
                    .to_string(),
            );
            return;
        }
        if !email.contains('@') || !email.contains('.') {
            set_status.set("Go back to step 1 and enter a valid email address.".to_string());
            return;
        }
        if !looks_like_xrpl_address(&wallet) {
            set_status.set("Enter the XRP Ledger r-address you control.".to_string());
            return;
        }

        let files = chosen_files();
        if files.is_empty() {
            set_status.set("Attach at least one proof document.".to_string());
            return;
        }
        if files.len() > MAX_FILES {
            set_status.set(format!("Attach no more than {MAX_FILES} files."));
            return;
        }
        let total: f64 = files.iter().map(|f| f.size()).sum();
        if total > MAX_TOTAL_BYTES {
            set_status.set(
                "The attached files are too large together. Keep them under 25 MB.".to_string(),
            );
            return;
        }

        let mut paths = Vec::new();
        if income.get_untracked() {
            paths.push("Income over $200,000");
        }
        if joint.get_untracked() {
            paths.push("Joint income over $300,000");
        }
        if worth.get_untracked() {
            paths.push("Net worth over $1,000,000 excluding primary residence");
        }
        if license.get_untracked() {
            paths.push("Series 7, 65, or 82 in good standing");
        }
        if entity.get_untracked() {
            paths.push("Entity with $5,000,000 in assets, or all owners accredited");
        }

        let intake = Intake {
            name,
            email,
            state,
            wallet,
            categories: paths.join("; "),
            files,
        };
        set_sending.set(true);
        set_status.set("Sending...".to_string());
        spawn_local(async move {
            match submit_intake(intake).await {
                Ok(()) => {
                    set_sent.set(true);
                    set_status.set("Received. Sending this does not verify you, authorize a wallet, or accept a subscription.".to_string());
                }
                Err(msg) => set_status.set(msg),
            }
            set_sending.set(false);
        });
    };

    view! {
        <section class="card elig" class:locked=!ELIGIBILITY_OPEN>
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
            <div class="steps">
                <span class="step" class:on=move || step.get()==1>"1  Identify"</span>
                <span class="step" class:on=move || step.get()==2>"2  Qualify"</span>
                <span class="step" class:on=move || step.get()==3>"3  Submit Proof"</span>
            </div>
            <p>"Step 3 sends your details and proof documents to the Company. This does not verify you, and it does not buy SST."</p>

            <Show when=move || step.get()==1>
                <div class="form-grid">
                    <div><label for="p-name">"Legal name"</label><input id="p-name" type="text" /></div>
                    <div><label for="p-email">"Email"</label><input id="p-email" type="email" /></div>
                    <div><label for="p-state">"State of residence"</label><input id="p-state" type="text" /></div>
                </div>
                <div class="row" style="margin-top:16px;"><button class="btn" on:click=move |_| set_step.set(2)>"Continue"</button></div>
            </Show>

            <Show when=move || step.get()==2>
                <p>"Check every category that applies. One is enough to continue. None of these is proof."</p>
                <label class="check"><input type="checkbox" on:change=move |ev| set_income.set(event_target_checked(&ev)) />"Individual income over $200,000 in each of the two most recent years, and I expect the same this year."</label>
                <label class="check"><input type="checkbox" on:change=move |ev| set_joint.set(event_target_checked(&ev)) />"Joint income with my spouse over $300,000 in each of the two most recent years, and we expect the same this year."</label>
                <label class="check"><input type="checkbox" on:change=move |ev| set_worth.set(event_target_checked(&ev)) />"Net worth over $1,000,000, alone or with my spouse, not counting my primary residence."</label>
                <label class="check"><input type="checkbox" on:change=move |ev| set_license.set(event_target_checked(&ev)) />"I hold a Series 7, Series 65, or Series 82 license in good standing."</label>
                <label class="check"><input type="checkbox" on:change=move |ev| set_entity.set(event_target_checked(&ev)) />"I am signing for an entity with at least $5,000,000 in assets that was not formed to buy these tokens, or every equity owner is accredited."</label>
                <div class="row">
                    <button class="btn" on:click=move |_| set_step.set(1)>"Back"</button>
                    <button class="btn" on:click=move |_| { if qualifies() { set_step.set(3); } }>"See if I can continue"</button>
                </div>
                <Show when=move || !qualifies()>
                    <p class="note">"Check a category to continue. If none applies, this offering is not open to you."</p>
                </Show>
            </Show>

            <Show when=move || step.get()==3>
                <div class="result">"You may meet a Rule 501(a) category. That is not verification. Attach the matching proof below. The memorandum is still not available from this page."</div>
                <p>"Send IRS forms, statements dated within three months, license proof, entity evidence, or a third-party letter. Do not put a Social Security number in the form."</p>
                <label for="p-wallet">"XRP Ledger wallet you control (r-address). Not an exchange. Not a DEX."</label>
                <input id="p-wallet" type="text" placeholder="r... on the XRP Ledger" />
                <label for="p-files">"Proof documents (PDF, JPG, or PNG)"</label>
                <input id="p-files" type="file" multiple accept=".pdf,.jpg,.jpeg,.png,application/pdf,image/jpeg,image/png" />
                <div class="row" style="margin-top:16px;">
                    <button class="btn" on:click=move |_| set_step.set(2)>"Back"</button>
                    <button class="btn" disabled=move || sending.get() || sent.get() on:click=submit>
                        {move || if sent.get() { "Submitted" } else if sending.get() { "Sending..." } else { "Submit accredited investor file" }}
                    </button>
                </div>
                <p class="toast" role="status">{move || status.get()}</p>
                <p class="note">"This sends your details and documents to the Company. Sending them does not authorize a wallet and does not accept a subscription."</p>
            </Show>
            </div>
        </section>
    }
}


const PORTAL_WORKER: &str = "https://sst-intake.supplyshocktreas.workers.dev";

#[component]
fn InvestorPortal() -> impl IntoView {
    let (email, set_email) = signal(String::new());
    let (password, set_password) = signal(String::new());
    let (token, set_token) = signal(String::new());
    let (status, set_status) = signal(String::new());
    let (files, set_files) = signal(Vec::<String>::new());
    let (busy, set_busy) = signal(false);
    let (mode, set_mode) = signal("login".to_string());
    let (categories, set_categories) = signal(String::new());

    Effect::new(move |_| {
        if let Some(w) = web_sys::window() {
            if let Ok(Some(s)) = w.local_storage() {
                if let Ok(Some(t)) = s.get_item("sst_token") {
                    set_token.set(t);
                }
            }
        }
    });

    let save_token = move |t: String| {
        set_token.set(t.clone());
        if let Some(w) = web_sys::window() {
            if let Ok(Some(s)) = w.local_storage() {
                let _ = s.set_item("sst_token", &t);
            }
        }
    };

    let clear_token = move || {
        set_token.set(String::new());
        if let Some(w) = web_sys::window() {
            if let Ok(Some(s)) = w.local_storage() {
                let _ = s.remove_item("sst_token");
            }
        }
    };

    let do_auth = move |endpoint: &str| {
        let em = email.get().trim().to_string();
        let pw = password.get();
        if em.is_empty() || pw.len() < 8 {
            set_status.set("Email and password (8+ characters) required.".to_string());
            return;
        }
        set_busy.set(true);
        set_status.set("Working...".to_string());
        let ep = endpoint.to_string();
        spawn_local(async move {
            let body = format!(r#"{{"email":"{}","password":"{}"}}"#, em, pw);
            let req = gloo_net::http::Request::post(&format!("{PORTAL_WORKER}/{ep}"))
                .header("Content-Type", "application/json")
                .body(body);
            match req {
                Ok(r) => match r.send().await {
                    Ok(resp) => {
                        if resp.ok() {
                            if let Ok(txt) = resp.text().await {
                                if let Some(start) = txt.find("\"token\":\"") {
                                    let rest = &txt[start + 9..];
                                    if let Some(end) = rest.find('"') {
                                        save_token(rest[..end].to_string());
                                        set_status.set("Logged in.".to_string());
                                    }
                                } else {
                                    set_status.set("Account created. Log in now.".to_string());
                                    set_mode.set("login".to_string());
                                }
                            }
                        } else {
                            set_status.set("Failed. Check email/password.".to_string());
                        }
                    }
                    Err(_) => set_status.set("Network error.".to_string()),
                },
                Err(_) => set_status.set("Request failed.".to_string()),
            }
            set_busy.set(false);
        });
    };

    let load_files = move || {
        let t = token.get();
        if t.is_empty() { return; }
        spawn_local(async move {
            let req = gloo_net::http::Request::get(&format!("{PORTAL_WORKER}/files"))
                .header("Authorization", &format!("Bearer {t}"));
            if let Ok(resp) = req.send().await {
                if resp.ok() {
                    if let Ok(txt) = resp.text().await {
                        let mut names = Vec::new();
                        let mut rest = txt.as_str();
                        while let Some(pos) = rest.find("\"name\":\"") {
                            let after = &rest[pos + 8..];
                            if let Some(end) = after.find('"') {
                                names.push(after[..end].to_string());
                                rest = &after[end..];
                            } else { break; }
                        }
                        set_files.set(names);
                    }
                }
            }
        });
    };

    let upload = move |ev: web_sys::Event| {
        let t = token.get();
        if t.is_empty() { return; }
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let Some(list) = input.files() else { return; };
        if list.length() == 0 { return; }
        set_busy.set(true);
        set_status.set("Uploading...".to_string());
        let t = t.clone();
        spawn_local(async move {
            for i in 0..list.length() {
                if let Some(file) = list.get(i) {
                    if let Ok(form) = web_sys::FormData::new() {
                        let _ = form.append_with_blob("file", &file);
                        let req = gloo_net::http::Request::post(&format!("{PORTAL_WORKER}/upload"))
                            .header("Authorization", &format!("Bearer {t}"))
                            .body(form);
                        if let Ok(r) = req { let _ = r.send().await; }
                    }
                }
            }
            set_status.set("Upload done.".to_string());
            set_busy.set(false);
            load_files();
        });
    };

    let submit_review = move |_| {
        let t = token.get();
        if t.is_empty() { return; }
        let cats = categories.get();
        set_busy.set(true);
        set_status.set("Submitting...".to_string());
        spawn_local(async move {
            let body = format!(r#"{{"categories":"{}"}}"#, cats);
            let req = gloo_net::http::Request::post(&format!("{PORTAL_WORKER}/submit"))
                .header("Content-Type", "application/json")
                .header("Authorization", &format!("Bearer {t}"))
                .body(body);
            if let Ok(r) = req {
                if let Ok(resp) = r.send().await {
                    set_status.set(if resp.ok() { "Submitted for review.".to_string() } else { "Submit failed.".to_string() });
                }
            }
            set_busy.set(false);
        });
    };

    view! {
        <section class="card">
            <h2>"Investor Portal"</h2>
            <p>"Create a password, upload documents over time, then submit for review when ready. Files go to the Company. This does not verify you or buy SST."</p>

            <Show when=move || token.get().is_empty()>
                <div class="row" style="margin:12px 0;">
                    <button class="btn" on:click=move |_| set_mode.set("login".to_string())>"Log in"</button>
                    <button class="btn" on:click=move |_| set_mode.set("register".to_string())>"Create password"</button>
                </div>
                <label>"Email"</label>
                <input type="email" prop:value=move || email.get() on:input=move |ev| set_email.set(event_target_value(&ev)) />
                <label>"Password (you choose, 8+ characters)"</label>
                <input type="password" prop:value=move || password.get() on:input=move |ev| set_password.set(event_target_value(&ev)) />
                <div class="row" style="margin-top:14px;">
                    <button class="btn" disabled=move || busy.get() on:click=move |_| {
                        if mode.get() == "register" { do_auth("register"); } else { do_auth("login"); }
                    }>
                        {move || if busy.get() { "Please wait..." } else if mode.get() == "register" { "Create account" } else { "Log in" }}
                    </button>
                </div>
            </Show>

            <Show when=move || !token.get().is_empty()>
                <p>"Logged in. Add the category you claim and upload supporting documents (tax returns, statements, licenses, entity docs, third-party letter, etc.)."</p>
                <label>"Categories"</label>
                <input type="text" prop:value=move || categories.get() on:input=move |ev| set_categories.set(event_target_value(&ev)) />
                <label style="margin-top:12px;">"Upload documents"</label>
                <input type="file" multiple accept=".pdf,.jpg,.jpeg,.png" on:change=upload />
                <div class="row" style="margin-top:12px;">
                    <button class="btn" on:click=move |_| load_files()>"Refresh files"</button>
                    <button class="btn" disabled=move || busy.get() on:click=submit_review>"Submit for review"</button>
                    <button class="btn" on:click=move |_| clear_token()>"Log out"</button>
                </div>
                <h3>"Your files"</h3>
                <ul>
                    {move || files.get().into_iter().map(|n| view! { <li class="mono">{n}</li> }).collect_view()}
                </ul>
            </Show>

            <p class="toast" role="status">{move || status.get()}</p>
            <p class="note">"Uploading does not verify accredited status and does not purchase SST. The Company reviews the documents."</p>
        </section>
    }
}

#[component]
fn App() -> impl IntoView {
    let (page, set_page) = signal(page_from_hash());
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

            <Show when=move || page.get() == "portal">
                <InvestorPortal />
            </Show>

            <Show when=move || page.get() == "home">
            <section class="alert">
                <div class="tri"></div>
                <div>
                    <h2>"12-Month Hold"</h2>
                    <p>"SST is a restricted security. It must be held for 12 months from the date the Company accepts the subscription, under Rule 144. The year is the floor. After that, a transfer still needs the Company right of first refusal, a transfer joinder, and an authorized XRP Ledger wallet. RequireAuth is on. A random wallet cannot hold SST."</p>
                </div>
            </section>

            <section class="card">
                <h2>"On-Chain Verification"</h2>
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
            </footer>
            </Show>
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Warn);
    mount_to_body(App);
}
