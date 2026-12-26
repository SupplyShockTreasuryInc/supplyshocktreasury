//! SST private portal Worker library.
//! Pure firewall, validation, sanctions, RBAC, and timesheet logic lives here so
//! `cargo test` can run on the native target. The Cloudflare fetch handler is
//! compiled only for wasm32.

pub mod alabama;
pub mod dates;
pub mod firewall;
pub mod models;
pub mod portal_auth;
pub mod rate_limit;
pub mod rbac;
pub mod sanctions;
pub mod tokens;
pub mod validate;

#[cfg(target_arch = "wasm32")]
mod replica;
#[cfg(target_arch = "wasm32")]
mod runtime;

pub const WATCHLIST_SEED: &str = include_str!("../data/watchlist_seed.json");
pub const PRIVATE_LINK_PREFIX: &str = "https://supplyshocktreasury.com/#investor/";
pub const ISSUER: &str = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA";
