//! Two-layer treasury budget model used only by the `private-ledger` feature.
//! Manual entry is the live source. Mercury Books via Google Sheets is stubbed.

pub const MASTER_CEILING_CENTS: i64 = 5_000_000 * 100;
pub const STORAGE_KEY: &str = "sst-private-ledger-v1";
pub const TOKEN_SHA256_HEX: &str =
    "1dc23b8bf69d09e1d0a697eead56ddc111d1c6299023fd94961f93944d7d7ecf";

#[derive(Clone, Debug, PartialEq)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub target_cents: i64,
    pub committed_cents: i64,
    pub spent_cents: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PendingAllocation {
    pub id: String,
    pub category_id: String,
    pub amount_cents: i64,
    pub note: String,
    pub ts_ms: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub id: String,
    pub ts_ms: f64,
    pub kind: String,
    pub amount_cents: i64,
    pub category_id: Option<String>,
    pub pending: bool,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LedgerState {
    pub ceiling_cents: i64,
    pub received_cents: i64,
    pub categories: Vec<Category>,
    pub pending: Vec<PendingAllocation>,
    pub activity: Vec<Activity>,
    pub data_source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlanStep {
    Receive { amount_cents: i64 },
    Allocate {
        amount_cents: i64,
        category_query: String,
        pending: bool,
    },
    Spend {
        amount_cents: i64,
        category_query: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedPlan {
    pub steps: Vec<PlanStep>,
    pub errors: Vec<String>,
}

pub trait DataSourceAdapter {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn status(&self) -> &'static str;
    fn notes(&self) -> &'static str;
}

pub struct ManualEntryAdapter;
pub struct MercuryBooksSheetsAdapter;

impl DataSourceAdapter for ManualEntryAdapter {
    fn id(&self) -> &'static str {
        "manual"
    }
    fn label(&self) -> &'static str {
        "Manual entry"
    }
    fn status(&self) -> &'static str {
        "Active"
    }
    fn notes(&self) -> &'static str {
        "Owner logs receipts, allocations, pending transfers, and spending in this page. Entries persist in this browser until a live feed is connected."
    }
}

impl DataSourceAdapter for MercuryBooksSheetsAdapter {
    fn id(&self) -> &'static str {
        "mercury-books-google-sheets"
    }
    fn label(&self) -> &'static str {
        "Mercury Books via Google Sheets"
    }
    fn status(&self) -> &'static str {
        "Stub — not connected"
    }
    fn notes(&self) -> &'static str {
        "Future plug-in: read the Mercury Books export published to Google Sheets, map inflows to Receive Funds, map category transfers to Allocate / Mark Transferred, and map outflows to Spending. Keep this adapter behind the same LedgerState apply path so the UI does not change when the feed is wired."
    }
}

pub fn starter_state() -> LedgerState {
    LedgerState {
        ceiling_cents: MASTER_CEILING_CENTS,
        received_cents: 0,
        categories: vec![
            category("node-crypto", "Node Crypto Purchases", 400_000 * 100),
            category("real-estate", "Real Estate / Yield Assets", 2_122_500 * 100),
            category("operating-reserve", "Operating Reserve", 150_000 * 100),
            category("legal-compliance", "Legal & Compliance", 100_000 * 100),
        ],
        pending: Vec::new(),
        activity: Vec::new(),
        data_source: ManualEntryAdapter.id().to_string(),
    }
}

fn category(id: &str, name: &str, target_cents: i64) -> Category {
    Category {
        id: id.to_string(),
        name: name.to_string(),
        target_cents,
        committed_cents: 0,
        spent_cents: 0,
    }
}

impl LedgerState {
    pub fn total_committed_cents(&self) -> i64 {
        self.categories.iter().map(|c| c.committed_cents).sum()
    }

    pub fn total_pending_cents(&self) -> i64 {
        self.pending.iter().map(|p| p.amount_cents).sum()
    }

    pub fn total_spent_cents(&self) -> i64 {
        self.categories.iter().map(|c| c.spent_cents).sum()
    }

    pub fn master_remaining_cents(&self) -> i64 {
        self.ceiling_cents - self.total_committed_cents()
    }

    pub fn unallocated_after_pending_cents(&self) -> i64 {
        self.ceiling_cents - self.total_committed_cents() - self.total_pending_cents()
    }

    pub fn available_cash_cents(&self) -> i64 {
        self.received_cents - self.total_spent_cents()
    }

    pub fn category_pending_cents(&self, category_id: &str) -> i64 {
        self.pending
            .iter()
            .filter(|p| p.category_id == category_id)
            .map(|p| p.amount_cents)
            .sum()
    }

    pub fn category_remaining_cents(&self, category: &Category) -> i64 {
        category.committed_cents - category.spent_cents
    }

    pub fn find_category(&self, id: &str) -> Option<&Category> {
        self.categories.iter().find(|c| c.id == id)
    }

    pub fn match_category(&self, query: &str) -> Option<&Category> {
        let q = normalize_name(query);
        if q.is_empty() {
            return None;
        }
        if let Some(cat) = self
            .categories
            .iter()
            .find(|c| normalize_name(&c.name) == q || c.id == q)
        {
            return Some(cat);
        }
        let contains: Vec<&Category> = self
            .categories
            .iter()
            .filter(|c| {
                let name = normalize_name(&c.name);
                name.contains(&q) || q.contains(&name)
            })
            .collect();
        if contains.len() == 1 {
            return contains.first().copied();
        }
        let q_tokens: Vec<&str> = q.split_whitespace().collect();
        let overlap: Vec<&Category> = self
            .categories
            .iter()
            .filter(|c| {
                let name = normalize_name(&c.name);
                q_tokens.iter().all(|t| name.contains(t))
            })
            .collect();
        if overlap.len() == 1 {
            overlap.first().copied()
        } else {
            None
        }
    }

    pub fn receive_funds(&mut self, amount_cents: i64, note: &str, ts_ms: f64) -> Result<(), String> {
        require_positive(amount_cents)?;
        self.received_cents += amount_cents;
        self.push_activity(ts_ms, "receive", amount_cents, None, false, note);
        Ok(())
    }

    pub fn allocate(
        &mut self,
        category_id: &str,
        amount_cents: i64,
        pending: bool,
        note: &str,
        ts_ms: f64,
        new_id: &str,
    ) -> Result<(), String> {
        require_positive(amount_cents)?;
        if self.find_category(category_id).is_none() {
            return Err("Choose a category.".into());
        }
        if amount_cents > self.unallocated_after_pending_cents() {
            return Err("Allocation exceeds the unallocated master pool.".into());
        }
        if pending {
            self.pending.push(PendingAllocation {
                id: new_id.to_string(),
                category_id: category_id.to_string(),
                amount_cents,
                note: note.to_string(),
                ts_ms,
            });
            self.push_activity(
                ts_ms,
                "allocate",
                amount_cents,
                Some(category_id.to_string()),
                true,
                note,
            );
        } else {
            if let Some(cat) = self.categories.iter_mut().find(|c| c.id == category_id) {
                cat.committed_cents += amount_cents;
            }
            self.push_activity(
                ts_ms,
                "allocate",
                amount_cents,
                Some(category_id.to_string()),
                false,
                note,
            );
        }
        Ok(())
    }

    pub fn mark_transferred(&mut self, pending_id: &str, ts_ms: f64) -> Result<(), String> {
        let Some(index) = self.pending.iter().position(|p| p.id == pending_id) else {
            return Err("That pending allocation is no longer open.".into());
        };
        let item = self.pending.remove(index);
        if let Some(cat) = self.categories.iter_mut().find(|c| c.id == item.category_id) {
            cat.committed_cents += item.amount_cents;
        } else {
            return Err("The category for that pending allocation is missing.".into());
        }
        self.push_activity(
            ts_ms,
            "mark_transferred",
            item.amount_cents,
            Some(item.category_id),
            false,
            &item.note,
        );
        Ok(())
    }

    pub fn spend(
        &mut self,
        category_id: &str,
        amount_cents: i64,
        note: &str,
        ts_ms: f64,
    ) -> Result<(), String> {
        require_positive(amount_cents)?;
        let Some(cat) = self.categories.iter().find(|c| c.id == category_id) else {
            return Err("Choose a category.".into());
        };
        let remaining = cat.committed_cents - cat.spent_cents;
        if amount_cents > remaining {
            return Err("Spending exceeds the category remaining settled balance.".into());
        }
        if let Some(cat) = self.categories.iter_mut().find(|c| c.id == category_id) {
            cat.spent_cents += amount_cents;
        }
        self.push_activity(
            ts_ms,
            "spend",
            amount_cents,
            Some(category_id.to_string()),
            false,
            note,
        );
        Ok(())
    }

    pub fn add_category(
        &mut self,
        name: &str,
        target_cents: i64,
        ts_ms: f64,
        new_id: &str,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter a category name.".into());
        }
        if target_cents < 0 {
            return Err("Target cannot be negative.".into());
        }
        if self
            .categories
            .iter()
            .any(|c| normalize_name(&c.name) == normalize_name(name))
        {
            return Err("That category already exists.".into());
        }
        self.categories.push(Category {
            id: new_id.to_string(),
            name: name.to_string(),
            target_cents,
            committed_cents: 0,
            spent_cents: 0,
        });
        self.push_activity(ts_ms, "add_category", target_cents, Some(new_id.to_string()), false, name);
        Ok(())
    }

    pub fn edit_category(
        &mut self,
        category_id: &str,
        name: &str,
        target_cents: i64,
        ts_ms: f64,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter a category name.".into());
        }
        if target_cents < 0 {
            return Err("Target cannot be negative.".into());
        }
        if self.categories.iter().any(|c| {
            c.id != category_id && normalize_name(&c.name) == normalize_name(name)
        }) {
            return Err("That category name is already in use.".into());
        }
        let Some(cat) = self.categories.iter_mut().find(|c| c.id == category_id) else {
            return Err("Category not found.".into());
        };
        cat.name = name.to_string();
        cat.target_cents = target_cents;
        self.push_activity(
            ts_ms,
            "edit_category",
            target_cents,
            Some(category_id.to_string()),
            false,
            name,
        );
        Ok(())
    }

    pub fn apply_plan(&mut self, plan: &ParsedPlan, ts_ms: f64, id_seed: &str) -> Result<(), String> {
        if !plan.errors.is_empty() {
            return Err(plan.errors.join(" "));
        }
        if plan.steps.is_empty() {
            return Err("No allocation steps were found in that command.".into());
        }
        let mut preview = self.clone();
        for (i, step) in plan.steps.iter().enumerate() {
            apply_step(&mut preview, step, ts_ms, &format!("{id_seed}-{i}"))?;
        }
        *self = preview;
        Ok(())
    }

    fn push_activity(
        &mut self,
        ts_ms: f64,
        kind: &str,
        amount_cents: i64,
        category_id: Option<String>,
        pending: bool,
        note: &str,
    ) {
        let id = format!("{kind}-{ts_ms}-{}", self.activity.len() + 1);
        self.activity.insert(
            0,
            Activity {
                id,
                ts_ms,
                kind: kind.to_string(),
                amount_cents,
                category_id,
                pending,
                note: note.to_string(),
            },
        );
    }
}

fn apply_step(state: &mut LedgerState, step: &PlanStep, ts_ms: f64, new_id: &str) -> Result<(), String> {
    match step {
        PlanStep::Receive { amount_cents } => state.receive_funds(*amount_cents, "Quick allocation", ts_ms),
        PlanStep::Allocate {
            amount_cents,
            category_query,
            pending,
        } => {
            let category_id = state
                .match_category(category_query)
                .map(|c| c.id.clone())
                .ok_or_else(|| format!("No category matches \"{category_query}\"."))?;
            state.allocate(&category_id, *amount_cents, *pending, "Quick allocation", ts_ms, new_id)
        }
        PlanStep::Spend {
            amount_cents,
            category_query,
        } => {
            let category_id = state
                .match_category(category_query)
                .map(|c| c.id.clone())
                .ok_or_else(|| format!("No category matches \"{category_query}\"."))?;
            state.spend(&category_id, *amount_cents, "Quick allocation", ts_ms)
        }
    }
}

fn require_positive(amount_cents: i64) -> Result<(), String> {
    if amount_cents <= 0 {
        Err("Enter an amount greater than zero.".into())
    } else {
        Ok(())
    }
}

pub fn parse_command(input: &str) -> ParsedPlan {
    let mut plan = ParsedPlan::default();
    let text = input.trim();
    if text.is_empty() {
        plan.errors.push("Enter a command.".into());
        return plan;
    }
    let chunks = split_clauses(text);
    for chunk in chunks {
        match parse_clause(&chunk) {
            Ok(step) => plan.steps.push(step),
            Err(err) => plan.errors.push(err),
        }
    }
    if plan.steps.is_empty() && plan.errors.is_empty() {
        plan.errors
            .push("Could not parse that command. Try: move $500K in, allocate $250K to node crypto.".into());
    }
    plan
}

fn split_clauses(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for raw in input.split(|c| c == ',' || c == ';' || c == '\n') {
        let piece = raw.trim();
        if piece.is_empty() {
            continue;
        }
        if current.is_empty() {
            current.push_str(piece);
        } else if looks_like_clause(piece) {
            parts.push(current);
            current = piece.to_string();
        } else {
            current.push(' ');
            current.push_str(piece);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    if parts.len() == 1 {
        let lower = parts[0].to_ascii_lowercase();
        if let Some(idx) = lower.find(" and ") {
            let left = parts[0][..idx].trim().to_string();
            let right = parts[0][idx + 5..].trim().to_string();
            if looks_like_clause(&left) && looks_like_clause(&right) {
                return vec![left, right];
            }
        }
    }
    parts
}

fn looks_like_clause(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("allocate")
        || lower.contains("move ")
        || lower.contains("receive")
        || lower.contains("spend")
        || lower.contains("deposit")
        || find_amount(text).is_some()
}

fn parse_clause(clause: &str) -> Result<PlanStep, String> {
    let lower = clause.to_ascii_lowercase();
    let amount = find_amount(clause).ok_or_else(|| format!("No amount found in \"{clause}\"."))?;
    if lower.contains("spend") || lower.contains("spent") {
        let category = category_after_keywords(clause, &["from", "on", "against", "to"])
            .ok_or_else(|| format!("Name the category to spend from in \"{clause}\"."))?;
        return Ok(PlanStep::Spend {
            amount_cents: amount,
            category_query: category,
        });
    }
    if lower.contains("allocate") || lower.contains("allocation") {
        let category = category_after_keywords(clause, &["to", "for", "into"])
            .ok_or_else(|| format!("Name the category to allocate to in \"{clause}\"."))?;
        let pending = lower.contains("pending") || lower.contains("not yet transferred");
        return Ok(PlanStep::Allocate {
            amount_cents: amount,
            category_query: category,
            pending,
        });
    }
    if lower.contains("move")
        || lower.contains("receive")
        || lower.contains("received")
        || lower.contains("deposit")
        || lower.contains("inflow")
        || lower.contains(" in")
    {
        return Ok(PlanStep::Receive {
            amount_cents: amount,
        });
    }
    Err(format!(
        "Could not tell whether \"{clause}\" is a receipt, allocation, or spend."
    ))
}

fn category_after_keywords(clause: &str, keys: &[&str]) -> Option<String> {
    let lower = clause.to_ascii_lowercase();
    for key in keys {
        let needle = format!(" {key} ");
        if let Some(idx) = lower.rfind(&needle) {
            let mut rest = clause[idx + needle.len()..].trim().to_string();
            for stop in [" pending", " now", " transferred", " immediately"] {
                if let Some(cut) = rest.to_ascii_lowercase().find(stop) {
                    rest = rest[..cut].trim().to_string();
                }
            }
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

pub fn find_amount(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' || bytes[i].is_ascii_digit() {
            if let Some((cents, end)) = parse_amount_at(text, i) {
                if cents > 0 {
                    return Some(cents);
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    None
}

fn parse_amount_at(text: &str, start: usize) -> Option<(i64, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = start;
    if i < chars.len() && chars[i] == '$' {
        i += 1;
    }
    while i < chars.len() && chars[i] == ' ' {
        i += 1;
    }
    let num_start = i;
    let mut saw_digit = false;
    while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == ',' || chars[i] == '.') {
        if chars[i].is_ascii_digit() {
            saw_digit = true;
        }
        i += 1;
    }
    if !saw_digit {
        return None;
    }
    let raw: String = chars[num_start..i]
        .iter()
        .filter(|c| **c != ',')
        .collect();
    let mut value: f64 = raw.parse().ok()?;
    while i < chars.len() && chars[i] == ' ' {
        i += 1;
    }
    if i < chars.len() {
        let suffix: String = chars[i..]
            .iter()
            .take(8)
            .collect::<String>()
            .to_ascii_lowercase();
        if suffix.starts_with('k') {
            value *= 1_000.0;
            i += 1;
        } else if suffix.starts_with('m') {
            value *= 1_000_000.0;
            i += 1;
        } else if suffix.starts_with("thousand") {
            value *= 1_000.0;
            i += 8;
        } else if suffix.starts_with("million") {
            value *= 1_000_000.0;
            i += 7;
        }
    }
    let cents = (value * 100.0).round() as i64;
    Some((cents, i))
}

pub fn parse_money_input(text: &str) -> Result<i64, String> {
    find_amount(text).ok_or_else(|| "Enter a dollar amount.".into())
}

pub fn format_usd(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.abs();
    let dollars = abs / 100;
    let rem = abs % 100;
    let grouped = group_thousands(dollars);
    if rem == 0 {
        format!("{sign}${grouped}")
    } else {
        format!("{sign}${grouped}.{rem:02}")
    }
}

fn group_thousands(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn normalize_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn hashes_equal(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes()
        .zip(b.bytes())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

pub fn token_matches(token: &str) -> bool {
    hashes_equal(&sha256_hex(token), TOKEN_SHA256_HEX)
}

pub fn sha256_hex(input: &str) -> String {
    sha256(input.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn sha256(message: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (message.len() as u64) * 8;
    let mut data = message.to_vec();
    data.push(0x80);
    while (data.len() % 64) != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in data.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn state_to_json(state: &LedgerState) -> String {
    serde_json::json!({
        "ceiling_cents": state.ceiling_cents,
        "received_cents": state.received_cents,
        "data_source": state.data_source,
        "categories": state.categories.iter().map(|c| serde_json::json!({
            "id": c.id,
            "name": c.name,
            "target_cents": c.target_cents,
            "committed_cents": c.committed_cents,
            "spent_cents": c.spent_cents,
        })).collect::<Vec<_>>(),
        "pending": state.pending.iter().map(|p| serde_json::json!({
            "id": p.id,
            "category_id": p.category_id,
            "amount_cents": p.amount_cents,
            "note": p.note,
            "ts_ms": p.ts_ms,
        })).collect::<Vec<_>>(),
        "activity": state.activity.iter().map(|a| serde_json::json!({
            "id": a.id,
            "ts_ms": a.ts_ms,
            "kind": a.kind,
            "amount_cents": a.amount_cents,
            "category_id": a.category_id,
            "pending": a.pending,
            "note": a.note,
        })).collect::<Vec<_>>(),
    })
    .to_string()
}

pub fn state_from_json(text: &str) -> Result<LedgerState, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|_| "That file is not valid JSON.".to_string())?;
    let mut state = starter_state();
    state.ceiling_cents = value
        .get("ceiling_cents")
        .and_then(|v| v.as_i64())
        .unwrap_or(MASTER_CEILING_CENTS);
    state.received_cents = value
        .get("received_cents")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    state.data_source = value
        .get("data_source")
        .and_then(|v| v.as_str())
        .unwrap_or("manual")
        .to_string();
    if let Some(rows) = value.get("categories").and_then(|v| v.as_array()) {
        state.categories = rows
            .iter()
            .filter_map(|row| {
                Some(Category {
                    id: row.get("id")?.as_str()?.to_string(),
                    name: row.get("name")?.as_str()?.to_string(),
                    target_cents: row.get("target_cents")?.as_i64()?,
                    committed_cents: row.get("committed_cents").and_then(|v| v.as_i64()).unwrap_or(0),
                    spent_cents: row.get("spent_cents").and_then(|v| v.as_i64()).unwrap_or(0),
                })
            })
            .collect();
    }
    if state.categories.is_empty() {
        return Err("Import is missing categories.".into());
    }
    state.pending = value
        .get("pending")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some(PendingAllocation {
                        id: row.get("id")?.as_str()?.to_string(),
                        category_id: row.get("category_id")?.as_str()?.to_string(),
                        amount_cents: row.get("amount_cents")?.as_i64()?,
                        note: row
                            .get("note")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        ts_ms: row.get("ts_ms").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    state.activity = value
        .get("activity")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some(Activity {
                        id: row.get("id")?.as_str()?.to_string(),
                        ts_ms: row.get("ts_ms").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        kind: row.get("kind")?.as_str()?.to_string(),
                        amount_cents: row.get("amount_cents").and_then(|v| v.as_i64()).unwrap_or(0),
                        category_id: row
                            .get("category_id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
                        pending: row.get("pending").and_then(|v| v.as_bool()).unwrap_or(false),
                        note: row
                            .get("note")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(state)
}

pub fn activity_csv(state: &LedgerState) -> String {
    let mut out = String::from("timestamp_ms,kind,amount,category,pending,note\n");
    for row in state.activity.iter().rev() {
        let category = row
            .category_id
            .as_ref()
            .and_then(|id| state.find_category(id))
            .map(|c| c.name.as_str())
            .unwrap_or("");
        out.push_str(&format!(
            "{},{},{},{},{},{}\n",
            row.ts_ms as i64,
            csv_escape(&row.kind),
            format_usd(row.amount_cents),
            csv_escape(category),
            row.pending,
            csv_escape(&row.note)
        ));
    }
    out
}

fn csv_escape(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

pub fn ledger_token_from_location(hash: &str, pathname: &str) -> Option<String> {
    if let Some(token) = token_from_route(hash.trim_start_matches('#')) {
        return Some(token);
    }
    token_from_route(pathname.trim_start_matches('/'))
}

fn token_from_route(route: &str) -> Option<String> {
    let route = route.trim_matches('/');
    let mut parts = route.split('/');
    let head = parts.next()?.to_ascii_lowercase();
    // "treasury" is the public-facing route; "ledger" stays as an alias.
    if head != "ledger" && head != "treasury" {
        return None;
    }
    let token = parts.next().unwrap_or("").trim();
    if token.is_empty() {
        Some(String::new())
    } else {
        Some(token.to_string())
    }
}

pub fn is_ledger_route(hash: &str, pathname: &str) -> bool {
    ledger_token_from_location(hash, pathname).is_some()
}

#[cfg(test)]
mod route_tests {
    use super::{is_ledger_route, ledger_token_from_location};

    #[test]
    fn ledger_routes_match() {
        assert!(is_ledger_route("#ledger", "/"));
        assert!(is_ledger_route("", "/ledger"));
        assert_eq!(ledger_token_from_location("#ledger/abc", "/"), Some("abc".to_string()));
        assert_eq!(ledger_token_from_location("", "/ledger/abc"), Some("abc".to_string()));
        assert_eq!(ledger_token_from_location("#ledger", "/"), Some(String::new()));
    }

    #[test]
    fn treasury_routes_match() {
        assert!(is_ledger_route("#treasury", "/"));
        assert!(is_ledger_route("", "/treasury"));
        assert!(is_ledger_route("", "/treasury/"));
        assert!(is_ledger_route("#Treasury", "/"));
        assert_eq!(ledger_token_from_location("#treasury/abc", "/"), Some("abc".to_string()));
        assert_eq!(ledger_token_from_location("", "/treasury/abc"), Some("abc".to_string()));
        assert_eq!(ledger_token_from_location("#treasury", "/"), Some(String::new()));
    }

    #[test]
    fn public_routes_do_not_match() {
        assert!(!is_ledger_route("", "/"));
        assert!(!is_ledger_route("#home", "/"));
        assert!(!is_ledger_route("#documents", "/"));
        assert!(!is_ledger_route("#contact", "/"));
        assert!(!is_ledger_route("#treasuryx", "/"));
        assert!(!is_ledger_route("", "/treasuryx"));
    }
}
