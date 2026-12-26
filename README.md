# Supply Shock Treasury — GitHub Pages site

Static Leptos (CSR) + Trunk site for `supplyshocktreasury.com`.

`index.html` includes a semantic homepage shell so crawlers can read the offering copy before the WASM bundle mounts. On load, the app removes `#sst-static-shell` and renders the interactive page.

## Local

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
trunk serve --open
```

## Production build

```bash
trunk build --release
```

Output is in `dist/`. GitHub Actions deploys that folder to GitHub Pages on every push to `main`.

## Pages setup

1. Repo Settings → Pages → Source: GitHub Actions.
2. Custom domain: `supplyshocktreasury.com` (CNAME is already in `public/CNAME`).
3. Point the domain’s A/AAAA or CNAME records at GitHub Pages.

## On-chain files

- `public/.well-known/xrp-ledger.toml` is served at `https://supplyshocktreasury.com/.well-known/xrp-ledger.toml`.
- Logo is `public/sts-logo.png`.
