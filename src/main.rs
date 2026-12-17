use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
const RLUSD: &str = "rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj";
const INTAKE: &str = "info@supplyshocktreasury.com";

const CSS: &str = r#"
:root {
  --navy: #071426;
  --card: #0c1f3a;
  --gold: #c5a059;
  --text: #f4f1ea;
  --muted: #b7c0cc;
  --line: rgba(197, 160, 89, 0.35);
}
* { box-sizing: border-box; }
html, body {
  margin: 0;
  background: var(--navy);
  color: var(--text);
  font-family: "Times New Roman", Times, serif;
}
a { color: var(--gold); text-decoration: none; }
a:hover { text-decoration: underline; }
.wrap { max-width: 1080px; margin: 0 auto; padding: 28px 20px 64px; }
header.site {
  display: flex; gap: 22px; align-items: center;
  border-bottom: 1px solid var(--line);
  padding-bottom: 22px; margin-bottom: 28px;
}
.logo {
  width: 150px; height: 150px; object-fit: cover;
  border: 2px solid var(--gold); background: var(--navy); flex: 0 0 150px;
}
.brand h1 {
  margin: 0 0 6px; font-size: 28px; letter-spacing: 0.08em;
  font-weight: 700; color: var(--gold);
}
.brand .sub { margin: 0; color: var(--muted); font-size: 15px; line-height: 1.45; }
.card {
  background: var(--card); border: 1px solid var(--line);
  border-radius: 6px; padding: 18px 20px; margin: 16px 0;
}
.card h2, .card h3 {
  margin: 0 0 10px; color: var(--gold); letter-spacing: 0.04em; font-size: 18px;
}
.section-title {
  margin: 22px 0 4px; color: var(--gold); letter-spacing: 0.04em; font-size: 18px;
}
.row { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin: 8px 0; }
.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 13.5px; background: #08192c; border: 1px solid var(--line);
  padding: 8px 10px; border-radius: 4px; word-break: break-all; color: var(--text);
}
button.copy, a.btn, button.btn {
  appearance: none; border: 1px solid var(--gold); background: transparent;
  color: var(--gold); font-family: inherit; font-size: 13px;
  letter-spacing: 0.04em; padding: 8px 12px; border-radius: 4px; cursor: pointer;
}
button.copy:hover, a.btn:hover, button.btn:hover { background: rgba(197, 160, 89, 0.12); text-decoration: none; }
.grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px; }
.tile h3 { font-size: 16px; }
.pct { color: var(--gold); font-weight: 700; font-size: 20px; margin-bottom: 6px; }
.tile p, .note, .card p { margin: 6px 0 0; color: var(--muted); font-size: 14.5px; line-height: 1.45; }
.ops { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 12px; }
.chip {
  border: 1px solid var(--line); border-radius: 4px; padding: 8px 12px;
  color: var(--muted); font-size: 13.5px;
}
.chip b { color: var(--gold); font-weight: 700; }
.warn {
  border: 1px solid var(--gold); background: rgba(197, 160, 89, 0.08);
  border-radius: 6px; padding: 12px 14px; margin: 12px 0; color: var(--text);
}
ul.clean { margin: 8px 0 0; padding-left: 18px; color: var(--muted); }
ul.clean li { margin: 6px 0; }
label { display: block; margin: 12px 0 4px; color: var(--gold); font-size: 13px; letter-spacing: 0.04em; }
input, select {
  width: 100%; background: #08192c; color: var(--text);
  border: 1px solid var(--line); border-radius: 4px; padding: 8px 10px;
  font-family: inherit; font-size: 14px;
}
.form-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 0 14px; }
.disclaimer {
  margin-top: 28px; border-top: 1px solid var(--line);
  padding-top: 16px; color: var(--muted); font-size: 12.5px; line-height: 1.5;
}
.toast { color: var(--gold); font-size: 12.5px; min-height: 1.2em; }
.badge {
  display: inline-block; margin: 4px 0 12px; padding: 6px 12px;
  border: 1px solid var(--gold); border-radius: 999px; color: var(--gold);
  letter-spacing: 0.12em; font-size: 12px; text-transform: uppercase;
}
.coming { margin: 0; color: var(--muted); font-size: 15px; line-height: 1.5; }
@media (max-width: 760px) {
  header.site { flex-direction: column; align-items: flex-start; }
  .logo { width: 120px; height: 120px; }
  .grid, .form-grid { grid-template-columns: 1fr; }
  .brand h1 { font-size: 22px; }
}
"#;

fn copy_text(value: String, flag: WriteSignal<String>) {
    spawn_local(async move {
        let ok = copy_to_clipboard(&value).await;
        flag.set(if ok { "Copied".to_string() } else { "Copy failed".to_string() });
    });
}

async fn copy_to_clipboard(text: &str) -> bool {
    let window = match web_sys::window() {
        Some(w) => w,
        None => return false,
    };
    let promise = window.navigator().clipboard().write_text(text);
    wasm_bindgen_futures::JsFuture::from(promise).await.is_ok()
}

fn val(id: &str) -> String {
    let Some(window) = web_sys::window() else { return String::new() };
    let Some(doc) = window.document() else { return String::new() };
    doc.get_element_by_id(id)
        .and_then(|el| el.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|el| el.value())
        .or_else(|| {
            doc.get_element_by_id(id)
                .and_then(|el| el.dyn_into::<web_sys::HtmlSelectElement>().ok())
                .map(|el| el.value())
        })
        .unwrap_or_default()
}

fn open_intake() {
    let name = val("in-name");
    let email = val("in-email");
    let state = val("in-state");
    let kind = val("in-kind");
    let method = val("in-method");
    let wallet = val("in-wallet");
    let body = format!(
        "Accredited investor verification intake. This is not a subscription.\n\nName: {name}\nEmail: {email}\nState of residence: {state}\nInvestor type: {kind}\nVerification method: {method}\nXRPL wallet to authorize: {wallet}\n\nI will attach the safe-harbor documents for the method selected. I understand SST can be issued only to an XRPL wallet the Company authorizes under RequireAuth, and that this email does not buy tokens."
    );
    let url = format!(
        "mailto:{INTAKE}?subject={}&body={}",
        js_sys_encode("Accredited Investor Verification - SST"),
        js_sys_encode(&body)
    );
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_href(&url);
    }
}

fn js_sys_encode(s: &str) -> String {
    js_sys::encode_uri_component(s).as_string().unwrap_or_default()
}

#[component]
fn CopyButton(value: String, label: &'static str) -> impl IntoView {
    let (status, set_status) = signal(String::new());
    let value_for_click = value.clone();
    view! {
        <button class="copy" on:click=move |_| copy_text(value_for_click.clone(), set_status)>
            {label}
        </button>
        <span class="toast">{move || status.get()}</span>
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
                    <p class="sub">
                        "Florida For-Profit Corporation | Doc. No. P26000053379 | EIN 43-2801485 | DeFuniak Springs, FL."
                    </p>
                </div>
            </header>

            <section class="card">
                <h2>"On-Chain XRPL Verification"</h2>
                <div class="row">
                    <strong>"Token Currency Code: "</strong>
                    <span class="mono">"SST"</span>
                    <span>"(Fixed Supply: 12,500,000 SST)"</span>
                </div>
                <div>
                    <strong>"Official SST Issuer Account"</strong>
                    <div class="row">
                        <span class="mono">{ISSUER}</span>
                        <CopyButton value=ISSUER.to_string() label="Copy" />
                        <a class="btn" href=format!("https://xrpscan.com/account/{ISSUER}") target="_blank" rel="noopener noreferrer">
                            "View on XRPScan"
                        </a>
                    </div>
                </div>
                <p>
                    "On-Chain Compliance Controls: RequireAuth and Allow Trust Line Clawback Enabled. Zero Public Exchange or DEX Pools."
                </p>
                <div>
                    <strong>"RLUSD Subscription Receivable Account"</strong>
                    <div class="row">
                        <span class="mono">{RLUSD}</span>
                        <CopyButton value=RLUSD.to_string() label="Copy" />
                    </div>
                </div>
            </section>

            <section class="card">
                <h2>"Where SST Can Be Sent"</h2>
                <div class="warn">
                    "SST cannot be transferred to just any wallet. RequireAuth is on. The Company can issue or transfer SST only to an XRPL r-address it has reviewed and authorized. An exchange deposit address, a custodial account you do not control, a DEX address, or any wallet that has not been authorized cannot hold SST."
                </div>
                <p>
                    "Submit the XRPL wallet you control in the intake below. If the Company accepts you, it authorizes that wallet before any tokens are sent. Sending RLUSD is an offer. It is not acceptance, and it does not put SST in a wallet."
                </p>
            </section>

            <h2 class="section-title">"Capital Architecture"</h2>
            <p class="note">
                "Targets if the full $5,000,000 is raised. Same dollars as the Private Placement Memorandum. Targets, not a budget lock. The Board may reallocate among these disclosed categories only."
            </p>
            <div class="grid">
                <article class="card tile">
                    <h3>"Reserve and Collateral"</h3>
                    <div class="pct">"18.25%"</div>
                    <p>"$912,500. U.S. Treasuries, allocated physical gold, USD stablecoins, equities and ETFs, and cold-storage digital assets. Investment Company Act guardrail: under 40%, target 35% or less."</p>
                </article>
                <article class="card tile">
                    <h3>"Debt-Free Real Estate"</h3>
                    <div class="pct">"42.45%"</div>
                    <p>"$2,122,500. Unencumbered, income-producing residential, multi-family, and commercial properties in Florida and Alabama."</p>
                </article>
                <article class="card tile">
                    <h3>"Commercial Loans and Lending Portal"</h3>
                    <div class="pct">"17% + 8%"</div>
                    <p>"$850,000 loan pool. $400,000 to build and audit the Rust lending portal. Business-purpose loans only, digital-asset collateral, 50% LTV or less, 72-hour cure."</p>
                </article>
                <article class="card tile">
                    <h3>"Validator and Node Stakes"</h3>
                    <div class="pct">"8.00%"</div>
                    <p>"$400,000. Active validator and infrastructure node stakes, including Cosmos ATOM, XDC, and Flare FLR."</p>
                </article>
            </div>
            <div class="ops">
                <span class="chip">"Working capital  "<b>"$150,000 | 3.00%"</b></span>
                <span class="chip">"Filings and hardware  "<b>"$100,000 | 2.00%"</b></span>
                <span class="chip">"Founder W-2, Year 1  "<b>"$65,000 | 1.30%"</b></span>
            </div>

            <section class="card">
                <h2>"Accredited Investor Verification Intake"</h2>
                <div class="badge">"Documents Only - Not a Subscription"</div>
                <p>
                    "Rule 506(c) requires the Company to verify accredited-investor status under Rule 501(a) before it can accept a subscription. This intake collects that file. It does not sell a token, and it does not open the offering. The Private Placement Memorandum is still in review."
                </p>
                <p>"Send one of these. A checkbox is not enough."</p>
                <ul class="clean">
                    <li>"Income. IRS forms for the two most recent years (Form W-2, Form 1099, Schedule K-1, or Form 1040) showing income over the Rule 501(a) threshold, plus a written statement that you reasonably expect to reach it this year."</li>
                    <li>"Net worth. Bank, brokerage, or other asset statements, and a liabilities statement or consumer credit report, dated within the prior three months, plus a written statement of liabilities."</li>
                    <li>"Third party. A written confirmation, dated within the prior three months, from a registered broker-dealer, an SEC-registered investment adviser, a licensed attorney, or a certified public accountant, that you meet a Rule 501(a) category."</li>
                    <li>"Entity. Evidence dated within three months that the entity has at least $5,000,000 in assets and was not formed to buy these tokens; or verification for each equity owner; or the same third-party letter for the entity."</li>
                </ul>
                <p>"Do not put a Social Security number in the form. Attach the documents to the email this button opens. Send them only to "{INTAKE}"."</p>
                <div class="form-grid">
                    <div>
                        <label for="in-name">"Legal name"</label>
                        <input id="in-name" type="text" autocomplete="name" />
                    </div>
                    <div>
                        <label for="in-email">"Email"</label>
                        <input id="in-email" type="email" autocomplete="email" />
                    </div>
                    <div>
                        <label for="in-state">"State of residence"</label>
                        <input id="in-state" type="text" />
                    </div>
                    <div>
                        <label for="in-kind">"Investor type"</label>
                        <select id="in-kind">
                            <option value="Individual">"Individual"</option>
                            <option value="Joint">"Joint"</option>
                            <option value="Entity">"Entity"</option>
                            <option value="Trust">"Trust"</option>
                        </select>
                    </div>
                    <div>
                        <label for="in-method">"Verification method"</label>
                        <select id="in-method">
                            <option value="Income - two years of IRS forms">"Income - two years of IRS forms"</option>
                            <option value="Net worth - statements within 3 months">"Net worth - statements within 3 months"</option>
                            <option value="Third-party letter">"Third-party letter"</option>
                            <option value="Entity - assets or owners">"Entity - assets or owners"</option>
                        </select>
                    </div>
                    <div>
                        <label for="in-wallet">"XRPL wallet you control (r-address)"</label>
                        <input id="in-wallet" type="text" placeholder="r..." />
                    </div>
                </div>
                <div class="row" style="margin-top:16px;">
                    <button class="btn" on:click=move |_| open_intake()>
                        "Email verification file"
                    </button>
                </div>
                <p class="note">
                    "Submitting this does not make you an investor. The Company reviews the documents, and if they meet a safe harbor, it may later authorize the wallet you named. No wallet is authorized by this form."
                </p>
            </section>

            <section class="card">
                <h2>"Private Placement Memorandum"</h2>
                <div class="badge">"In Review - Coming Shortly"</div>
                <p class="coming">
                    "The confidential Private Placement Memorandum is under final review and is not available for request or download. Access will open only to verified accredited investors as defined in Rule 501(a), under Rule 506(c), when the review is complete."
                </p>
            </section>

            <footer class="disclaimer">
                <p>
                    "SEC Regulation D, Rule 506(c). SST tokens are restricted non-voting securities. They have not been registered under the Securities Act of 1933 or any state securities law. They are not common stock and do not convert into common stock. They are not listed on any public exchange or decentralized exchange. This offering is made only to verified accredited investors. You may lose your entire investment. Funds may be spent as soon as a subscription is accepted. The SEC has not approved or disapproved this offering. Any representation to the contrary is a criminal offense."
                </p>
                <p>
                    "Supply Shock Treasury, Inc. | P26000053379 | EIN 43-2801485 | DeFuniak Springs, Florida"
                </p>
            </footer>
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Warn);
    mount_to_body(App);
}
