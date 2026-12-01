use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::Utc;
use serde_json::Value;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use tracing::info;

use crate::models::{
    AgentModelConfig, NewsArticle, NewsDigest, ResearchJob, ResearchReport, ResearchReportSummary,
    ResearchSection, ResearchStageStatus, SettingsResponse, StockSnapshotRow,
    UpdateSettingsRequest, WatchlistItem,
};

#[derive(Clone)]
pub struct Database {
    pool: SqlitePool,
}

pub struct EnvDefaults {
    pub llm_base_url: String,
    pub llm_api_key: String,
    pub llm_model: String,
    pub sec_user_agent: String,
    pub news_refresh_hours: i64,
    pub agent_models: AgentModelConfig,
}

impl EnvDefaults {
    pub fn from_env() -> Self {
        Self {
            llm_base_url: std::env::var("LLM_BASE_URL").unwrap_or_default(),
            llm_api_key: std::env::var("LLM_API_KEY").unwrap_or_default(),
            llm_model: std::env::var("LLM_MODEL").unwrap_or_else(|_| "auto".to_string()),
            sec_user_agent: std::env::var("SEC_USER_AGENT").unwrap_or_else(|_| {
                "BellwetherResearch/0.1 (research@bellwether.local)".to_string()
            }),
            news_refresh_hours: std::env::var("NEWS_REFRESH_HOURS")
                .ok()
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|&h| h >= 1)
                .unwrap_or(24),
            agent_models: AgentModelConfig {
                business_moat: std::env::var("LLM_MODEL_BUSINESS_MOAT")
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                financial_valuation: std::env::var("LLM_MODEL_FINANCIAL_VALUATION")
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                risk_bear: std::env::var("LLM_MODEL_RISK_BEAR")
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                news_catalyst: std::env::var("LLM_MODEL_NEWS_CATALYST")
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                chief_editor: std::env::var("LLM_MODEL_CHIEF_EDITOR")
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                news_summarizer: std::env::var("LLM_MODEL_NEWS_SUMMARIZER")
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
            },
        }
    }
}

impl Database {
    pub async fn connect(database_url: &str, defaults: &EnvDefaults) -> Result<Self> {
        ensure_sqlite_parent_dir(database_url)?;

        let options = SqliteConnectOptions::from_str(database_url)
            .with_context(|| format!("Invalid DATABASE_URL: {database_url}"))?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(15))
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(options)
            .await
            .with_context(|| format!("Failed to connect to SQLite database at {database_url}"))?;

        let db = Self { pool };
        db.run_migrations().await?;
        db.seed_default_settings(defaults).await?;
        info!("SQLite database initialized at {}", database_url);
        Ok(db)
    }

    async fn run_migrations(&self) -> Result<()> {
        let statements = [
            r#"
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS watchlist (
                ticker TEXT PRIMARY KEY,
                company_name TEXT NOT NULL,
                cik TEXT,
                sector TEXT,
                category TEXT NOT NULL DEFAULT 'watchlist',
                shares_owned REAL,
                avg_cost REAL,
                notes TEXT,
                cached_price REAL,
                cached_change_pct REAL,
                cached_market_cap REAL,
                updated_at TEXT NOT NULL
            )
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS stock_snapshots (
                ticker TEXT PRIMARY KEY,
                overview_json TEXT,
                financials_json TEXT,
                valuation_json TEXT,
                updated_at TEXT NOT NULL
            )
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS research_jobs (
                id TEXT PRIMARY KEY,
                ticker TEXT NOT NULL,
                status TEXT NOT NULL,
                current_stage TEXT NOT NULL,
                progress_pct INTEGER NOT NULL DEFAULT 0,
                stages_json TEXT NOT NULL,
                report_id TEXT,
                error TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )
            "#,
            r#"
            CREATE INDEX IF NOT EXISTS idx_research_jobs_ticker_created
            ON research_jobs(ticker, created_at DESC)
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS research_reports (
                id TEXT PRIMARY KEY,
                ticker TEXT NOT NULL,
                company_name TEXT NOT NULL,
                created_at TEXT NOT NULL,
                model_used TEXT NOT NULL,
                verdict TEXT NOT NULL,
                conviction TEXT NOT NULL,
                fair_value_estimate REAL,
                current_price_at_report REAL,
                upside_pct REAL,
                executive_summary TEXT NOT NULL,
                sections_json TEXT NOT NULL,
                markdown_report TEXT NOT NULL,
                financial_snapshot_json TEXT,
                valuation_snapshot_json TEXT
            )
            "#,
            r#"
            CREATE INDEX IF NOT EXISTS idx_research_reports_ticker_created
            ON research_reports(ticker, created_at DESC)
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS news_articles (
                id TEXT PRIMARY KEY,
                ticker TEXT NOT NULL,
                title TEXT NOT NULL,
                source TEXT NOT NULL,
                url TEXT NOT NULL UNIQUE,
                published_at TEXT,
                raw_snippet TEXT,
                ai_highlight TEXT,
                sentiment TEXT,
                materiality TEXT,
                category TEXT,
                created_at TEXT NOT NULL
            )
            "#,
            r#"
            CREATE INDEX IF NOT EXISTS idx_news_articles_ticker_pub
            ON news_articles(ticker, published_at DESC, created_at DESC)
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS news_digests (
                id TEXT PRIMARY KEY,
                ticker TEXT NOT NULL,
                digest_date TEXT NOT NULL,
                summary TEXT NOT NULL,
                sentiment TEXT NOT NULL,
                key_takeaways_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                UNIQUE(ticker, digest_date)
            )
            "#,
            r#"
            CREATE INDEX IF NOT EXISTS idx_news_digests_ticker_date
            ON news_digests(ticker, digest_date DESC)
            "#,
        ];

        for stmt in statements {
            sqlx::query(stmt).execute(&self.pool).await?;
        }
        Ok(())
    }

    async fn seed_default_settings(&self, defaults: &EnvDefaults) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let pairs = [
            ("llm_base_url", defaults.llm_base_url.as_str()),
            ("llm_api_key", defaults.llm_api_key.as_str()),
            ("llm_model", defaults.llm_model.as_str()),
            ("sec_user_agent", defaults.sec_user_agent.as_str()),
            (
                "llm_model_business_moat",
                defaults.agent_models.business_moat.as_str(),
            ),
            (
                "llm_model_financial_valuation",
                defaults.agent_models.financial_valuation.as_str(),
            ),
            (
                "llm_model_risk_bear",
                defaults.agent_models.risk_bear.as_str(),
            ),
            (
                "llm_model_news_catalyst",
                defaults.agent_models.news_catalyst.as_str(),
            ),
            (
                "llm_model_chief_editor",
                defaults.agent_models.chief_editor.as_str(),
            ),
            (
                "llm_model_news_summarizer",
                defaults.agent_models.news_summarizer.as_str(),
            ),
        ];

        for (key, value) in pairs {
            sqlx::query(
                "INSERT OR IGNORE INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)",
            )
            .bind(key)
            .bind(value)
            .bind(&now)
            .execute(&self.pool)
            .await?;

            // If DB has an empty value and env provides a non-empty value, hydrate it
            if !value.is_empty() {
                sqlx::query(
                    "UPDATE settings SET value = ?1, updated_at = ?2 WHERE key = ?3 AND value = ''",
                )
                .bind(value)
                .bind(&now)
                .bind(key)
                .execute(&self.pool)
                .await?;
            }
        }

        let hours_str = defaults.news_refresh_hours.to_string();
        sqlx::query("INSERT OR IGNORE INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)")
            .bind("news_refresh_hours")
            .bind(&hours_str)
            .bind(&now)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    // -------------------------------------------------------------------------
    // Settings
    // -------------------------------------------------------------------------

    pub async fn get_settings(&self) -> Result<SettingsResponse> {
        let rows = sqlx::query("SELECT key, value FROM settings")
            .fetch_all(&self.pool)
            .await?;

        let mut llm_base_url = String::new();
        let mut llm_api_key = String::new();
        let mut llm_model = "auto".to_string();
        let mut sec_user_agent =
            "BellwetherResearch/0.1 (research@bellwether.local)".to_string();
        let mut news_refresh_hours: i64 = 24;
        let mut agent_models = AgentModelConfig::default();

        for row in rows {
            let key: String = row.get("key");
            let value: String = row.get("value");
            match key.as_str() {
                "llm_base_url" => llm_base_url = value,
                "llm_api_key" => llm_api_key = value,
                "llm_model" => llm_model = value,
                "sec_user_agent" => {
                    if !value.trim().is_empty() {
                        sec_user_agent = value;
                    }
                }
                "news_refresh_hours" => {
                    if let Ok(h) = value.parse::<i64>() {
                        if h >= 1 {
                            news_refresh_hours = h;
                        }
                    }
                }
                "llm_model_business_moat" => agent_models.business_moat = value,
                "llm_model_financial_valuation" => agent_models.financial_valuation = value,
                "llm_model_risk_bear" => agent_models.risk_bear = value,
                "llm_model_news_catalyst" => agent_models.news_catalyst = value,
                "llm_model_chief_editor" => agent_models.chief_editor = value,
                "llm_model_news_summarizer" => agent_models.news_summarizer = value,
                _ => {}
            }
        }

        let llm_configured = !llm_base_url.trim().is_empty();

        Ok(SettingsResponse {
            llm_base_url,
            llm_api_key,
            llm_model,
            sec_user_agent,
            news_refresh_hours,
            llm_configured,
            agent_models,
        })
    }

    pub async fn update_settings(&self, req: &UpdateSettingsRequest) -> Result<SettingsResponse> {
        let now = Utc::now().to_rfc3339();
        let mut updates: Vec<(&str, Option<String>)> = vec![
            (
                "llm_base_url",
                req.llm_base_url.as_ref().map(|s| s.trim().to_string()),
            ),
            (
                "llm_api_key",
                req.llm_api_key.as_ref().map(|s| s.trim().to_string()),
            ),
            (
                "llm_model",
                req.llm_model.as_ref().map(|s| s.trim().to_string()),
            ),
            (
                "sec_user_agent",
                req.sec_user_agent.as_ref().map(|s| s.trim().to_string()),
            ),
            (
                "news_refresh_hours",
                req.news_refresh_hours.map(|h| h.max(1).to_string()),
            ),
        ];

        if let Some(am) = &req.agent_models {
            updates.push((
                "llm_model_business_moat",
                am.business_moat.as_ref().map(|s| s.trim().to_string()),
            ));
            updates.push((
                "llm_model_financial_valuation",
                am.financial_valuation.as_ref().map(|s| s.trim().to_string()),
            ));
            updates.push((
                "llm_model_risk_bear",
                am.risk_bear.as_ref().map(|s| s.trim().to_string()),
            ));
            updates.push((
                "llm_model_news_catalyst",
                am.news_catalyst.as_ref().map(|s| s.trim().to_string()),
            ));
            updates.push((
                "llm_model_chief_editor",
                am.chief_editor.as_ref().map(|s| s.trim().to_string()),
            ));
            updates.push((
                "llm_model_news_summarizer",
                am.news_summarizer.as_ref().map(|s| s.trim().to_string()),
            ));
        }

        for (key, maybe_val) in updates {
            if let Some(val) = maybe_val {
                sqlx::query(
                    r#"
                    INSERT INTO settings (key, value, updated_at)
                    VALUES (?1, ?2, ?3)
                    ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at
                    "#,
                )
                .bind(key)
                .bind(&val)
                .bind(&now)
                .execute(&self.pool)
                .await?;
            }
        }

        self.get_settings().await
    }

    // -------------------------------------------------------------------------
    // Watchlist
    // -------------------------------------------------------------------------

    pub async fn list_watchlist(&self) -> Result<Vec<WatchlistItem>> {
        let rows = sqlx::query(
            r#"
            SELECT
                w.ticker,
                w.company_name,
                w.cik,
                w.sector,
                w.category,
                w.shares_owned,
                w.avg_cost,
                w.notes,
                w.cached_price,
                w.cached_change_pct,
                w.cached_market_cap,
                w.updated_at,
                (SELECT r.verdict FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_verdict,
                (SELECT r.conviction FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_conviction,
                (SELECT r.fair_value_estimate FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_fair_value,
                (SELECT r.upside_pct FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_upside_pct,
                (SELECT r.id FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_report_id,
                (SELECT r.created_at FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_report_date,
                (SELECT COUNT(*) FROM news_articles n WHERE n.ticker = w.ticker) AS recent_news_count
            FROM watchlist w
            ORDER BY
                CASE WHEN w.category = 'owned' THEN 0 ELSE 1 END,
                w.ticker ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(row_to_watchlist_item).collect())
    }

    pub async fn get_watchlist_item(&self, ticker: &str) -> Result<Option<WatchlistItem>> {
        let ticker_upper = ticker.trim().to_uppercase();
        let row = sqlx::query(
            r#"
            SELECT
                w.ticker,
                w.company_name,
                w.cik,
                w.sector,
                w.category,
                w.shares_owned,
                w.avg_cost,
                w.notes,
                w.cached_price,
                w.cached_change_pct,
                w.cached_market_cap,
                w.updated_at,
                (SELECT r.verdict FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_verdict,
                (SELECT r.conviction FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_conviction,
                (SELECT r.fair_value_estimate FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_fair_value,
                (SELECT r.upside_pct FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_upside_pct,
                (SELECT r.id FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_report_id,
                (SELECT r.created_at FROM research_reports r WHERE r.ticker = w.ticker ORDER BY r.created_at DESC LIMIT 1) AS latest_report_date,
                (SELECT COUNT(*) FROM news_articles n WHERE n.ticker = w.ticker) AS recent_news_count
            FROM watchlist w
            WHERE w.ticker = ?1
            "#,
        )
        .bind(&ticker_upper)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(row_to_watchlist_item))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_watchlist_item(
        &self,
        ticker: &str,
        company_name: &str,
        cik: Option<&str>,
        sector: Option<&str>,
        category: &str,
        shares_owned: Option<f64>,
        avg_cost: Option<f64>,
        notes: Option<&str>,
        cached_price: Option<f64>,
        cached_change_pct: Option<f64>,
        cached_market_cap: Option<f64>,
    ) -> Result<WatchlistItem> {
        let ticker_upper = ticker.trim().to_uppercase();
        let cat = if category.eq_ignore_ascii_case("owned") {
            "owned"
        } else {
            "watchlist"
        };
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO watchlist (
                ticker, company_name, cik, sector, category,
                shares_owned, avg_cost, notes,
                cached_price, cached_change_pct, cached_market_cap, updated_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(ticker) DO UPDATE SET
                company_name = CASE WHEN excluded.company_name != '' THEN excluded.company_name ELSE watchlist.company_name END,
                cik = COALESCE(excluded.cik, watchlist.cik),
                sector = COALESCE(excluded.sector, watchlist.sector),
                category = excluded.category,
                shares_owned = COALESCE(excluded.shares_owned, watchlist.shares_owned),
                avg_cost = COALESCE(excluded.avg_cost, watchlist.avg_cost),
                notes = COALESCE(excluded.notes, watchlist.notes),
                cached_price = COALESCE(excluded.cached_price, watchlist.cached_price),
                cached_change_pct = COALESCE(excluded.cached_change_pct, watchlist.cached_change_pct),
                cached_market_cap = COALESCE(excluded.cached_market_cap, watchlist.cached_market_cap),
                updated_at = excluded.updated_at
            "#,
        )
        .bind(&ticker_upper)
        .bind(company_name)
        .bind(cik)
        .bind(sector)
        .bind(cat)
        .bind(shares_owned)
        .bind(avg_cost)
        .bind(notes)
        .bind(cached_price)
        .bind(cached_change_pct)
        .bind(cached_market_cap)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        self.get_watchlist_item(&ticker_upper)
            .await?
            .context("Watchlist item disappeared after upsert")
    }

    pub async fn patch_watchlist_item(
        &self,
        ticker: &str,
        category: Option<String>,
        shares_owned: Option<Option<f64>>,
        avg_cost: Option<Option<f64>>,
        notes: Option<Option<String>>,
    ) -> Result<Option<WatchlistItem>> {
        let ticker_upper = ticker.trim().to_uppercase();
        let Some(existing) = self.get_watchlist_item(&ticker_upper).await? else {
            return Ok(None);
        };

        let new_category = match category {
            Some(c) if c.eq_ignore_ascii_case("owned") => "owned".to_string(),
            Some(_) => "watchlist".to_string(),
            None => existing.category,
        };
        let new_shares = shares_owned.unwrap_or(existing.shares_owned);
        let new_avg_cost = avg_cost.unwrap_or(existing.avg_cost);
        let new_notes = notes.unwrap_or(existing.notes);
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            UPDATE watchlist
            SET category = ?1, shares_owned = ?2, avg_cost = ?3, notes = ?4, updated_at = ?5
            WHERE ticker = ?6
            "#,
        )
        .bind(&new_category)
        .bind(new_shares)
        .bind(new_avg_cost)
        .bind(&new_notes)
        .bind(&now)
        .bind(&ticker_upper)
        .execute(&self.pool)
        .await?;

        self.get_watchlist_item(&ticker_upper).await
    }

    pub async fn update_watchlist_market_cache(
        &self,
        ticker: &str,
        company_name: Option<&str>,
        cik: Option<&str>,
        sector: Option<&str>,
        price: Option<f64>,
        change_pct: Option<f64>,
        market_cap: Option<f64>,
    ) -> Result<()> {
        let ticker_upper = ticker.trim().to_uppercase();
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            UPDATE watchlist
            SET
                company_name = COALESCE(?1, company_name),
                cik = COALESCE(?2, cik),
                sector = COALESCE(?3, sector),
                cached_price = COALESCE(?4, cached_price),
                cached_change_pct = COALESCE(?5, cached_change_pct),
                cached_market_cap = COALESCE(?6, cached_market_cap),
                updated_at = ?7
            WHERE ticker = ?8
            "#,
        )
        .bind(company_name)
        .bind(cik)
        .bind(sector)
        .bind(price)
        .bind(change_pct)
        .bind(market_cap)
        .bind(&now)
        .bind(&ticker_upper)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn delete_watchlist_item(&self, ticker: &str) -> Result<bool> {
        let ticker_upper = ticker.trim().to_uppercase();
        let res = sqlx::query("DELETE FROM watchlist WHERE ticker = ?1")
            .bind(&ticker_upper)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    // -------------------------------------------------------------------------
    // Stock Snapshots
    // -------------------------------------------------------------------------

    pub async fn get_stock_snapshot(&self, ticker: &str) -> Result<Option<StockSnapshotRow>> {
        let ticker_upper = ticker.trim().to_uppercase();
        let row = sqlx::query(
            "SELECT ticker, overview_json, financials_json, valuation_json, updated_at FROM stock_snapshots WHERE ticker = ?1",
        )
        .bind(&ticker_upper)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| StockSnapshotRow {
            ticker: r.get("ticker"),
            overview_json: r.get("overview_json"),
            financials_json: r.get("financials_json"),
            valuation_json: r.get("valuation_json"),
            updated_at: r.get("updated_at"),
        }))
    }

    pub async fn upsert_stock_snapshot(
        &self,
        ticker: &str,
        overview_json: Option<&str>,
        financials_json: Option<&str>,
        valuation_json: Option<&str>,
    ) -> Result<()> {
        let ticker_upper = ticker.trim().to_uppercase();
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO stock_snapshots (ticker, overview_json, financials_json, valuation_json, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(ticker) DO UPDATE SET
                overview_json = COALESCE(excluded.overview_json, stock_snapshots.overview_json),
                financials_json = COALESCE(excluded.financials_json, stock_snapshots.financials_json),
                valuation_json = COALESCE(excluded.valuation_json, stock_snapshots.valuation_json),
                updated_at = excluded.updated_at
            "#,
        )
        .bind(&ticker_upper)
        .bind(overview_json)
        .bind(financials_json)
        .bind(valuation_json)
        .bind(&now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Research Jobs
    // -------------------------------------------------------------------------

    pub async fn upsert_research_job(&self, job: &ResearchJob) -> Result<()> {
        let stages_json = serde_json::to_string(&job.stages)?;
        sqlx::query(
            r#"
            INSERT INTO research_jobs (
                id, ticker, status, current_stage, progress_pct,
                stages_json, report_id, error, created_at, updated_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(id) DO UPDATE SET
                status = excluded.status,
                current_stage = excluded.current_stage,
                progress_pct = excluded.progress_pct,
                stages_json = excluded.stages_json,
                report_id = excluded.report_id,
                error = excluded.error,
                updated_at = excluded.updated_at
            "#,
        )
        .bind(&job.id)
        .bind(&job.ticker)
        .bind(&job.status)
        .bind(&job.current_stage)
        .bind(job.progress_pct)
        .bind(&stages_json)
        .bind(&job.report_id)
        .bind(&job.error)
        .bind(&job.created_at)
        .bind(&job.updated_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_research_job(&self, job_id: &str) -> Result<Option<ResearchJob>> {
        let row = sqlx::query(
            r#"
            SELECT id, ticker, status, current_stage, progress_pct,
                   stages_json, report_id, error, created_at, updated_at
            FROM research_jobs
            WHERE id = ?1
            "#,
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| {
            let stages_str: String = r.get("stages_json");
            let stages: Vec<ResearchStageStatus> =
                serde_json::from_str(&stages_str).unwrap_or_default();
            ResearchJob {
                id: r.get("id"),
                ticker: r.get("ticker"),
                status: r.get("status"),
                current_stage: r.get("current_stage"),
                progress_pct: r.get("progress_pct"),
                stages,
                report_id: r.get("report_id"),
                error: r.get("error"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            }
        }))
    }

    // -------------------------------------------------------------------------
    // Research Reports
    // -------------------------------------------------------------------------

    pub async fn insert_research_report(&self, report: &ResearchReport) -> Result<()> {
        let sections_json = serde_json::to_string(&report.sections)?;
        let fin_json = report
            .financial_snapshot
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let val_json = report
            .valuation_snapshot
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;

        sqlx::query(
            r#"
            INSERT INTO research_reports (
                id, ticker, company_name, created_at, model_used,
                verdict, conviction, fair_value_estimate, current_price_at_report,
                upside_pct, executive_summary, sections_json, markdown_report,
                financial_snapshot_json, valuation_snapshot_json
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
            "#,
        )
        .bind(&report.id)
        .bind(&report.ticker)
        .bind(&report.company_name)
        .bind(&report.created_at)
        .bind(&report.model_used)
        .bind(&report.verdict)
        .bind(&report.conviction)
        .bind(report.fair_value_estimate)
        .bind(report.current_price_at_report)
        .bind(report.upside_pct)
        .bind(&report.executive_summary)
        .bind(&sections_json)
        .bind(&report.markdown_report)
        .bind(&fin_json)
        .bind(&val_json)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_reports_for_ticker(&self, ticker: &str) -> Result<Vec<ResearchReportSummary>> {
        let ticker_upper = ticker.trim().to_uppercase();
        let rows = sqlx::query(
            r#"
            SELECT id, ticker, company_name, created_at, model_used,
                   verdict, conviction, fair_value_estimate, current_price_at_report,
                   upside_pct, executive_summary
            FROM research_reports
            WHERE ticker = ?1
            ORDER BY created_at DESC
            LIMIT 50
            "#,
        )
        .bind(&ticker_upper)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| ResearchReportSummary {
                id: r.get("id"),
                ticker: r.get("ticker"),
                company_name: r.get("company_name"),
                created_at: r.get("created_at"),
                model_used: r.get("model_used"),
                verdict: r.get("verdict"),
                conviction: r.get("conviction"),
                fair_value_estimate: r.get("fair_value_estimate"),
                current_price_at_report: r.get("current_price_at_report"),
                upside_pct: r.get("upside_pct"),
                executive_summary: r.get("executive_summary"),
            })
            .collect())
    }

    pub async fn get_report_by_id(&self, id: &str) -> Result<Option<ResearchReport>> {
        let row = sqlx::query(
            r#"
            SELECT id, ticker, company_name, created_at, model_used,
                   verdict, conviction, fair_value_estimate, current_price_at_report,
                   upside_pct, executive_summary, sections_json, markdown_report,
                   financial_snapshot_json, valuation_snapshot_json
            FROM research_reports
            WHERE id = ?1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| {
            let sections_str: String = r.get("sections_json");
            let sections: Vec<ResearchSection> =
                serde_json::from_str(&sections_str).unwrap_or_default();
            let fin_str: Option<String> = r.get("financial_snapshot_json");
            let val_str: Option<String> = r.get("valuation_snapshot_json");
            let financial_snapshot: Option<Value> =
                fin_str.and_then(|s| serde_json::from_str(&s).ok());
            let valuation_snapshot: Option<Value> =
                val_str.and_then(|s| serde_json::from_str(&s).ok());

            ResearchReport {
                id: r.get("id"),
                ticker: r.get("ticker"),
                company_name: r.get("company_name"),
                created_at: r.get("created_at"),
                model_used: r.get("model_used"),
                verdict: r.get("verdict"),
                conviction: r.get("conviction"),
                fair_value_estimate: r.get("fair_value_estimate"),
                current_price_at_report: r.get("current_price_at_report"),
                upside_pct: r.get("upside_pct"),
                executive_summary: r.get("executive_summary"),
                sections,
                markdown_report: r.get("markdown_report"),
                financial_snapshot,
                valuation_snapshot,
            }
        }))
    }

    // -------------------------------------------------------------------------
    // News Articles & Digests
    // -------------------------------------------------------------------------

    pub async fn insert_news_article_if_new(&self, article: &NewsArticle) -> Result<bool> {
        let res = sqlx::query(
            r#"
            INSERT OR IGNORE INTO news_articles (
                id, ticker, title, source, url, published_at, raw_snippet,
                ai_highlight, sentiment, materiality, category, created_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            "#,
        )
        .bind(&article.id)
        .bind(&article.ticker)
        .bind(&article.title)
        .bind(&article.source)
        .bind(&article.url)
        .bind(&article.published_at)
        .bind(&article.raw_snippet)
        .bind(&article.ai_highlight)
        .bind(&article.sentiment)
        .bind(&article.materiality)
        .bind(&article.category)
        .bind(&article.created_at)
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn update_news_article_analysis(
        &self,
        id: &str,
        ai_highlight: &str,
        sentiment: &str,
        materiality: &str,
        category: &str,
    ) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE news_articles
            SET ai_highlight = ?1, sentiment = ?2, materiality = ?3, category = ?4
            WHERE id = ?5
            "#,
        )
        .bind(ai_highlight)
        .bind(sentiment)
        .bind(materiality)
        .bind(category)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_news_for_ticker(
        &self,
        ticker: &str,
        limit: i64,
    ) -> Result<Vec<NewsArticle>> {
        let ticker_upper = ticker.trim().to_uppercase();
        let rows = sqlx::query(
            r#"
            SELECT id, ticker, title, source, url, published_at, raw_snippet,
                   ai_highlight, sentiment, materiality, category, created_at
            FROM news_articles
            WHERE ticker = ?1
            ORDER BY COALESCE(published_at, created_at) DESC
            LIMIT ?2
            "#,
        )
        .bind(&ticker_upper)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(row_to_news_article).collect())
    }

    pub async fn list_unanalyzed_news_for_ticker(
        &self,
        ticker: &str,
        limit: i64,
    ) -> Result<Vec<NewsArticle>> {
        let ticker_upper = ticker.trim().to_uppercase();
        let rows = sqlx::query(
            r#"
            SELECT id, ticker, title, source, url, published_at, raw_snippet,
                   ai_highlight, sentiment, materiality, category, created_at
            FROM news_articles
            WHERE ticker = ?1 AND (ai_highlight IS NULL OR ai_highlight = '')
            ORDER BY COALESCE(published_at, created_at) DESC
            LIMIT ?2
            "#,
        )
        .bind(&ticker_upper)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(row_to_news_article).collect())
    }

    pub async fn list_news_feed(
        &self,
        limit: i64,
        ticker_filter: Option<&str>,
        sentiment_filter: Option<&str>,
        materiality_filter: Option<&str>,
    ) -> Result<Vec<NewsArticle>> {
        let mut sql = String::from(
            r#"
            SELECT id, ticker, title, source, url, published_at, raw_snippet,
                   ai_highlight, sentiment, materiality, category, created_at
            FROM news_articles
            WHERE 1=1
            "#,
        );
        if ticker_filter.is_some() {
            sql.push_str(" AND ticker = ? ");
        }
        if sentiment_filter.is_some() {
            sql.push_str(" AND sentiment = ? ");
        }
        if materiality_filter.is_some() {
            sql.push_str(" AND materiality = ? ");
        }
        sql.push_str(" ORDER BY COALESCE(published_at, created_at) DESC LIMIT ? ");

        let mut query = sqlx::query(&sql);
        if let Some(t) = ticker_filter {
            query = query.bind(t.trim().to_uppercase());
        }
        if let Some(s) = sentiment_filter {
            query = query.bind(s.trim().to_lowercase());
        }
        if let Some(m) = materiality_filter {
            query = query.bind(m.trim().to_lowercase());
        }
        query = query.bind(limit);

        let rows = query.fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(row_to_news_article).collect())
    }

    pub async fn upsert_news_digest(&self, digest: &NewsDigest) -> Result<()> {
        let takeaways_json = serde_json::to_string(&digest.key_takeaways)?;
        sqlx::query(
            r#"
            INSERT INTO news_digests (
                id, ticker, digest_date, summary, sentiment, key_takeaways_json, created_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(ticker, digest_date) DO UPDATE SET
                summary = excluded.summary,
                sentiment = excluded.sentiment,
                key_takeaways_json = excluded.key_takeaways_json,
                created_at = excluded.created_at
            "#,
        )
        .bind(&digest.id)
        .bind(&digest.ticker)
        .bind(&digest.digest_date)
        .bind(&digest.summary)
        .bind(&digest.sentiment)
        .bind(&takeaways_json)
        .bind(&digest.created_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_digests_for_ticker(
        &self,
        ticker: &str,
        limit: i64,
    ) -> Result<Vec<NewsDigest>> {
        let ticker_upper = ticker.trim().to_uppercase();
        let rows = sqlx::query(
            r#"
            SELECT id, ticker, digest_date, summary, sentiment, key_takeaways_json, created_at
            FROM news_digests
            WHERE ticker = ?1
            ORDER BY digest_date DESC, created_at DESC
            LIMIT ?2
            "#,
        )
        .bind(&ticker_upper)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(row_to_news_digest).collect())
    }

    pub async fn list_latest_digests(&self, limit: i64) -> Result<Vec<NewsDigest>> {
        let rows = sqlx::query(
            r#"
            SELECT id, ticker, digest_date, summary, sentiment, key_takeaways_json, created_at
            FROM news_digests
            ORDER BY digest_date DESC, created_at DESC
            LIMIT ?1
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(row_to_news_digest).collect())
    }
}

fn ensure_sqlite_parent_dir(database_url: &str) -> Result<()> {
    if database_url.contains(":memory:") {
        return Ok(());
    }
    let stripped = database_url
        .strip_prefix("sqlite://")
        .or_else(|| database_url.strip_prefix("sqlite:"))
        .unwrap_or(database_url);
    let path_part = stripped.split('?').next().unwrap_or(stripped);
    if path_part.is_empty() || path_part == ":memory:" {
        return Ok(());
    }
    let path = Path::new(path_part);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!(
                    "Failed to create parent directory for SQLite DB: {}",
                    parent.display()
                )
            })?;
        }
    }
    Ok(())
}

fn row_to_watchlist_item(r: sqlx::sqlite::SqliteRow) -> WatchlistItem {
    WatchlistItem {
        ticker: r.get("ticker"),
        company_name: r.get("company_name"),
        cik: r.get("cik"),
        sector: r.get("sector"),
        category: r.get("category"),
        shares_owned: r.get("shares_owned"),
        avg_cost: r.get("avg_cost"),
        notes: r.get("notes"),
        cached_price: r.get("cached_price"),
        cached_change_pct: r.get("cached_change_pct"),
        cached_market_cap: r.get("cached_market_cap"),
        updated_at: r.get("updated_at"),
        latest_verdict: r.get("latest_verdict"),
        latest_conviction: r.get("latest_conviction"),
        latest_fair_value: r.get("latest_fair_value"),
        latest_upside_pct: r.get("latest_upside_pct"),
        latest_report_id: r.get("latest_report_id"),
        latest_report_date: r.get("latest_report_date"),
        recent_news_count: r.get("recent_news_count"),
    }
}

fn row_to_news_article(r: sqlx::sqlite::SqliteRow) -> NewsArticle {
    NewsArticle {
        id: r.get("id"),
        ticker: r.get("ticker"),
        title: r.get("title"),
        source: r.get("source"),
        url: r.get("url"),
        published_at: r.get("published_at"),
        raw_snippet: r.get("raw_snippet"),
        ai_highlight: r.get("ai_highlight"),
        sentiment: r.get("sentiment"),
        materiality: r.get("materiality"),
        category: r.get("category"),
        created_at: r.get("created_at"),
    }
}

fn row_to_news_digest(r: sqlx::sqlite::SqliteRow) -> NewsDigest {
    let takeaways_str: String = r.get("key_takeaways_json");
    let key_takeaways: Vec<String> = serde_json::from_str(&takeaways_str).unwrap_or_default();
    NewsDigest {
        id: r.get("id"),
        ticker: r.get("ticker"),
        digest_date: r.get("digest_date"),
        summary: r.get("summary"),
        sentiment: r.get("sentiment"),
        key_takeaways,
        created_at: r.get("created_at"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_defaults() -> EnvDefaults {
        EnvDefaults {
            llm_base_url: "http://localhost:8888/v1".to_string(),
            llm_api_key: String::new(),
            llm_model: "auto".to_string(),
            sec_user_agent: "BellwetherTest/0.1 (test@bellwether.local)".to_string(),
            news_refresh_hours: 12,
            agent_models: AgentModelConfig {
                chief_editor: "claude-opus-4".to_string(),
                news_summarizer: "gpt-4o-mini".to_string(),
                ..Default::default()
            },
        }
    }

    #[tokio::test]
    async fn test_agent_models_persistence_and_hydration() {
        let db = Database::connect("sqlite::memory:", &test_defaults())
            .await
            .expect("connect in-memory sqlite");

        // Verify env default hydration
        let settings = db.get_settings().await.unwrap();
        assert_eq!(settings.agent_models.chief_editor, "claude-opus-4");
        assert_eq!(settings.agent_models.news_summarizer, "gpt-4o-mini");
        assert_eq!(settings.agent_models.business_moat, "");

        // Partial update via JSON (including null to clear and string to set, omitting untouched fields)
        let partial_req: UpdateSettingsRequest = serde_json::from_str(
            r#"{
                "agent_models": {
                    "business_moat": "gpt-4.1",
                    "financial_valuation": "o3-mini",
                    "chief_editor": null
                }
            }"#,
        )
        .unwrap();

        let updated = db.update_settings(&partial_req).await.unwrap();
        assert_eq!(updated.agent_models.business_moat, "gpt-4.1");
        assert_eq!(updated.agent_models.financial_valuation, "o3-mini");
        assert_eq!(updated.agent_models.chief_editor, ""); // cleared by null
        assert_eq!(updated.agent_models.news_summarizer, "gpt-4o-mini"); // untouched
        assert_eq!(updated.agent_models.risk_bear, "");

        // Partial update with empty string clears field
        let clear_req: UpdateSettingsRequest = serde_json::from_str(
            r#"{"agent_models": {"business_moat": ""}}"#,
        )
        .unwrap();
        let cleared = db.update_settings(&clear_req).await.unwrap();
        assert_eq!(cleared.agent_models.business_moat, "");
        assert_eq!(cleared.agent_models.financial_valuation, "o3-mini");
    }

    #[tokio::test]
    async fn test_db_settings_watchlist_news_reports() {
        let db = Database::connect("sqlite::memory:", &test_defaults())
            .await
            .expect("connect in-memory sqlite");

        let settings = db.get_settings().await.unwrap();
        assert_eq!(settings.llm_base_url, "http://localhost:8888/v1");
        assert_eq!(settings.news_refresh_hours, 12);
        assert!(settings.llm_configured);

        let updated = db
            .update_settings(&UpdateSettingsRequest {
                llm_model: Some("DeepSeek-V4.1-Flash-1017".to_string()),
                news_refresh_hours: Some(24),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(updated.llm_model, "DeepSeek-V4.1-Flash-1017");
        assert_eq!(updated.news_refresh_hours, 24);

        let item = db
            .upsert_watchlist_item(
                "googl",
                "Alphabet Inc.",
                Some("0001652044"),
                Some("Communication Services"),
                "owned",
                Some(25.0),
                Some(140.0),
                Some("Core compounder"),
                Some(185.0),
                Some(1.4),
                Some(2.2e12),
            )
            .await
            .unwrap();
        assert_eq!(item.ticker, "GOOGL");
        assert_eq!(item.category, "owned");

        let report = ResearchReport {
            id: "rep-1".to_string(),
            ticker: "GOOGL".to_string(),
            company_name: "Alphabet Inc.".to_string(),
            created_at: Utc::now().to_rfc3339(),
            model_used: "test-model".to_string(),
            verdict: "Buy".to_string(),
            conviction: "High".to_string(),
            fair_value_estimate: Some(220.0),
            current_price_at_report: Some(185.0),
            upside_pct: Some(18.9),
            executive_summary: "Strong business.".to_string(),
            sections: vec![],
            markdown_report: "# Report".to_string(),
            financial_snapshot: None,
            valuation_snapshot: None,
        };
        db.insert_research_report(&report).await.unwrap();

        let article = NewsArticle {
            id: "art-1".to_string(),
            ticker: "GOOGL".to_string(),
            title: "Alphabet Cloud Growth".to_string(),
            source: "Reuters".to_string(),
            url: "https://example.com/googl-1".to_string(),
            published_at: Some(Utc::now().to_rfc3339()),
            raw_snippet: Some("Cloud surged".to_string()),
            ai_highlight: None,
            sentiment: None,
            materiality: None,
            category: None,
            created_at: Utc::now().to_rfc3339(),
        };
        assert!(db.insert_news_article_if_new(&article).await.unwrap());
        // Duplicate URL ignored
        assert!(!db.insert_news_article_if_new(&article).await.unwrap());

        let watchlist = db.list_watchlist().await.unwrap();
        assert_eq!(watchlist.len(), 1);
        assert_eq!(watchlist[0].latest_verdict.as_deref(), Some("Buy"));
        assert_eq!(watchlist[0].recent_news_count, 1);

        assert!(db.delete_watchlist_item("GOOGL").await.unwrap());
        assert!(db.list_watchlist().await.unwrap().is_empty());
    }
}
