-- Private portal + application firewall. Additive only.
-- Apply locally first. Do not apply to production D1 until the owner says go live.

CREATE TABLE IF NOT EXISTS investors (
  id               TEXT PRIMARY KEY,
  full_name        TEXT NOT NULL,
  email            TEXT NOT NULL,
  closing_date     TEXT NOT NULL,              -- YYYY-MM-DD, date of full payment (PPM §3.3)
  unlock_date      TEXT NOT NULL,              -- closing_date + 12 calendar months
  sst_amount       TEXT NOT NULL,
  tranche          INTEGER,
  wallet_address   TEXT,
  token_hash       TEXT NOT NULL UNIQUE,
  status           TEXT NOT NULL DEFAULT 'active', -- active | revoked | FROZEN_SANCTIONS
  freeze_id        TEXT,
  created_at       TEXT NOT NULL,
  revoked_at       TEXT,
  updated_at       TEXT NOT NULL,
  token_rotated_at TEXT
);

CREATE INDEX IF NOT EXISTS investors_email ON investors(email);
CREATE INDEX IF NOT EXISTS investors_status ON investors(status);
CREATE INDEX IF NOT EXISTS investors_wallet ON investors(wallet_address);

CREATE TABLE IF NOT EXISTS portal_audit_log (
  id          TEXT PRIMARY KEY,
  actor       TEXT NOT NULL,
  role        TEXT NOT NULL,
  action      TEXT NOT NULL,
  target      TEXT NOT NULL DEFAULT '',
  summary     TEXT NOT NULL DEFAULT '',
  client_ip   TEXT NOT NULL DEFAULT '',
  created_at  TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS portal_audit_created ON portal_audit_log(created_at);
CREATE INDEX IF NOT EXISTS portal_audit_action ON portal_audit_log(action);

CREATE TABLE IF NOT EXISTS sanctions_watchlist (
  id           TEXT PRIMARY KEY,
  address      TEXT NOT NULL,
  address_norm TEXT NOT NULL,
  source_list  TEXT NOT NULL, -- OFAC_SDN | FBI_IC3 | MANUAL_BLOCKLIST
  label        TEXT NOT NULL DEFAULT '',
  created_at   TEXT NOT NULL,
  created_by   TEXT NOT NULL DEFAULT 'system'
);

CREATE UNIQUE INDEX IF NOT EXISTS sanctions_watchlist_norm_source
  ON sanctions_watchlist(address_norm, source_list);
CREATE INDEX IF NOT EXISTS sanctions_watchlist_norm ON sanctions_watchlist(address_norm);

CREATE TABLE IF NOT EXISTS sanctions_log (
  id              TEXT PRIMARY KEY,
  wallet_address  TEXT NOT NULL,
  direction       TEXT NOT NULL, -- inbound | outbound
  source_list     TEXT NOT NULL,
  endpoint        TEXT NOT NULL,
  actor           TEXT NOT NULL,
  client_ip       TEXT NOT NULL,
  investor_id     TEXT,
  transfer_id     TEXT,
  status          TEXT NOT NULL DEFAULT 'FROZEN_SANCTIONS', -- FROZEN_SANCTIONS | CLEARED
  created_at      TEXT NOT NULL,
  cleared_at      TEXT,
  cleared_by      TEXT
);

CREATE INDEX IF NOT EXISTS sanctions_log_status ON sanctions_log(status);
CREATE INDEX IF NOT EXISTS sanctions_log_wallet ON sanctions_log(wallet_address);

CREATE TABLE IF NOT EXISTS rate_limits (
  key  TEXT NOT NULL,
  ts   INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS rate_limits_key_ts ON rate_limits(key, ts);

CREATE TABLE IF NOT EXISTS portal_documents (
  id            TEXT PRIMARY KEY,
  filename      TEXT NOT NULL,
  content_type  TEXT NOT NULL,
  size_bytes    INTEGER NOT NULL,
  r2_key        TEXT NOT NULL,
  uploaded_by   TEXT NOT NULL,
  uploaded_role TEXT NOT NULL,
  created_at    TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS chat_messages (
  id           TEXT PRIMARY KEY,
  sender_role  TEXT NOT NULL,
  sender_name  TEXT NOT NULL,
  sender_title TEXT NOT NULL,
  sender_photo TEXT NOT NULL DEFAULT '',
  body         TEXT NOT NULL,
  created_at   TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS chat_messages_created ON chat_messages(created_at);

CREATE TABLE IF NOT EXISTS timesheets (
  id                 TEXT PRIMARY KEY,
  worker_name        TEXT NOT NULL,
  worker_age         INTEGER NOT NULL DEFAULT 16,
  login_at           TEXT NOT NULL,
  logout_at          TEXT,
  duration_minutes   INTEGER,
  school_day         INTEGER NOT NULL DEFAULT 0,
  next_day_school    INTEGER NOT NULL DEFAULT 0,
  compliance_status  TEXT NOT NULL DEFAULT 'ok', -- ok | review
  compliance_flags   TEXT NOT NULL DEFAULT '[]',
  edited_by          TEXT,
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS timesheets_login ON timesheets(login_at);

CREATE TABLE IF NOT EXISTS portal_settings (
  key         TEXT PRIMARY KEY,
  value       TEXT NOT NULL,
  updated_at  TEXT NOT NULL,
  updated_by  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS portal_transfers (
  id              TEXT PRIMARY KEY,
  investor_id     TEXT,
  wallet_address  TEXT NOT NULL,
  direction       TEXT NOT NULL,
  amount          TEXT NOT NULL,
  status          TEXT NOT NULL, -- pending | FROZEN_SANCTIONS | cleared | blocked
  freeze_id       TEXT,
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL
);
