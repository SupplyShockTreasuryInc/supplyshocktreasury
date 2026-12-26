//! Private treasury ledger page. Compiled only with `--features private-ledger`.

use crate::ledger_model::{
    activity_csv, format_usd, is_ledger_route, ledger_token_from_location, parse_command,
    parse_money_input, state_from_json, state_to_json, starter_state, token_matches, DataSourceAdapter,
    LedgerState, ManualEntryAdapter, MercuryBooksSheetsAdapter, ParsedPlan, STORAGE_KEY,
};
use crate::onchain_proof::{OnChainProofWidget, PROOF_CSS};
use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{Blob, HtmlElement, HtmlInputElement};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Public,
    Checking,
    Granted,
    /// On a treasury route without a verified token: shows the unlock gate, never ledger data.
    Locked,
}

/// Session-only record of a verified access token, so the Treasury menu link stays unlocked.
const SESSION_KEY: &str = "sst-ledger-session-v1";

fn session_token() -> String {
    web_sys::window()
        .and_then(|w| w.session_storage().ok().flatten())
        .and_then(|s| s.get_item(SESSION_KEY).ok().flatten())
        .unwrap_or_default()
}

fn save_session_token(token: &str) {
    if let Some(store) = web_sys::window().and_then(|w| w.session_storage().ok().flatten()) {
        let _ = store.set_item(SESSION_KEY, token);
    }
}

fn clear_session_token() {
    if let Some(store) = web_sys::window().and_then(|w| w.session_storage().ok().flatten()) {
        let _ = store.remove_item(SESSION_KEY);
    }
}

#[component]
pub fn PrivateRoot() -> impl IntoView {
    let (access, set_access) = signal(Access::Checking);
    let evaluate = move || {
        let Some(window) = web_sys::window() else {
            set_access.set(Access::Public);
            return;
        };
        let hash = window.location().hash().unwrap_or_default();
        let path = window.location().pathname().unwrap_or_default();
        if !is_ledger_route(&hash, &path) {
            restore_public_head();
            set_access.set(Access::Public);
            return;
        }
        let url_token = ledger_token_from_location(&hash, &path).unwrap_or_default();
        if !url_token.is_empty() && token_matches(&url_token) {
            save_session_token(&url_token);
            set_access.set(Access::Granted);
            return;
        }
        let saved_token = session_token();
        if !saved_token.is_empty() && token_matches(&saved_token) {
            set_access.set(Access::Granted);
            return;
        }
        set_access.set(Access::Locked);
    };
    evaluate();
    let on_location = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
        move |_: web_sys::Event| evaluate(),
    );
    if let Some(window) = web_sys::window() {
        let _ = window.add_event_listener_with_callback("hashchange", on_location.as_ref().unchecked_ref());
        let _ = window.add_event_listener_with_callback("popstate", on_location.as_ref().unchecked_ref());
    }
    on_location.forget();

    view! {
        <Show when=move || access.get() == Access::Granted>
            <LedgerPage set_access=set_access />
        </Show>
        <Show when=move || access.get() == Access::Locked>
            <TreasuryUnlockGate set_access=set_access />
        </Show>
        <Show when=move || access.get() == Access::Public>
            <crate::PublicSite />
        </Show>
        <Show when=move || access.get() == Access::Checking>
            <div class="sst-ledger-boot"></div>
        </Show>
    }
}

/// Clean token gate for /#treasury and /#ledger when no valid token is present.
/// Renders no balances, ledger UI, or on-chain data.
#[component]
fn TreasuryUnlockGate(set_access: WriteSignal<Access>) -> impl IntoView {
    apply_private_head();
    let (token, set_token) = signal(String::new());
    let (error, set_error) = signal(false);
    let input_ref = NodeRef::<leptos::html::Input>::new();
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let entered = input_ref
            .get_untracked()
            .map(|el| el.value())
            .unwrap_or_else(|| token.get_untracked());
        let entered = entered.trim().to_string();
        if !entered.is_empty() && token_matches(&entered) {
            save_session_token(&entered);
            set_token.set(String::new());
            set_error.set(false);
            set_access.set(Access::Granted);
        } else {
            set_error.set(true);
        }
    };
    view! {
        <style>{LEDGER_CSS}</style>
        <div class="sst-ledger sst-treasury-gate">
            <form class="sst-ledger-card sst-treasury-gate-card" on:submit=submit autocomplete="off">
                <p class="sst-ledger-kicker">"Treasury Access"</p>
                <h1>"Treasury Balances"</h1>
                <p class="sst-ledger-sub">"Enter the owner access token to unlock the private treasury ledger."</p>
                <label for="sst-treasury-token">"Access token"</label>
                <input id="sst-treasury-token" node_ref=input_ref type="password" autocomplete="off"
                    prop:value=move || token.get()
                    on:input=move |ev| {
                        set_token.set(event_target_value(&ev));
                        set_error.set(false);
                    } />
                <Show when=move || error.get()>
                    <p class="sst-ledger-error" role="alert">"Invalid access token."</p>
                </Show>
                <div class="sst-ledger-actions sst-treasury-gate-actions">
                    <button class="btn" type="submit">"Unlock"</button>
                    <a class="btn sst-treasury-link" href="/#home">"Back to Home"</a>
                </div>
            </form>
        </div>
    }
}

#[component]
fn LedgerPage(set_access: WriteSignal<Access>) -> impl IntoView {
    apply_private_head();
    let lock = move |_| {
        clear_session_token();
        if let Some(window) = web_sys::window() {
            // Drop any token from the address (hash or /treasury/<token> path).
            if let Ok(history) = window.history() {
                let _ = history.replace_state_with_url(&JsValue::NULL, "", Some("/#treasury"));
            }
        }
        set_access.set(Access::Locked);
    };
    let (state, set_state) = signal(load_state());
    let (notice, set_notice) = signal(String::new());
    let persist = move |next: LedgerState| {
        save_state(&next);
        set_state.set(next);
    };

    view! {
        <style>{LEDGER_CSS}{PROOF_CSS}</style>
        <div class="sst-ledger">
            <header class="sst-ledger-head">
                <p class="sst-ledger-kicker">"Private ledger · not linked from the public site"</p>
                <h1>"Treasury Balances"</h1>
                <p class="sst-ledger-sub">"Two-layer budget for the SST offering. Master ceiling first, then category allocations."</p>
                <div class="sst-ledger-actions sst-ledger-utility">
                    <a class="btn sst-treasury-link" href="/#home">"Back to Home"</a>
                    <button class="btn" type="button" on:click=lock>"Lock"</button>
                </div>
            </header>

            <MasterPool state=state />
            <QuickCommand state=state persist=persist set_notice=set_notice />
            <ManualForms state=state persist=persist set_notice=set_notice />
            <CategoryTable state=state persist=persist set_notice=set_notice />
            <PendingTable state=state persist=persist set_notice=set_notice />
            <ActivityLedger state=state />
            <ImportExport state=state persist=persist set_notice=set_notice />
            <DataSourcePanel />
            <p class="sst-ledger-toast" role="status">{move || notice.get()}</p>
        </div>
        <OnChainProofWidget />
    }
}

#[component]
fn MasterPool(state: ReadSignal<LedgerState>) -> impl IntoView {
    view! {
        <section class="sst-ledger-card">
            <h2>"Master Ceiling Pool"</h2>
            <div class="sst-ledger-metrics">
                <Metric label="Master Ceiling" value=move || format_usd(state.get().ceiling_cents) />
                <Metric label="Total Funds Received" value=move || format_usd(state.get().received_cents) />
                <Metric label="Total Committed / Allocated" value=move || format_usd(state.get().total_committed_cents()) />
                <Metric label="Total Pending Transfer" value=move || format_usd(state.get().total_pending_cents()) />
                <Metric label="Total Spent" value=move || format_usd(state.get().total_spent_cents()) />
                <Metric label="Master Pool Remaining" value=move || format_usd(state.get().master_remaining_cents()) />
                <Metric label="Available Cash" value=move || format_usd(state.get().available_cash_cents()) />
                <Metric label="Unallocated After Pending" value=move || format_usd(state.get().unallocated_after_pending_cents()) />
            </div>
            <p class="sst-ledger-note">"Master Pool Remaining is ceiling minus committed. Pending allocations stay reserved in Unallocated After Pending until Mark Transferred. Available Cash is funds received minus spent."</p>
        </section>
    }
}

#[component]
fn Metric(label: &'static str, value: impl Fn() -> String + Send + Sync + 'static) -> impl IntoView {
    view! {
        <article class="sst-ledger-metric">
            <span>{label}</span>
            <strong>{value}</strong>
        </article>
    }
}

#[component]
fn QuickCommand(
    state: ReadSignal<LedgerState>,
    persist: impl Fn(LedgerState) + Copy + Send + Sync + 'static,
    set_notice: WriteSignal<String>,
) -> impl IntoView {
    let (command, set_command) = signal(String::new());
    let (preview, set_preview) = signal(None::<ParsedPlan>);
    view! {
        <section class="sst-ledger-card">
            <h2>"Quick Allocation Input"</h2>
            <p class="sst-ledger-note">"Paste a spoken command such as: move $500K in, allocate $250K to node crypto"</p>
            <label for="sst-ledger-command">"Command"</label>
            <input id="sst-ledger-command" type="text" prop:value=move || command.get()
                on:input=move |ev| set_command.set(event_target_value(&ev)) />
            <div class="sst-ledger-actions">
                <button class="btn" type="button" on:click=move |_| {
                    set_preview.set(Some(parse_command(&command.get_untracked())));
                }>"Preview"</button>
                <button class="btn" type="button" on:click=move |_| {
                    let plan = parse_command(&command.get_untracked());
                    apply_plan(state, persist, set_notice, &plan);
                    set_preview.set(Some(plan));
                }>"Apply"</button>
            </div>
            <Show when=move || preview.get().is_some()>
                <div class="sst-ledger-preview">
                    {move || preview.get().map(|plan| {
                        if !plan.errors.is_empty() {
                            view! { <p class="sst-ledger-error">{plan.errors.join(" ")}</p> }.into_any()
                        } else {
                            view! {
                                <ul>
                                    {plan.steps.iter().map(|step| view! { <li>{describe_step(step)}</li> }).collect_view()}
                                </ul>
                            }.into_any()
                        }
                    })}
                </div>
            </Show>
        </section>
    }
}

#[component]
fn ManualForms(
    state: ReadSignal<LedgerState>,
    persist: impl Fn(LedgerState) + Copy + Send + Sync + 'static,
    set_notice: WriteSignal<String>,
) -> impl IntoView {
    let (recv_amt, set_recv_amt) = signal(String::new());
    let (recv_note, set_recv_note) = signal(String::new());
    let (alloc_cat, set_alloc_cat) = signal(String::new());
    let (alloc_amt, set_alloc_amt) = signal(String::new());
    let (alloc_pending, set_alloc_pending) = signal(true);
    let (alloc_note, set_alloc_note) = signal(String::new());
    let (spend_cat, set_spend_cat) = signal(String::new());
    let (spend_amt, set_spend_amt) = signal(String::new());
    let (spend_note, set_spend_note) = signal(String::new());
    let (new_name, set_new_name) = signal(String::new());
    let (new_target, set_new_target) = signal(String::new());

    view! {
        <section class="sst-ledger-card">
            <h2>"Manual Entry"</h2>
            <div class="sst-ledger-forms">
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    match parse_money_input(&recv_amt.get_untracked()) {
                        Ok(amount) => {
                            let mut next = state.get_untracked();
                            match next.receive_funds(amount, &recv_note.get_untracked(), now_ms()) {
                                Ok(()) => { persist(next); set_recv_amt.set(String::new()); set_notice.set("Funds received.".into()); }
                                Err(err) => set_notice.set(err),
                            }
                        }
                        Err(err) => set_notice.set(err),
                    }
                }>
                    <h3>"Receive Funds"</h3>
                    <label>"Amount"</label>
                    <input type="text" prop:value=move || recv_amt.get() on:input=move |ev| set_recv_amt.set(event_target_value(&ev)) />
                    <label>"Note"</label>
                    <input type="text" prop:value=move || recv_note.get() on:input=move |ev| set_recv_note.set(event_target_value(&ev)) />
                    <button class="btn" type="submit">"Log Receipt"</button>
                </form>
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    let cat = selected_or_first(&alloc_cat.get_untracked(), &state.get_untracked());
                    match parse_money_input(&alloc_amt.get_untracked()) {
                        Ok(amount) => {
                            let mut next = state.get_untracked();
                            let id = format!("pend-{}", now_ms() as i64);
                            match next.allocate(&cat, amount, alloc_pending.get_untracked(), &alloc_note.get_untracked(), now_ms(), &id) {
                                Ok(()) => { persist(next); set_alloc_amt.set(String::new()); set_notice.set("Allocation logged.".into()); }
                                Err(err) => set_notice.set(err),
                            }
                        }
                        Err(err) => set_notice.set(err),
                    }
                }>
                    <h3>"Allocate"</h3>
                    <label>"Category"</label>
                    <select on:change=move |ev| set_alloc_cat.set(event_target_value(&ev))>
                        {move || category_options(&state.get(), &alloc_cat.get())}
                    </select>
                    <label>"Amount"</label>
                    <input type="text" prop:value=move || alloc_amt.get() on:input=move |ev| set_alloc_amt.set(event_target_value(&ev)) />
                    <label class="sst-ledger-check"><input type="checkbox" prop:checked=move || alloc_pending.get() on:change=move |ev| set_alloc_pending.set(event_target_checked(&ev)) /> "Pending transfer"</label>
                    <label>"Note"</label>
                    <input type="text" prop:value=move || alloc_note.get() on:input=move |ev| set_alloc_note.set(event_target_value(&ev)) />
                    <button class="btn" type="submit">"Log Allocation"</button>
                </form>
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    let cat = selected_or_first(&spend_cat.get_untracked(), &state.get_untracked());
                    match parse_money_input(&spend_amt.get_untracked()) {
                        Ok(amount) => {
                            let mut next = state.get_untracked();
                            match next.spend(&cat, amount, &spend_note.get_untracked(), now_ms()) {
                                Ok(()) => { persist(next); set_spend_amt.set(String::new()); set_notice.set("Spending logged.".into()); }
                                Err(err) => set_notice.set(err),
                            }
                        }
                        Err(err) => set_notice.set(err),
                    }
                }>
                    <h3>"Spending"</h3>
                    <label>"Category"</label>
                    <select on:change=move |ev| set_spend_cat.set(event_target_value(&ev))>
                        {move || category_options(&state.get(), &spend_cat.get())}
                    </select>
                    <label>"Amount"</label>
                    <input type="text" prop:value=move || spend_amt.get() on:input=move |ev| set_spend_amt.set(event_target_value(&ev)) />
                    <label>"Note"</label>
                    <input type="text" prop:value=move || spend_note.get() on:input=move |ev| set_spend_note.set(event_target_value(&ev)) />
                    <button class="btn" type="submit">"Log Spending"</button>
                </form>
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    let target = if new_target.get_untracked().trim().is_empty() { Ok(0) } else { parse_money_input(&new_target.get_untracked()) };
                    match target {
                        Ok(target_cents) => {
                            let mut next = state.get_untracked();
                            let id = format!("cat-{}", now_ms() as i64);
                            match next.add_category(&new_name.get_untracked(), target_cents, now_ms(), &id) {
                                Ok(()) => { persist(next); set_new_name.set(String::new()); set_new_target.set(String::new()); set_notice.set("Category added.".into()); }
                                Err(err) => set_notice.set(err),
                            }
                        }
                        Err(err) => set_notice.set(err),
                    }
                }>
                    <h3>"Add Category"</h3>
                    <label>"Name"</label>
                    <input type="text" prop:value=move || new_name.get() on:input=move |ev| set_new_name.set(event_target_value(&ev)) />
                    <label>"Target"</label>
                    <input type="text" prop:value=move || new_target.get() on:input=move |ev| set_new_target.set(event_target_value(&ev)) />
                    <button class="btn" type="submit">"Add Category"</button>
                </form>
            </div>
        </section>
    }
}

#[component]
fn CategoryTable(
    state: ReadSignal<LedgerState>,
    persist: impl Fn(LedgerState) + Copy + Send + Sync + 'static,
    set_notice: WriteSignal<String>,
) -> impl IntoView {
    let (edit_id, set_edit_id) = signal(String::new());
    let (edit_name, set_edit_name) = signal(String::new());
    let (edit_target, set_edit_target) = signal(String::new());
    view! {
        <section class="sst-ledger-card">
            <h2>"Category Sub-Allocations"</h2>
            <div class="sst-ledger-tablewrap">
                <table class="sst-ledger-table">
                    <thead>
                        <tr>
                            <th>"Category"</th>
                            <th>"Target"</th>
                            <th>"Committed"</th>
                            <th>"Pending"</th>
                            <th>"Spent"</th>
                            <th>"Remaining"</th>
                            <th></th>
                        </tr>
                    </thead>
                    <tbody>
                        {move || state.get().categories.into_iter().map(|cat| {
                            let pending = state.get().category_pending_cents(&cat.id);
                            let remaining = state.get().category_remaining_cents(&cat);
                            let id = cat.id.clone();
                            let name = cat.name.clone();
                            let target = format_usd(cat.target_cents);
                            view! {
                                <tr>
                                    <td>{cat.name.clone()}</td>
                                    <td>{format_usd(cat.target_cents)}</td>
                                    <td>{format_usd(cat.committed_cents)}</td>
                                    <td>{format_usd(pending)}</td>
                                    <td>{format_usd(cat.spent_cents)}</td>
                                    <td>
                                        <div>{format!("{} settled", format_usd(remaining))}</div>
                                        <div class="sst-ledger-muted">{format!("{} pending", format_usd(pending))}</div>
                                    </td>
                                    <td>
                                        <button class="btn" type="button" on:click={
                                            let id = id.clone();
                                            let name = name.clone();
                                            let target = target.clone();
                                            move |_| {
                                                set_edit_id.set(id.clone());
                                                set_edit_name.set(name.clone());
                                                set_edit_target.set(target.clone());
                                            }
                                        }>"Edit"</button>
                                    </td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
            <Show when=move || !edit_id.get().is_empty()>
                <form class="sst-ledger-edit" on:submit=move |ev| {
                    ev.prevent_default();
                    match parse_money_input(&edit_target.get_untracked()) {
                        Ok(target) => {
                            let mut next = state.get_untracked();
                            match next.edit_category(&edit_id.get_untracked(), &edit_name.get_untracked(), target, now_ms()) {
                                Ok(()) => { persist(next); set_edit_id.set(String::new()); set_notice.set("Category updated.".into()); }
                                Err(err) => set_notice.set(err),
                            }
                        }
                        Err(err) => set_notice.set(err),
                    }
                }>
                    <h3>"Edit Category"</h3>
                    <label>"Name"</label>
                    <input type="text" prop:value=move || edit_name.get() on:input=move |ev| set_edit_name.set(event_target_value(&ev)) />
                    <label>"Target"</label>
                    <input type="text" prop:value=move || edit_target.get() on:input=move |ev| set_edit_target.set(event_target_value(&ev)) />
                    <button class="btn" type="submit">"Save Category"</button>
                </form>
            </Show>
        </section>
    }
}

#[component]
fn PendingTable(
    state: ReadSignal<LedgerState>,
    persist: impl Fn(LedgerState) + Copy + Send + Sync + 'static,
    set_notice: WriteSignal<String>,
) -> impl IntoView {
    view! {
        <section class="sst-ledger-card">
            <h2>"Pending Transfers"</h2>
            <Show when=move || !state.get().pending.is_empty() fallback=move || view! { <p class="sst-ledger-note">"No allocated amounts are waiting to be transferred."</p> }>
                <ul class="sst-ledger-pending">
                    {move || state.get().pending.into_iter().map(|item| {
                        let name = state.get().find_category(&item.category_id).map(|c| c.name.clone()).unwrap_or(item.category_id.clone());
                        let id = item.id.clone();
                        view! {
                            <li>
                                <span>{format!("{} · {} · {}", name, format_usd(item.amount_cents), item.note)}</span>
                                <button class="btn" type="button" on:click=move |_| {
                                    let mut next = state.get_untracked();
                                    match next.mark_transferred(&id, now_ms()) {
                                        Ok(()) => { persist(next); set_notice.set("Pending allocation marked transferred.".into()); }
                                        Err(err) => set_notice.set(err),
                                    }
                                }>"Mark Transferred"</button>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </Show>
        </section>
    }
}

#[component]
fn ActivityLedger(state: ReadSignal<LedgerState>) -> impl IntoView {
    view! {
        <section class="sst-ledger-card">
            <h2>"Activity / Allocation Ledger"</h2>
            <div class="sst-ledger-tablewrap">
                <table class="sst-ledger-table">
                    <thead>
                        <tr>
                            <th>"When"</th>
                            <th>"Type"</th>
                            <th>"Amount"</th>
                            <th>"Category"</th>
                            <th>"Pending"</th>
                            <th>"Note"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {move || {
                            let snap = state.get();
                            snap.activity.iter().map(|row| {
                                let category = row.category_id.as_ref().and_then(|id| snap.find_category(id)).map(|c| c.name.clone()).unwrap_or_else(|| "—".into());
                                view! {
                                    <tr>
                                        <td>{format_ts(row.ts_ms)}</td>
                                        <td>{row.kind.clone()}</td>
                                        <td>{format_usd(row.amount_cents)}</td>
                                        <td>{category}</td>
                                        <td>{if row.pending { "Yes" } else { "No" }}</td>
                                        <td>{row.note.clone()}</td>
                                    </tr>
                                }
                            }).collect_view()
                        }}
                    </tbody>
                </table>
            </div>
        </section>
    }
}

#[component]
fn ImportExport(
    state: ReadSignal<LedgerState>,
    persist: impl Fn(LedgerState) + Copy + Send + Sync + 'static,
    set_notice: WriteSignal<String>,
) -> impl IntoView {
    view! {
        <section class="sst-ledger-card">
            <h2>"Export and Import"</h2>
            <div class="sst-ledger-actions">
                <button class="btn" type="button" on:click=move |_| download_text("sst-ledger.json", "application/json", &state_to_json(&state.get_untracked()))>"Export JSON"</button>
                <button class="btn" type="button" on:click=move |_| download_text("sst-ledger.csv", "text/csv", &activity_csv(&state.get_untracked()))>"Export CSV"</button>
            </div>
            <label for="sst-ledger-import">"Import JSON"</label>
            <input id="sst-ledger-import" type="file" accept=".json,application/json" on:change=move |ev| {
                let input = event_target::<HtmlInputElement>(&ev);
                let Some(file) = input.files().and_then(|list| list.get(0)) else { return };
                spawn_local(async move {
                    match JsFuture::from(file.text()).await {
                        Ok(value) => {
                            let text = value.as_string().unwrap_or_default();
                            match state_from_json(&text) {
                                Ok(next) => { persist(next); set_notice.set("Ledger imported.".into()); }
                                Err(err) => set_notice.set(err),
                            }
                        }
                        Err(_) => set_notice.set("The import file could not be read.".into()),
                    }
                });
            } />
        </section>
    }
}

#[component]
fn DataSourcePanel() -> impl IntoView {
    let manual = ManualEntryAdapter;
    let mercury = MercuryBooksSheetsAdapter;
    view! {
        <section class="sst-ledger-card">
            <h2>"Data Source"</h2>
            <article class="sst-ledger-source">
                <h3>{manual.label()}</h3>
                <p><b>"Status: "</b>{manual.status()}</p>
                <p>{manual.notes()}</p>
            </article>
            <article class="sst-ledger-source">
                <h3>{mercury.label()}</h3>
                <p><b>"Status: "</b>{mercury.status()}</p>
                <p>{mercury.notes()}</p>
                <p class="sst-ledger-note">"Adapter id: "{mercury.id()}". Future work should fetch the Google Sheet, convert rows into Receive / Allocate / Mark Transferred / Spend operations, and call the same LedgerState methods the manual forms use."</p>
            </article>
        </section>
    }
}

fn apply_plan(
    state: ReadSignal<LedgerState>,
    persist: impl Fn(LedgerState) + Copy + Send + Sync + 'static,
    set_notice: WriteSignal<String>,
    plan: &ParsedPlan,
) {
    let mut next = state.get_untracked();
    match next.apply_plan(plan, now_ms(), &format!("cmd-{}", now_ms() as i64)) {
        Ok(()) => {
            persist(next);
            set_notice.set("Command applied.".into());
        }
        Err(err) => set_notice.set(err),
    }
}

fn describe_step(step: &crate::ledger_model::PlanStep) -> String {
    match step {
        crate::ledger_model::PlanStep::Receive { amount_cents } => format!("Receive {}", format_usd(*amount_cents)),
        crate::ledger_model::PlanStep::Allocate { amount_cents, category_query, pending } => {
            format!("Allocate {} to {}{}", format_usd(*amount_cents), category_query, if *pending { " (pending)" } else { "" })
        }
        crate::ledger_model::PlanStep::Spend { amount_cents, category_query } => {
            format!("Spend {} from {}", format_usd(*amount_cents), category_query)
        }
    }
}

fn category_options(state: &LedgerState, selected: &str) -> impl IntoView {
    let current = if selected.is_empty() {
        state.categories.first().map(|c| c.id.clone()).unwrap_or_default()
    } else {
        selected.to_string()
    };
    state.categories.iter().map(|cat| {
        let id = cat.id.clone();
        let selected = id == current;
        view! { <option value=id selected=selected>{cat.name.clone()}</option> }
    }).collect_view()
}

fn selected_or_first(selected: &str, state: &LedgerState) -> String {
    if !selected.is_empty() {
        selected.to_string()
    } else {
        state.categories.first().map(|c| c.id.clone()).unwrap_or_default()
    }
}

fn load_state() -> LedgerState {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(STORAGE_KEY).ok().flatten())
        .and_then(|text| state_from_json(&text).ok())
        .unwrap_or_else(starter_state)
}

fn save_state(state: &LedgerState) {
    if let Some(store) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = store.set_item(STORAGE_KEY, &state_to_json(state));
    }
}

fn now_ms() -> f64 {
    js_sys::Date::now()
}

fn format_ts(ts_ms: f64) -> String {
    let date = js_sys::Date::new(&JsValue::from_f64(ts_ms));
    date.to_iso_string().as_string().unwrap_or_else(|| ts_ms.to_string())
}

fn download_text(filename: &str, mime: &str, text: &str) {
    let parts = js_sys::Array::new();
    parts.push(&JsValue::from_str(text));
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(mime);
    let Ok(blob) = Blob::new_with_str_sequence_and_options(&parts, &opts) else { return };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else { return };
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
    let Ok(el) = document.create_element("a") else { return };
    let _ = el.set_attribute("href", &url);
    let _ = el.set_attribute("download", filename);
    if let Ok(html) = el.dyn_into::<HtmlElement>() {
        html.click();
    }
    let _ = web_sys::Url::revoke_object_url(&url);
}

fn apply_private_head() {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
    document.set_title("Treasury Balances");
    set_robots(&document, "noindex, nofollow, noarchive");
}

fn restore_public_head() {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
    document.set_title("Supply Shock Treasury, Inc. — SST");
    set_robots(&document, "index, follow");
}

fn set_robots(document: &web_sys::Document, content: &str) {
    if let Ok(Some(meta)) = document.query_selector("meta[name='robots']") {
        let _ = meta.set_attribute("content", content);
    }
}

const LEDGER_CSS: &str = r#"
.sst-treasury-gate { min-height:100vh; display:flex; align-items:center; justify-content:center; box-sizing:border-box; }
.sst-treasury-gate-card { width:100%; max-width:440px; margin:0; text-align:left; }
.sst-treasury-gate-card h1 { font-size:26px; }
.sst-treasury-gate-actions { align-items:center; }
.sst-treasury-gate-actions .btn, .sst-ledger-utility .btn { margin-top:0; }
.sst-treasury-gate-actions { margin-top:14px; }
.sst-ledger .btn.sst-treasury-link { display:inline-block; text-decoration:none; line-height:normal; }
.sst-ledger-utility { margin-top:12px; }
.sst-ledger-boot { min-height:100vh; background:#071426; }
.sst-ledger { max-width:1180px; margin:0 auto; padding:28px 20px 120px; color:#f4f1ea; }
.sst-ledger-head { border-bottom:1px solid rgba(197,160,89,.35); padding-bottom:16px; margin-bottom:18px; }
.sst-ledger-kicker { margin:0 0 6px; color:#c5a059; letter-spacing:.14em; text-transform:uppercase; font-size:12px; }
.sst-ledger h1 { margin:0 0 8px; color:#c5a059; letter-spacing:.06em; font-size:30px; }
.sst-ledger-sub, .sst-ledger-note, .sst-ledger-muted { color:#b7c0cc; font-size:14px; line-height:1.45; }
.sst-ledger-card { background:#0c1f3a; border:1px solid rgba(197,160,89,.35); border-radius:6px; padding:18px 20px; margin:16px 0; }
.sst-ledger-card h2, .sst-ledger-card h3 { margin:0 0 10px; color:#c5a059; letter-spacing:.04em; }
.sst-ledger-metrics { display:grid; grid-template-columns:repeat(4, minmax(0,1fr)); gap:10px; }
.sst-ledger-metric { background:#08192c; border:1px solid rgba(197,160,89,.28); border-radius:4px; padding:10px 12px; }
.sst-ledger-metric span { display:block; color:#b7c0cc; font-size:12px; letter-spacing:.04em; }
.sst-ledger-metric strong { display:block; margin-top:4px; color:#c5a059; font-size:18px; }
.sst-ledger label { display:block; margin:10px 0 4px; color:#c5a059; font-size:13px; }
.sst-ledger input[type=text], .sst-ledger input[type=password], .sst-ledger select, .sst-ledger input[type=file] { width:100%; background:#08192c; color:#f4f1ea; border:1px solid rgba(197,160,89,.35); border-radius:4px; padding:8px 10px; font-family:inherit; }
.sst-ledger-forms { display:grid; grid-template-columns:repeat(2, minmax(0,1fr)); gap:16px; }
.sst-ledger-actions { display:flex; flex-wrap:wrap; gap:8px; margin-top:12px; }
.sst-ledger-tablewrap { overflow:auto; }
.sst-ledger-table { width:100%; border-collapse:collapse; font-size:13.5px; }
.sst-ledger-table th, .sst-ledger-table td { border-bottom:1px solid rgba(197,160,89,.25); padding:8px 6px; text-align:left; vertical-align:top; }
.sst-ledger-table th { color:#c5a059; font-weight:700; }
.sst-ledger-pending { list-style:none; padding:0; margin:0; }
.sst-ledger-pending li { display:flex; justify-content:space-between; gap:10px; align-items:center; padding:8px 0; border-bottom:1px solid rgba(197,160,89,.2); }
.sst-ledger-check { display:flex; gap:8px; align-items:center; color:#b7c0cc; }
.sst-ledger-toast { min-height:1.2em; color:#c5a059; }
.sst-ledger-error { color:#f5d400; }
.sst-ledger-source { margin:10px 0; padding:10px 12px; background:#08192c; border:1px solid rgba(197,160,89,.25); border-radius:4px; }
.sst-ledger .btn { appearance:none; border:1px solid #c5a059; background:transparent; color:#c5a059; font-family:inherit; font-size:13px; letter-spacing:.04em; padding:8px 12px; border-radius:4px; cursor:pointer; margin-top:10px; }
.sst-ledger .btn:hover { background:rgba(197,160,89,.12); }
@media (max-width:860px) {
  .sst-ledger-metrics, .sst-ledger-forms { grid-template-columns:1fr; }
}
"#;
