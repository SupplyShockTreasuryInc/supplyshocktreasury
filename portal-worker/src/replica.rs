//! Primary D1 plus cross-region backup (DB_BACKUP).
//!
//! Reads go to the primary database and automatically fall back to the backup
//! if the primary errors. Writes go to the primary first; after a successful
//! primary write, the same statement is replayed on the backup. A backup
//! failure never fails the request.

use worker::*;
use wasm_bindgen::JsValue;

pub struct Db {
    primary: D1Database,
    backup: Option<D1Database>,
}

impl Db {
    pub fn open(env: &Env) -> Result<Self> {
        let primary = env.d1("DB")?;
        let backup = env.d1("DB_BACKUP").ok();
        Ok(Self { primary, backup })
    }

    pub fn primary(&self) -> &D1Database {
        &self.primary
    }

    pub fn backup(&self) -> Option<&D1Database> {
        self.backup.as_ref()
    }

    pub fn prepare(&self, query: impl Into<String>) -> Stmt<'_> {
        Stmt {
            db: self,
            sql: query.into(),
            args: Vec::new(),
        }
    }
}

pub struct Stmt<'a> {
    db: &'a Db,
    sql: String,
    args: Vec<JsValue>,
}

fn is_read(sql: &str) -> bool {
    let head = sql.trim_start().get(..6).unwrap_or("").to_ascii_uppercase();
    head.starts_with("SELECT") || head.starts_with("WITH")
}

impl<'a> Stmt<'a> {
    pub fn bind(mut self, values: &[JsValue]) -> Result<Self> {
        self.args = values.to_vec();
        Ok(self)
    }

    fn statement_on(&self, db: &D1Database) -> Result<D1PreparedStatement> {
        let stmt = db.prepare(self.sql.clone());
        if self.args.is_empty() {
            Ok(stmt)
        } else {
            stmt.bind(&self.args)
        }
    }

    async fn read_all_from(&self, db: &D1Database) -> Result<D1Result> {
        self.statement_on(db)?.all().await
    }

    pub async fn all(&self) -> Result<D1Result> {
        match self.read_all_from(self.db.primary()).await {
            Ok(result) => Ok(result),
            Err(err) => {
                if let Some(backup) = self.db.backup() {
                    if let Ok(result) = self.read_all_from(backup).await {
                        console_warn!("primary D1 read failed; served from DB_BACKUP");
                        return Ok(result);
                    }
                }
                Err(err)
            }
        }
    }

    pub async fn first<T>(&self, col_name: Option<&str>) -> Result<Option<T>>
    where
        T: for<'de> serde::Deserialize<'de>,
    {
        let primary = self.statement_on(self.db.primary())?;
        match primary.first::<T>(col_name).await {
            Ok(value) => Ok(value),
            Err(err) => {
                if let Some(backup) = self.db.backup() {
                    if let Ok(stmt) = self.statement_on(backup) {
                        if let Ok(value) = stmt.first::<T>(col_name).await {
                            console_warn!("primary D1 read failed; served from DB_BACKUP");
                            return Ok(value);
                        }
                    }
                }
                Err(err)
            }
        }
    }

    pub async fn run(&self) -> Result<D1Result> {
        if is_read(&self.sql) {
            return self.all().await;
        }
        let result = self.statement_on(self.db.primary())?.run().await?;
        if let Some(backup) = self.db.backup() {
            match self.statement_on(backup) {
                Ok(stmt) => {
                    if stmt.run().await.is_err() {
                        console_warn!("DB_BACKUP mirror write failed; nightly reconcile will repair it");
                    }
                }
                Err(_) => {
                    console_warn!("DB_BACKUP mirror prepare failed; nightly reconcile will repair it");
                }
            }
        }
        Ok(result)
    }
}
