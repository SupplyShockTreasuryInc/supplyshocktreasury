//! Sanctions screening against OFAC SDN, FBI IC3, and the manual D1 blocklist.

use crate::validate::normalize_address;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct SeedFile {
    pub entries: Vec<SeedEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SeedEntry {
    pub address: String,
    pub source_list: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchHit {
    pub address: String,
    pub source_list: String,
}

#[derive(Debug, Default, Clone)]
pub struct WatchIndex {
    by_norm: HashMap<String, Vec<String>>,
}

impl WatchIndex {
    pub fn insert(&mut self, address: &str, source_list: &str) {
        let key = normalize_address(address);
        let list = self.by_norm.entry(key).or_default();
        if !list.iter().any(|s| s == source_list) {
            list.push(source_list.to_string());
        }
    }

    pub fn screen(&self, address: &str) -> Option<WatchHit> {
        let key = normalize_address(address);
        self.by_norm.get(&key).and_then(|sources| {
            sources.first().map(|source| WatchHit {
                address: address.trim().to_string(),
                source_list: source.clone(),
            })
        })
    }
}

pub fn load_seed(json: &str) -> WatchIndex {
    let mut index = WatchIndex::default();
    if let Ok(seed) = serde_json::from_str::<SeedFile>(json) {
        for entry in seed.entries {
            index.insert(&entry.address, &entry.source_list);
        }
    }
    index
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FreezeDecision {
    Clear,
    Freeze { source_list: String },
}

pub fn decide(index: &WatchIndex, address: &str) -> FreezeDecision {
    match index.screen(address) {
        Some(hit) => FreezeDecision::Freeze {
            source_list: hit.source_list,
        },
        None => FreezeDecision::Clear,
    }
}

/// Owner-only clearance. Other roles cannot lift a freeze.
pub fn can_clear(role: &str, current_status: &str) -> bool {
    role == "owner" && current_status == "FROZEN_SANCTIONS"
}

pub fn after_clear_status() -> &'static str {
    "CLEARED"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screens_seeded_xrp_ofac_address() {
        let seed = include_str!("../data/watchlist_seed.json");
        let index = load_seed(seed);
        let hit = index.screen("rnXyVQzgxZe7TR1EPzTkGj2jxH4LMJYh66");
        assert_eq!(hit.unwrap().source_list, "OFAC_SDN");
        assert!(index.screen("rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA").is_none());
    }

    #[test]
    fn freeze_and_owner_clearance() {
        let mut index = WatchIndex::default();
        index.insert("rBadWallet111111111111111111111", "MANUAL_BLOCKLIST");
        match decide(&index, "rBadWallet111111111111111111111") {
            FreezeDecision::Freeze { source_list } => {
                assert_eq!(source_list, "MANUAL_BLOCKLIST");
            }
            FreezeDecision::Clear => panic!("expected freeze"),
        }
        assert!(can_clear("owner", "FROZEN_SANCTIONS"));
        assert!(!can_clear("cfo", "FROZEN_SANCTIONS"));
        assert!(!can_clear("staff", "FROZEN_SANCTIONS"));
        assert_eq!(after_clear_status(), "CLEARED");
    }
}
