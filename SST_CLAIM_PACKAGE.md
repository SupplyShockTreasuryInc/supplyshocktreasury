# SST Claim Package

Internal owner checklist for XRPSCAN display-name submission and post-deploy verification. This file stays at the repository root and is not published with the GitHub Pages site.

## 1. XRPSCAN Display-Name Submission (Copy-Paste Ready)

Form link: `https://docs.google.com/forms/d/e/1FAIpQLSexZkEn9A6rOcfxFDYIIB-Dp5hgE4z0qsmmNeiEkk6s2b2paQ/viewform`

All six fields pre-filled cleanly as copy-paste text:

- Account address: `rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA`
- Account Name: `Supply Shock Treasury, Inc.`
- Domain: `supplyshocktreasury.com`
- X/Twitter handle: `@SupplyShockTR`
- Additional information: `Official SST token issuer on the XRP Ledger (12,500,000 fixed supply, RequireAuth and Allow Trust Line Clawback enabled, Regulation D Rule 506(c) restricted securities for verified accredited investors). Two-way domain link verified via https://supplyshocktreasury.com/.well-known/xrp-ledger.toml.`
- Your email address: `cfo@supplyshocktreasury.com`

### CFO Well-Known Account Entry — Action Needed

**FLAG:** No CFO XRP account address is currently listed in `public/.well-known/xrp-ledger.toml` (only the Official SST Issuer Account `rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA`, the Company Account `rsJqkPMsVRs9yvejsaoXXe9R48JuPAvdyz`, and the RLUSD Subscription Receivable Account `rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj` are listed). Before submitting a CFO entry under XRPSCAN's "submit information about well-known XRP accounts" form, provide the CFO's XRP account address (`r`-address) and use `cfo@supplyshocktreasury.com` as the contact email.

## 2. Updated `xrp-ledger.toml` (Plain-Text Copy for Diffing)

Exact full plain-text contents of the updated `/.well-known/xrp-ledger.toml`:

```toml
[METADATA]
modified = 2026-12-26T00:00:00.000Z
name = "Supply Shock Treasury, Inc."
description = "Florida for-profit corporation. Issuer of the SST token on the XRP Ledger. Regulation D, Rule 506(c). Verified accredited investors only."

[[ACCOUNTS]]
address = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA"
name = "Official SST Issuer Account"
desc = "Dedicated SST issuer account. RequireAuth and Allow Trust Line Clawback enabled. Signing key held in dedicated offline cold storage."

[[ACCOUNTS]]
address = "rsJqkPMsVRs9yvejsaoXXe9R48JuPAvdyz"
name = "Company Account"
desc = "Company account listed by Supply Shock Treasury, Inc."

[[ACCOUNTS]]
address = "rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj"
name = "RLUSD Subscription Receivable Account"
desc = "Subscriptions are accepted solely in RLUSD to this account. No destination tag is required unless the Company later gives written instructions."

[[TOKENS]]
issuer = "rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA"
currency = "SST"
name = "SST"
desc = "Non-voting contractual economic participation units of Supply Shock Treasury, Inc. Fixed supply 12,500,000. Restricted securities. Not listed on any public exchange or DEX."
icon = "https://supplyshocktreasury.com/sts-logo.png"

[[TOKENS.URLS]]
url = "https://supplyshocktreasury.com"
type = "website"
title = "Official Website"

[[TOKENS.URLS]]
url = "https://supplyshocktreasury.com/#documents"
type = "document"
title = "Documents & Disclosures"

[[TOKENS.URLS]]
url = "https://x.com/SupplyShockTR"
type = "social"
title = "X (@SupplyShockTR)"
```

## 3. Remaining Manual Steps Checklist

- Submit the XRPSCAN Google Form above from your computer (no wallet transaction signing required), using `cfo@supplyshocktreasury.com` as the contact email.
- Provide the CFO's XRP account address (`r`-address) if you also want to submit a well-known account entry for it on XRPSCAN (and add it to `public/.well-known/xrp-ledger.toml` if it is separate from the three accounts above).
- Optionally submit a second XRPSCAN entry for the RLUSD subscription receivable account (`rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj`).
- Verify the live post-deploy checks once GitHub Pages finishes building: `curl` check for prerendered section headings, multi-size favicon links, OG/Twitter tags (`sts-logo.png`), `"Last verified: December 26, 2026"` trust signal, and `/.well-known/xrp-ledger.toml` (`HTTP 200`, valid TOML, `Access-Control-Allow-Origin: *`, and `[[TOKENS.URLS]]`).
- Request re-indexing in Google Search Console (URL Inspection -> Request Indexing for `https://supplyshocktreasury.com/`) after the prerendered HTML is live so Google picks up the new static headings and share metadata faster.
