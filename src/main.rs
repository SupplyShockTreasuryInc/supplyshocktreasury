use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
const RLUSD: &str = "rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj";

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
.card h2, .card h3, .section-title {
  margin: 0 0 10px; color: var(--gold); letter-spacing: 0.04em; font-size: 18px;
}
.row { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin: 8px 0; }
.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 13.5px; background: #08192c; border: 1px solid var(--line);
  padding: 8px 10px; border-radius: 4px; word-break: break-all; color: var(--text);
}
button.copy, a.btn {
  appearance: none; border: 1px solid var(--gold); background: transparent;
  color: var(--gold); font-family: inherit; font-size: 13px;
  letter-spacing: 0.04em; padding: 8px 12px; border-radius: 4px; cursor: pointer;
}
button.copy:hover, a.btn:hover { background: rgba(197, 160, 89, 0.12); text-decoration: none; }
.pillars { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px; }
.pillar h3 { font-size: 16px; }
.pillar .pct { color: var(--gold); font-weight: 700; margin-bottom: 6px; }
.pillar p { margin: 6px 0 0; color: var(--muted); font-size: 14.5px; line-height: 1.45; }
.disclaimer {
  margin-top: 28px; border-top: 1px solid var(--line);
  padding-top: 16px; color: var(--muted); font-size: 12.5px; line-height: 1.5;
}
.toast { color: var(--gold); font-size: 12.5px; min-height: 1.2em; }
.badge {
  display: inline-block;
  margin: 4px 0 12px;
  padding: 6px 12px;
  border: 1px solid var(--gold);
  border-radius: 999px;
  color: var(--gold);
  letter-spacing: 0.12em;
  font-size: 12px;
  text-transform: uppercase;
}
.coming { margin: 0; color: var(--muted); font-size: 15px; line-height: 1.5; }
@media (max-width: 760px) {
  header.site { flex-direction: column; align-items: flex-start; }
  .logo { width: 120px; height: 120px; }
  .pillars { grid-template-columns: 1fr; }
  .brand h1 { font-size: 22px; }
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
    let window = match web_sys::window() {
        Some(w) => w,
        None => return false,
    };
    let promise = window.navigator().clipboard().write_text(text);
    wasm_bindgen_futures::JsFuture::from(promise).await.is_ok()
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
                        "Florida For-Profit Corporation \u2022 Doc. No. P26000053379 \u2022 EIN 43-2801485 \u2022 DeFuniak Springs, FL."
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
                    "On-Chain Compliance Controls: RequireAuth & Allow Trust Line Clawback Enabled \u2022 Zero Public Exchange or DEX Pools"
                </p>
                <div>
                    <strong>"RLUSD Subscription Receivable Account"</strong>
                    <div class="row">
                        <span class="mono">{RLUSD}</span>
                        <CopyButton value=RLUSD.to_string() label="Copy" />
                    </div>
                </div>
            </section>

            <h2 class="section-title">"Capital Architecture"</h2>
            <div class="pillars">
                <article class="card pillar">
                    <h3>"Pillar 1 \u2014 Reserve & Collateral"</h3>
                    <div class="pct">"18.25%"</div>
                    <p>
                        "U.S. Treasuries, allocated physical gold, USD stablecoins, equities/ETFs, and cold-storage digital assets under a strict under-40% (35% target) Investment Company Act guardrail."
                    </p>
                </article>
                <article class="card pillar">
                    <h3>"Pillar 2 \u2014 Debt-Free Real Estate"</h3>
                    <div class="pct">"42.45%"</div>
                    <p>
                        "Unencumbered, income-producing residential, multi-family, and commercial properties in Florida and Alabama."
                    </p>
                </article>
                <article class="card pillar">
                    <h3>"Pillar 3 \u2014 Commercial Loan Pool & Rust Lending Portal"</h3>
                    <div class="pct">"25.00%"</div>
                    <p>
                        "Business-purpose loans secured by digital-asset collateral (at most 50% LTV, 72-hour cure) powered by custom Rust infrastructure."
                    </p>
                </article>
                <article class="card pillar">
                    <h3>"Pillar 4 \u2014 Validator & Node Stakes"</h3>
                    <div class="pct">"8.00%"</div>
                    <p>
                        "Active institutional validator infrastructure (Cosmos ATOM, XDC, Flare FLR)."
                    </p>
                </article>
            </div>

            <section class="card">
                <h2>"Private Placement Memorandum"</h2>
                <div class="badge">"In Review \u2014 Coming Shortly"</div>
                <p class="coming">
                    "The confidential Private Placement Memorandum is under final review and is not available for request or download. Access will open only to verified accredited investors under Rule 501(a) of Regulation D when the review is complete."
                </p>
            </section>

            <footer class="disclaimer">
                <p>
                    "SEC Regulation D, Rule 506(c). SST tokens are restricted non-voting securities. They have not been registered under the Securities Act of 1933 or any state securities law. They are not common stock and do not convert into common stock. They are not listed on any public exchange or decentralized exchange. This offering is made only to verified accredited investors. You may lose your entire investment. Funds may be spent as soon as a subscription is accepted. The SEC has not approved or disapproved this offering. Any representation to the contrary is a criminal offense."
                </p>
                <p>
                    "Supply Shock Treasury, Inc. \u2022 P26000053379 \u2022 EIN 43-2801485 \u2022 DeFuniak Springs, Florida"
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
