use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
const RLUSD: &str = "rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj";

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
    let navigator = window.navigator();
    let clipboard = navigator.clipboard();
    let promise = clipboard.write_text(text);
    match wasm_bindgen_futures::JsFuture::from(promise).await {
        Ok(_) => true,
        Err(_) => false,
    }
}

#[component]
fn CopyButton(value: String, label: &'static str) -> impl IntoView {
    let (status, set_status) = signal(String::new());
    let value_for_click = value.clone();
    view! {
        <button
            class="copy"
            on:click=move |_| copy_text(value_for_click.clone(), set_status)
        >
            {label}
        </button>
        <span class="toast">{move || status.get()}</span>
    }
}

#[component]
fn App() -> impl IntoView {
    view! {
        <div class="wrap">
            <header class="site">
                <img class="logo" src="/sts-logo.png" width="150" height="150" alt="Supply Shock Treasury crest" />
                <div class="brand">
                    <h1>"SUPPLY SHOCK TREASURY, INC."</h1>
                    <p class="sub">
                        "Florida For-Profit Corporation • Doc. No. P26000053379 • EIN 43-2801485 • DeFuniak Springs, FL."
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
                    "On-Chain Compliance Controls: RequireAuth & Allow Trust Line Clawback Enabled • Zero Public Exchange or DEX Pools"
                </p>

                <div>
                    <strong>"RLUSD Subscription Receivable Account"</strong>
                    <div class="row">
                        <span class="mono">{RLUSD}</span>
                        <CopyButton value=RLUSD.to_string() label="Copy" />
                    </div>
                </div>
            </section>

            <section>
                <h2 style="color:#C5A059; letter-spacing:0.04em;">"Capital Architecture"</h2>
                <div class="pillars">
                    <article class="card pillar">
                        <h3>"Pillar 1 — Reserve & Collateral"</h3>
                        <div class="pct">"18.25%"</div>
                        <p>
                            "U.S. Treasuries, allocated physical gold, USD stablecoins, equities/ETFs, and cold-storage digital assets under a strict under-40% (35% target) Investment Company Act guardrail."
                        </p>
                    </article>
                    <article class="card pillar">
                        <h3>"Pillar 2 — Debt-Free Real Estate"</h3>
                        <div class="pct">"42.45%"</div>
                        <p>
                            "Unencumbered, income-producing residential, multi-family, and commercial properties in Florida and Alabama."
                        </p>
                    </article>
                    <article class="card pillar">
                        <h3>"Pillar 3 — Commercial Loan Pool & Rust Lending Portal"</h3>
                        <div class="pct">"25.00%"</div>
                        <p>
                            "Business-purpose loans secured by digital-asset collateral (≤ 50% LTV, 72-hour cure) powered by custom Rust infrastructure."
                        </p>
                    </article>
                    <article class="card pillar">
                        <h3>"Pillar 4 — Validator & Node Stakes"</h3>
                        <div class="pct">"8.00%"</div>
                        <p>
                            "Active institutional validator infrastructure (Cosmos ATOM, XDC, Flare FLR)."
                        </p>
                    </article>
                </div>
            </section>

            <section class="card">
                <h2>"Accredited Investor Access"</h2>
                <p>
                    "Participation is restricted exclusively to verified Accredited Investors under Rule 501(a) of Regulation D."
                </p>
                <a
                    class="btn"
                    href="mailto:info@supplyshocktreasury.com?subject=Accredited%20Investor%20PPM%20Request%20-%20SST"
                >
                    "Request the PPM"
                </a>
            </section>

            <footer class="disclaimer">
                <p>
                    "SEC Regulation D, Rule 506(c). SST tokens are restricted non-voting securities. They have not been registered under the Securities Act of 1933 or any state securities law. They are not common stock and do not convert into common stock. They are not listed on any public exchange or decentralized exchange. This offering is made only to verified accredited investors. You may lose your entire investment. Funds may be spent as soon as a subscription is accepted. The SEC has not approved or disapproved this offering. Any representation to the contrary is a criminal offense."
                </p>
                <p>
                    "Supply Shock Treasury, Inc. • P26000053379 • EIN 43-2801485 • DeFuniak Springs, Florida"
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
