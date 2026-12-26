# SST portal Worker (gated)

Standalone Rust Cloudflare Worker for the private Supply Shock Treasury portal.

This crate is **not** part of the GitHub Pages frontend build. Plain `trunk build --release` at the repo root does not compile or publish any of this code.

## What it does

- Exact `(method, path)` allowlist. Anything else returns `404 {"error":"not_found"}`.
- Per-IP sliding-window rate limit keyed on `CF-Connecting-IP`, stored in D1 `rate_limits`.
- Strict JSON validation (`deny_unknown_fields`, content-type, size caps).
- Sanctions screening on inbound and outbound wallets (OFAC SDN, FBI IC3, manual D1 blocklist). A match freezes the record, writes `sanctions_log`, and emails the owner through Resend. Only the `owner` role can clear a freeze.
- Privileged audit log: actor, role, action, target, summary, IP, UTC timestamp.
- Portal API: investors, token links, documents (R2), chat, timesheets, settings, read-only Mercury, payer lookup, Grok assistant proxy.

## Local checks (no deploy)

```bash
cd portal-worker
cargo test
cargo check --target wasm32-unknown-unknown
```

Copy `wrangler.toml.example` to `wrangler.toml` only for local `wrangler dev`. Do not deploy, and do not apply the D1 migration to remote `DB_Intake`, until the owner says go.

## Secrets (never commit)

`RESEND_API_KEY`, `MERCURY_API_TOKEN`, `GROK_API_KEY`, `PORTAL_OWNER_TOKEN`, `PORTAL_CFO_TOKEN`, `PORTAL_STAFF_TOKEN`.
