//! Collapsible on-chain proof widget. Compiled only with `private-ledger`.
//! Fetches public XRPL JSON-RPC from the browser. No backend proxy.

use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
const CURRENCY: &str = "SST";
const CAP_LABEL: &str = "12.5M";
const CAP_AMOUNT: f64 = 12_500_000.0;
const RPC_ENDPOINTS: &[&str] = &["https://xrplcluster.com/", "https://xrpl.ws/"];
const TX_LIMIT: u32 = 5;

#[derive(Clone, Debug, PartialEq)]
struct IssuerTx {
    hash: String,
    kind: String,
}

#[derive(Clone, Debug, PartialEq)]
struct ProofSnapshot {
    circulating: String,
    trustlines: u32,
    transactions: Vec<IssuerTx>,
}

#[component]
pub fn OnChainProofWidget() -> impl IntoView {
    let (collapsed, set_collapsed) = signal(false);
    let (loading, set_loading) = signal(true);
    let (error, set_error) = signal(String::new());
    let (snapshot, set_snapshot) = signal(None::<ProofSnapshot>);

    let refresh = move || {
        set_loading.set(true);
        set_error.set(String::new());
        spawn_local(async move {
            match fetch_proof().await {
                Ok(data) => {
                    set_snapshot.set(Some(data));
                    set_error.set(String::new());
                }
                Err(msg) => {
                    set_error.set(msg);
                }
            }
            set_loading.set(false);
        });
    };

    Effect::new(move |prev: Option<()>| {
        if prev.is_none() {
            refresh();
        }
    });

    view! {
        <aside class="sst-proof" class:collapsed=move || collapsed.get() aria-label="On-chain proof">
            <div class="sst-proof-bar">
                <span class="sst-proof-kicker">"On-Chain Proof"</span>
                <button
                    class="sst-proof-toggle"
                    type="button"
                    aria-expanded=move || (!collapsed.get()).to_string()
                    aria-label=move || if collapsed.get() { "Expand on-chain proof" } else { "Collapse on-chain proof" }
                    on:click=move |_| set_collapsed.update(|v| *v = !*v)
                >
                    {move || if collapsed.get() { "▴" } else { "▾" }}
                </button>
            </div>
            <div class="sst-proof-body" hidden=move || collapsed.get()>
                <p class="sst-proof-issuer">"Issuer "{ISSUER}" · "{CURRENCY}</p>
                <Show when=move || loading.get()>
                    <p class="sst-proof-status">"Loading ledger data…"</p>
                </Show>
                <Show when=move || !loading.get() && !error.get().is_empty()>
                    <p class="sst-proof-error" role="alert">{move || error.get()}</p>
                    <button class="btn" type="button" on:click=move |_| refresh()>"Retry"</button>
                </Show>
                <Show when=move || !loading.get() && error.get().is_empty() && snapshot.get().is_some()>
                    {move || snapshot.get().map(|data| view! {
                        <dl class="sst-proof-metrics">
                            <div>
                                <dt>"Circulating supply"</dt>
                                <dd>{format!("{} / {} cap", data.circulating, CAP_LABEL)}</dd>
                            </div>
                            <div>
                                <dt>"Active trustlines"</dt>
                                <dd>{data.trustlines.to_string()}</dd>
                            </div>
                        </dl>
                        <p class="sst-proof-txhead">"Recent issuer transactions"</p>
                        <ul class="sst-proof-txs">
                            {data.transactions.into_iter().map(|tx| {
                                let href = format!("https://bithomp.com/explorer/{}", tx.hash);
                                let short = shorten_hash(&tx.hash);
                                view! {
                                    <li>
                                        <span class="sst-proof-txtype">{tx.kind}</span>
                                        <a href=href target="_blank" rel="noopener noreferrer">{short}</a>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    })}
                </Show>
            </div>
        </aside>
    }
}

async fn fetch_proof() -> Result<ProofSnapshot, String> {
    let mut last_err = "The public XRPL endpoint did not respond.".to_string();
    for endpoint in RPC_ENDPOINTS {
        match fetch_proof_from(endpoint).await {
            Ok(snapshot) => return Ok(snapshot),
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

async fn fetch_proof_from(endpoint: &str) -> Result<ProofSnapshot, String> {
    let balances = rpc(endpoint, "gateway_balances", serde_json::json!({
        "account": ISSUER,
        "ledger_index": "validated",
        "strict": true
    })).await?;
    let circulating_raw = balances
        .get("obligations")
        .and_then(|o| o.get(CURRENCY))
        .and_then(|v| v.as_str())
        .unwrap_or("0");
    let circulating = format_supply(circulating_raw);

    let mut trustlines = 0u32;
    let mut marker = None::<serde_json::Value>;
    loop {
        let mut params = serde_json::json!({
            "account": ISSUER,
            "ledger_index": "validated",
            "limit": 400
        });
        if let Some(m) = &marker {
            params["marker"] = m.clone();
        }
        let lines = rpc(endpoint, "account_lines", params).await?;
        if let Some(rows) = lines.get("lines").and_then(|v| v.as_array()) {
            trustlines += rows
                .iter()
                .filter(|row| row.get("currency").and_then(|c| c.as_str()) == Some(CURRENCY))
                .count() as u32;
        }
        marker = lines.get("marker").cloned().filter(|v| !v.is_null());
        if marker.is_none() {
            break;
        }
    }

    let tx_result = rpc(endpoint, "account_tx", serde_json::json!({
        "account": ISSUER,
        "ledger_index": "validated",
        "limit": TX_LIMIT
    })).await?;
    let mut transactions = Vec::new();
    if let Some(rows) = tx_result.get("transactions").and_then(|v| v.as_array()) {
        for row in rows.iter().take(TX_LIMIT as usize) {
            if let Some(tx) = parse_tx(row) {
                transactions.push(tx);
            }
        }
    }

    Ok(ProofSnapshot {
        circulating,
        trustlines,
        transactions,
    })
}

async fn rpc(endpoint: &str, method: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
    let body = serde_json::json!({
        "method": method,
        "params": [params]
    })
    .to_string();
    let request = gloo_net::http::Request::post(endpoint)
        .header("Content-Type", "application/json")
        .body(body)
        .map_err(|_| "Could not prepare the XRPL request.".to_string())?;
    let response = request
        .send()
        .await
        .map_err(|_| "The public XRPL endpoint could not be reached.".to_string())?;
    if !(200..300).contains(&response.status()) {
        return Err(format!("XRPL request failed ({})", response.status()));
    }
    let text = response
        .text()
        .await
        .map_err(|_| "The XRPL reply could not be read.".to_string())?;
    let parsed: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "The XRPL reply was not JSON.".to_string())?;
    let result = parsed.get("result").cloned().unwrap_or(parsed);
    if let Some(err) = result.get("error").and_then(|v| v.as_str()) {
        let message = result
            .get("error_message")
            .and_then(|v| v.as_str())
            .unwrap_or(err);
        return Err(format!("XRPL error: {message}"));
    }
    Ok(result)
}

fn parse_tx(row: &serde_json::Value) -> Option<IssuerTx> {
    let tx = row
        .get("tx")
        .or_else(|| row.get("tx_json"))
        .unwrap_or(row);
    let hash = tx
        .get("hash")
        .or_else(|| row.get("hash"))
        .and_then(|v| v.as_str())?
        .to_string();
    let kind = tx
        .get("TransactionType")
        .and_then(|v| v.as_str())
        .unwrap_or("Transaction")
        .to_string();
    Some(IssuerTx { hash, kind })
}

fn format_supply(raw: &str) -> String {
    let value: f64 = raw.parse().unwrap_or(0.0);
    if (value - CAP_AMOUNT).abs() < 0.000_000_1 {
        "12,500,000".to_string()
    } else if value.fract() == 0.0 {
        group_int(value as i64)
    } else {
        format!("{value}")
    }
}

fn group_int(n: i64) -> String {
    let sign = if n < 0 { "-" } else { "" };
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    format!("{sign}{}", out.chars().rev().collect::<String>())
}

fn shorten_hash(hash: &str) -> String {
    if hash.len() <= 16 {
        hash.to_string()
    } else {
        format!("{}…{}", &hash[..8], &hash[hash.len() - 8..])
    }
}

pub const PROOF_CSS: &str = r#"
.sst-proof { position:fixed; right:16px; bottom:16px; z-index:80; width:min(360px, calc(100vw - 24px)); background:#0c1f3a; color:#f4f1ea; border:1px solid rgba(197,160,89,.55); border-radius:6px; box-shadow:0 12px 32px rgba(0,0,0,.45); font-family:"Times New Roman", Times, serif; }
.sst-proof-bar { display:flex; align-items:center; justify-content:space-between; gap:10px; padding:8px 10px; border-bottom:1px solid rgba(197,160,89,.35); }
.sst-proof.collapsed .sst-proof-bar { border-bottom:0; }
.sst-proof-kicker { color:#c5a059; letter-spacing:.12em; font-size:12px; text-transform:uppercase; font-weight:700; }
.sst-proof-toggle { appearance:none; width:32px; height:28px; border:1px solid #c5a059; background:transparent; color:#c5a059; border-radius:4px; cursor:pointer; font-size:14px; line-height:1; }
.sst-proof-toggle:hover { background:rgba(197,160,89,.12); }
.sst-proof-body { padding:10px 12px 12px; }
.sst-proof-issuer { margin:0 0 8px; color:#b7c0cc; font-size:12px; word-break:break-all; }
.sst-proof-status, .sst-proof-error { margin:0 0 8px; font-size:13.5px; line-height:1.4; }
.sst-proof-error { color:#f5d400; }
.sst-proof-metrics { margin:0; display:grid; gap:8px; }
.sst-proof-metrics div { display:flex; justify-content:space-between; gap:10px; border-bottom:1px solid rgba(197,160,89,.2); padding-bottom:6px; }
.sst-proof-metrics dt { color:#b7c0cc; font-size:13px; }
.sst-proof-metrics dd { margin:0; color:#c5a059; font-weight:700; font-size:13.5px; }
.sst-proof-txhead { margin:10px 0 6px; color:#c5a059; font-size:13px; letter-spacing:.04em; }
.sst-proof-txs { list-style:none; margin:0; padding:0; }
.sst-proof-txs li { display:flex; justify-content:space-between; gap:8px; margin:4px 0; font-size:12.5px; }
.sst-proof-txtype { color:#b7c0cc; }
.sst-proof a { color:#c5a059; }
"#;
