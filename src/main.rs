use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
const RLUSD: &str = "rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj";
const INTAKE_WORKER: &str = "https://sst-intake.supplyshocktreas.workers.dev/";
const ELIGIBILITY_OPEN: bool = false;
const MAX_FILES: usize = 10;
const MAX_TOTAL_BYTES: f64 = 25.0 * 1024.0 * 1024.0;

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

@media (max-width:760px) {
  header.site { flex-direction:column; align-items:flex-start; }
  .logo { width:120px; height:120px; }
  .grid, .form-grid { grid-template-columns:1fr; }
  .brand h1 { font-size:22px; }
}
"#;

fn copy_text(value: String, flag: WriteSignal<String>) {
    spawn_local(async move {
        let ok = copy_to_clipboard(&value).await;
        flag.set(if ok { "Copied".to_string() } else { "Copy failed".to_string() });
    });
}

async fn copy_to_clipboard(text: &str) -> bool {
    let Some(window) = web_sys::window() else { return false };
    wasm_bindgen_futures::JsFuture::from(window.navigator().clipboard().write_text(text)).await.is_ok()
}

fn val(id: &str) -> String {
    let Some(window) = web_sys::window() else { return String::new() };
    let Some(doc) = window.document() else { return String::new() };
    doc.get_element_by_id(id)
        .and_then(|el| el.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|el| el.value())
        .unwrap_or_default()
}

/// Files chosen in the step 3 upload input.
fn chosen_files() -> Vec<web_sys::File> {
    let Some(window) = web_sys::window() else { return Vec::new() };
    let Some(doc) = window.document() else { return Vec::new() };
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
        Err(format!("The intake service refused the submission (HTTP {}).", response.status()))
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
    let qualifies = move || income.get() || joint.get() || worth.get() || license.get() || entity.get();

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
            set_status.set("Go back to step 1 and fill in your legal name, email, and state of residence.".to_string());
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
            set_status.set("The attached files are too large together. Keep them under 25 MB.".to_string());
            return;
        }

        let mut paths = Vec::new();
        if income.get_untracked() { paths.push("Income over $200,000"); }
        if joint.get_untracked() { paths.push("Joint income over $300,000"); }
        if worth.get_untracked() { paths.push("Net worth over $1,000,000 excluding primary residence"); }
        if license.get_untracked() { paths.push("Series 7, 65, or 82 in good standing"); }
        if entity.get_untracked() { paths.push("Entity with $5,000,000 in assets, or all owners accredited"); }

        let intake = Intake { name, email, state, wallet, categories: paths.join("; "), files };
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
                <div class="badge">"PPM In Review - Not Available"</div>
                <p class="coming">"The Private Placement Memorandum is under final review. It is not on this site, and it is not available for request or download. This section is only the eligibility check. The memorandum goes out later, and only to someone the Company has verified under Rule 501(a) for a Rule 506(c) offering."</p>
            </div>

            <div class="elig-body" inert=(!ELIGIBILITY_OPEN).then_some("") aria-hidden=(!ELIGIBILITY_OPEN).to_string()>
            <Show when=move || ELIGIBILITY_OPEN>
                <h2>"Eligibility"</h2>
                <div class="badge">"PPM In Review - Not Available"</div>
                <p class="coming">"The Private Placement Memorandum is under final review. It is not on this site, and it is not available for request or download. This section is only the eligibility check. The memorandum goes out later, and only to someone the Company has verified under Rule 501(a) for a Rule 506(c) offering."</p>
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

#[component]
fn App() -> impl IntoView {
    view! {
        <style>{CSS}</style>
        <div class="wrap">
            <header class="site">
                <img class="logo" src="/sts-logo.png" width="150" height="150" alt="Supply Shock Treasury crest" />
                <div class="brand">
                    <h1>"SUPPLY SHOCK TREASURY, INC."</h1>
                    <p class="sub">"Florida For-Profit Corporation | Doc. No. P26000053379 | EIN 43-2801485 | DeFuniak Springs, FL."</p>
                </div>
            </header>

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
                <article class="card tile"><h3>"Loan Pool"</h3><div class="pct">"20.00%"</div><p>"$1,000,000. Self-funded over-collateralized loans, capped at 10% APR, digital-asset collateral, 50% LTV or less, 72-hour cure."</p></article>
                <article class="card tile"><h3>"Digital Asset Reserve"</h3><div class="pct">"18.25%"</div><p>"$912,500. Digital asset and crypto holdings reserve, held in offline cold storage."</p></article>
                <article class="card tile"><h3>"Rust Lending Portal"</h3><div class="pct">"8.00%"</div><p>"$400,000. Build and security audit of the Rust lending portal, multi-oracle risk engine, and audit."</p></article>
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
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Warn);
    mount_to_body(App);
}
