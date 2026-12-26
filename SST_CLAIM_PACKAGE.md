# SST Claim Package

Internal owner checklist for XRPSCAN display-name submission, Google Search Console re-indexing, and post-deploy verification. This file stays at the repository root and is not published with the GitHub Pages site.

## 1. XRPSCAN Display-Name Submission (Copy-Paste Ready)

Form link: `https://docs.google.com/forms/d/e/1FAIpQLSexZkEn9A6rOcfxFDYIIB-Dp5hgE4z0qsmmNeiEkk6s2b2paQ/viewform`

All six fields pre-filled cleanly as copy-paste text for the SST Issuer Account:

- Account address: `rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA`
- Account Name: `Supply Shock Treasury, Inc.`
- Domain: `supplyshocktreasury.com`
- X/Twitter handle: `@SupplyShockTR`
- Additional information: `Official SST token issuer on the XRP Ledger (12,500,000 fixed supply, RequireAuth and Allow Trust Line Clawback enabled, Regulation D Rule 506(c) restricted securities for verified accredited investors). Two-way domain link verified via https://supplyshocktreasury.com/.well-known/xrp-ledger.toml.`
- Your email address: `cfo@supplyshocktreasury.com`

### PENDING — Treasurer XRP Account Entry (Waiting on Owner's `r`-Address)

**FLAG:** The Treasurer XRP account `r`-address is not yet known and is **not** currently listed as an active account in `public/.well-known/xrp-ledger.toml` (only a commented-out placeholder block is in place so the live TOML remains valid with no guessed address).

Once you provide the Treasurer's XRP `r`-address, we will uncomment and insert it into `public/.well-known/xrp-ledger.toml` and you can submit this second XRPSCAN well-known account entry:

- Account address: `[PENDING — OWNER TO PROVIDE TREASURER r-ADDRESS]`
- Account Name: `Supply Shock Treasury, Inc. — Treasurer Account`
- Domain: `supplyshocktreasury.com`
- X/Twitter handle: `@SupplyShockTR`
- Additional information: `Supply Shock Treasury, Inc. Treasurer account. Listed in https://supplyshocktreasury.com/.well-known/xrp-ledger.toml.`
- Your email address: `cfo@supplyshocktreasury.com`

## 2. Updated `xrp-ledger.toml` (Plain-Text Copy for Diffing)

Exact full plain-text contents of `public/.well-known/xrp-ledger.toml` (including the commented-out pending Treasurer block):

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

# PENDING: Paste the Treasurer's XRP r-address on the line below and remove the leading '#'
[[ACCOUNTS]]
# address = "rXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
name = "Treasurer"
role = "treasurer"
desc = "Supply Shock Treasury, Inc. Treasurer account. Contact: cfo@supplyshocktreasury.com."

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

## 3. Google Search Console Re-Indexing Steps (Manual)

Google Search Console is not connected to this bot, and Google's Search Console API does not expose a "Request Indexing" button — that step must be clicked in your browser:

1. Open [Google Search Console](https://search.google.com/search-console) signed in as the Google account that verified `supplyshocktreasury.com` (two `google-site-verification` DNS TXT records are already live on the domain).
2. Select the `supplyshocktreasury.com` property in the top-left property picker.
3. Click the **URL Inspection** search bar at the top of the page.
4. Paste `https://supplyshocktreasury.com/` and press **Enter**.
5. Click **Test Live URL** (optional, confirms Googlebot sees the new prerendered headings, favicons, and `Last verified: December 26, 2026`).
6. Click **Request Indexing** and wait for the `"Indexing requested"` confirmation dialog.

## 4. Remaining Manual Steps Checklist

- Provide the Treasurer's XRP account address (`r`-address) so we can uncomment and push the Treasurer `[[ACCOUNTS]]` entry in `public/.well-known/xrp-ledger.toml` and generate its pre-filled XRPSCAN submission link with `cfo@supplyshocktreasury.com`.
- Run **URL Inspection -> Request Indexing** for `https://supplyshocktreasury.com/` in Google Search Console (Section 3 above).
- Wait for XRPSCAN manual review of the submitted SST Issuer Account (`rGwxNtKCdveb5h57cS6d8ZodYGsDSu9dMA`) display-name request.
- Optionally submit an XRPSCAN entry for the RLUSD subscription receivable account (`rGbpCC4eukTzXzPY2ivXWiKKv4rjKwGyEj`).
