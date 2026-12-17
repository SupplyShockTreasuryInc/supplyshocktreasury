use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
const RLUSD: &str = "rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj";
const INTAKE: &str = "info@supplyshocktreasury.com";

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
.warn { border:1px solid var(--gold); background:rgba(197,160,89,.08); border-radius:6px; padding:12px 14px; margin:12px 0; color:var(--text); }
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
.toast { color:var(--gold); font-size:12.5px; min-height:1.2em; }
.badge { display:inline-block; margin:4px 0 12px; padding:6px 12px; border:1px solid var(--gold); border-radius:999px; color:var(--gold); letter-spacing:.12em; font-size:12px; text-transform:uppercase; }
.coming { margin:0; color:var(--muted); font-size:15px; line-height:1.5; }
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

fn encode(s: &str) -> String {
    js_sys::encode_uri_component(s).as_string().unwrap_or_default()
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

    let submit = move |_| {
        let name = val("p-name");
        let email = val("p-email");
        let state = val("p-state");
        let wallet = val("p-wallet");
        let mut paths = Vec::new();
        if income.get() { paths.push("Income over $200,000"); }
        if joint.get() { paths.push("Joint income over $300,000"); }
        if worth.get() { paths.push("Net worth over $1,000,000 excluding primary residence"); }
        if license.get() { paths.push("Series 7, 65, or 82 in good standing"); }
        if entity.get() { paths.push("Entity with $5,000,000 in assets, or all owners accredited"); }
        let body = format!(
            "Verification portal. This is not a subscription and not a completed verification.\n\nName: {name}\nEmail: {email}\nState: {state}\nXRPL wallet to authorize: {wallet}\nSelf-check categories: {}\n\nI will attach the safe-harbor proof for the category checked. I understand SST can be issued only to an XRPL wallet the Company authorizes under RequireAuth.",
            paths.join("; ")
        );
        let url = format!("mailto:{INTAKE}?subject={}&body={}", encode("SST Verification Proof"), encode(&body));
        if let Some(window) = web_sys::window() {
            let _ = window.location().set_href(&url);
        }
    };

    view! {
        <section class="card">
            <h2>"Verification Portal"</h2>
            <div class="badge">"Check, Then Submit Proof"</div>
            <div class="steps">
                <span class="step" class:on=move || step.get()==1>"1  Identify"</span>
                <span class="step" class:on=move || step.get()==2>"2  Qualify"</span>
                <span class="step" class:on=move || step.get()==3>"3  Submit Proof"</span>
            </div>
            <p>"This is not a login that verifies you. Step 2 is a self-check against Rule 501(a). Only the documents in Step 3 can be a 506(c) safe-harbor file. The offering is still in review. This does not buy SST."</p>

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
                <div class="result">
                    "You may meet a Rule 501(a) category. That is not verification. Attach the proof below. The Company decides."
                </div>
                <p>"Proof that matches what you checked:"</p>
                <ul class="clean">
                    <li>"Income: IRS forms for the two most recent years, plus a written statement that you expect to reach it this year."</li>
                    <li>"Net worth: asset statements and a liabilities statement or credit report, dated within three months."</li>
                    <li>"License: proof the Series 7, 65, or 82 is in good standing."</li>
                    <li>"Entity: asset evidence dated within three months, or verification for each owner."</li>
                    <li>"Or a letter dated within three months from a broker-dealer, SEC-registered adviser, licensed attorney, or CPA."</li>
                </ul>
                <label for="p-wallet">"XRPL wallet you control. Not an exchange. Not a DEX."</label>
                <input id="p-wallet" type="text" placeholder="r..." />
                <div class="row" style="margin-top:16px;">
                    <button class="btn" on:click=move |_| set_step.set(2)>"Back"</button>
                    <button class="btn" on:click=submit>"Email proof to the Company"</button>
                </div>
                <p class="note">"Do not put a Social Security number in the form. Attach the documents to the email. Sending this does not authorize a wallet and does not accept a subscription."</p>
            </Show>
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

            <section class="card">
                <h2>"On-Chain XRPL Verification"</h2>
                <div class="row"><strong>"Token Currency Code: "</strong><span class="mono">"SST"</span><span>"(Fixed Supply: 12,500,000 SST)"</span></div>
                <div>
                    <strong>"Official SST Issuer Account"</strong>
                    <div class="row">
                        <span class="mono">{ISSUER}</span>
                        <CopyButton value=ISSUER.to_string() label="Copy" />
                        <a class="btn" href=format!("https://xrpscan.com/account/{ISSUER}") target="_blank" rel="noopener noreferrer">"View on XRPScan"</a>
                    </div>
                </div>
                <p>"On-Chain Compliance Controls: RequireAuth and Allow Trust Line Clawback Enabled. Zero Public Exchange or DEX Pools."</p>
                <div>
                    <strong>"RLUSD Subscription Receivable Account"</strong>
                    <div class="row"><span class="mono">{RLUSD}</span><CopyButton value=RLUSD.to_string() label="Copy" /></div>
                </div>
            </section>

            <section class="card">
                <h2>"Where SST Can Be Sent"</h2>
                <div class="warn">"SST cannot be transferred to just any wallet. RequireAuth is on. The Company can issue or transfer SST only to an XRPL r-address it has reviewed and authorized. An exchange deposit address, a custodial account you do not control, a DEX address, or any wallet that has not been authorized cannot hold SST."</div>
                <p>"Name that wallet in the portal. If the Company later accepts you, it authorizes that wallet before any tokens are sent. Sending RLUSD is an offer. It is not acceptance."</p>
            </section>

            <h2 class="section-title">"Capital Architecture"</h2>
            <p class="note">"Targets if the full $5,000,000 is raised. Same dollars as the Private Placement Memorandum. Targets, not a budget lock. The Board may reallocate among these disclosed categories only."</p>
            <div class="grid">
                <article class="card tile"><h3>"Reserve and Collateral"</h3><div class="pct">"18.25%"</div><p>"$912,500. U.S. Treasuries, allocated physical gold, USD stablecoins, equities and ETFs, and cold-storage digital assets. Investment Company Act guardrail: under 40%, target 35% or less."</p></article>
                <article class="card tile"><h3>"Debt-Free Real Estate"</h3><div class="pct">"42.45%"</div><p>"$2,122,500. Unencumbered, income-producing residential, multi-family, and commercial properties in Florida and Alabama."</p></article>
                <article class="card tile"><h3>"Commercial Loans and Lending Portal"</h3><div class="pct">"17% + 8%"</div><p>"$850,000 loan pool. $400,000 to build and audit the Rust lending portal. Business-purpose loans only, digital-asset collateral, 50% LTV or less, 72-hour cure."</p></article>
                <article class="card tile"><h3>"Validator and Node Stakes"</h3><div class="pct">"8.00%"</div><p>"$400,000. Active validator and infrastructure node stakes, including Cosmos ATOM, XDC, and Flare FLR."</p></article>
            </div>
            <div class="ops">
                <span class="chip">"Working capital  "<b>"$150,000 | 3.00%"</b></span>
                <span class="chip">"Filings and hardware  "<b>"$100,000 | 2.00%"</b></span>
                <span class="chip">"Founder W-2, Year 1  "<b>"$65,000 | 1.30%"</b></span>
            </div>

            <Portal />

            <section class="card">
                <h2>"Private Placement Memorandum"</h2>
                <div class="badge">"In Review - Coming Shortly"</div>
                <p class="coming">"The confidential Private Placement Memorandum is under final review and is not available for request or download. Access will open only to verified accredited investors as defined in Rule 501(a), under Rule 506(c), when the review is complete."</p>
            </section>

            <footer class="disclaimer">
                <p>"SEC Regulation D, Rule 506(c). SST tokens are restricted non-voting securities. They have not been registered under the Securities Act of 1933 or any state securities law. They are not common stock and do not convert into common stock. They are not listed on any public exchange or decentralized exchange. This offering is made only to verified accredited investors. You may lose your entire investment. Funds may be spent as soon as a subscription is accepted. The SEC has not approved or disapproved this offering. Any representation to the contrary is a criminal offense."</p>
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
