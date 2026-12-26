-- Portal username/password accounts, sessions, and WebAuthn passkeys. Additive only.

CREATE TABLE IF NOT EXISTS portal_users (
  id               TEXT PRIMARY KEY,
  username         TEXT NOT NULL UNIQUE,
  display_name     TEXT NOT NULL,
  email            TEXT,
  role             TEXT NOT NULL,
  can_use_terminal INTEGER NOT NULL DEFAULT 0,
  can_customize    INTEGER NOT NULL DEFAULT 0,
  password_hash    TEXT,
  password_salt    TEXT,
  password_set     INTEGER NOT NULL DEFAULT 0,
  active           INTEGER NOT NULL DEFAULT 1,
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS portal_sessions (
  token_hash   TEXT PRIMARY KEY,
  user_id      TEXT NOT NULL,
  expires_at   TEXT NOT NULL,
  created_at   TEXT NOT NULL,
  last_seen_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS portal_sessions_user ON portal_sessions(user_id);

CREATE TABLE IF NOT EXISTS portal_passkeys (
  credential_id      TEXT PRIMARY KEY,
  user_id            TEXT NOT NULL,
  public_key_spki_b64 TEXT NOT NULL,
  alg                INTEGER NOT NULL,
  sign_count         INTEGER NOT NULL DEFAULT 0,
  label              TEXT,
  created_at         TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS portal_passkeys_user ON portal_passkeys(user_id);

CREATE TABLE IF NOT EXISTS portal_webauthn_challenges (
  challenge  TEXT PRIMARY KEY,
  user_id    TEXT,
  kind       TEXT NOT NULL,
  expires_at TEXT NOT NULL,
  created_at TEXT NOT NULL
);

-- Seed ONLY the CFO account, pending first-time password setup.
INSERT OR IGNORE INTO portal_users
  (id, username, display_name, email, role, can_use_terminal, can_customize, password_hash, password_salt, password_set, active, created_at, updated_at)
VALUES
  ('usr_cfo', 'cfo', 'CFO', 'cfo@supplyshocktreasury.com', 'owner', 1, 0, NULL, NULL, 0, 1, '2026-12-26T22:30:00.000Z', '2026-12-26T22:30:00.000Z');
