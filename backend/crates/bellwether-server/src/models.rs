use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct AgentModelConfig {
    #[serde(default)]
    pub business_moat: String,
    #[serde(default)]
    pub financial_valuation: String,
    #[serde(default)]
    pub risk_bear: String,
    #[serde(default)]
    pub news_catalyst: String,
    #[serde(default)]
    pub chief_editor: String,
    #[serde(default)]
    pub news_summarizer: String,
}

fn deserialize_optional_nullable_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<String>::deserialize(deserializer)?;
    // Present field with `null` becomes `Some("")` so callers can clear an override with null or ""
    Ok(Some(opt.unwrap_or_default()))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateAgentModelConfig {
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    pub business_moat: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    pub financial_valuation: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    pub risk_bear: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    pub news_catalyst: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    pub chief_editor: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    pub news_summarizer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsResponse {
    pub llm_base_url: String,
    pub llm_api_key: String,
    pub llm_model: String,
    pub sec_user_agent: String,
    pub news_refresh_hours: i64,
    pub llm_configured: bool,
    pub agent_models: AgentModelConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateSettingsRequest {
    pub llm_base_url: Option<String>,
    pub llm_api_key: Option<String>,
    pub llm_model: Option<String>,
    pub sec_user_agent: Option<String>,
    pub news_refresh_hours: Option<i64>,
    pub agent_models: Option<UpdateAgentModelConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DiscoverModelsRequest {
    pub llm_base_url: Option<String>,
    pub llm_api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverModelsResponse {
    pub ok: bool,
    pub models: Vec<String>,
    pub latency_ms: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TestLlmRequest {
    pub llm_base_url: Option<String>,
    pub llm_api_key: Option<String>,
    pub llm_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestLlmResponse {
    pub ok: bool,
    pub latency_ms: u64,
    pub models: Vec<String>,
    pub active_model: Option<String>,
    pub sample_response: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchlistItem {
    pub ticker: String,
    pub company_name: String,
    pub cik: Option<String>,
    pub sector: Option<String>,
    pub category: String, // "owned" | "watchlist"
    pub shares_owned: Option<f64>,
    pub avg_cost: Option<f64>,
    pub notes: Option<String>,
    pub cached_price: Option<f64>,
    pub cached_change_pct: Option<f64>,
    pub cached_market_cap: Option<f64>,
    pub updated_at: String,
    pub latest_verdict: Option<String>,
    pub latest_conviction: Option<String>,
    pub latest_fair_value: Option<f64>,
    pub latest_upside_pct: Option<f64>,
    pub latest_report_id: Option<String>,
    pub latest_report_date: Option<String>,
    pub recent_news_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateWatchlistRequest {
    pub ticker: String,
    pub company_name: Option<String>,
    pub cik: Option<String>,
    pub sector: Option<String>,
    pub category: Option<String>,
    pub shares_owned: Option<f64>,
    pub avg_cost: Option<f64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateWatchlistRequest {
    pub category: Option<String>,
    pub shares_owned: Option<Option<f64>>,
    pub avg_cost: Option<Option<f64>>,
    pub notes: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteWatchlistResponse {
    pub deleted: bool,
    pub ticker: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockSnapshotRow {
    pub ticker: String,
    pub overview_json: Option<String>,
    pub financials_json: Option<String>,
    pub valuation_json: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchStageStatus {
    pub id: String,
    pub name: String,
    pub agent_role: String,
    pub status: String, // "pending" | "running" | "completed" | "failed"
    pub summary: Option<String>,
    #[serde(default)]
    pub model_used: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchJob {
    pub id: String,
    pub ticker: String,
    pub status: String, // "queued" | "running" | "completed" | "failed"
    pub current_stage: String,
    pub progress_pct: i32,
    pub stages: Vec<ResearchStageStatus>,
    pub report_id: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchSection {
    pub id: String,
    pub title: String,
    pub agent_name: String,
    #[serde(default)]
    pub model_used: Option<String>,
    pub content_markdown: String,
    pub key_points: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchReportSummary {
    pub id: String,
    pub ticker: String,
    pub company_name: String,
    pub created_at: String,
    pub model_used: String,
    pub verdict: String,
    pub conviction: String,
    pub fair_value_estimate: Option<f64>,
    pub current_price_at_report: Option<f64>,
    pub upside_pct: Option<f64>,
    pub executive_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchReport {
    pub id: String,
    pub ticker: String,
    pub company_name: String,
    pub created_at: String,
    pub model_used: String,
    pub verdict: String,
    pub conviction: String,
    pub fair_value_estimate: Option<f64>,
    pub current_price_at_report: Option<f64>,
    pub upside_pct: Option<f64>,
    pub executive_summary: String,
    pub sections: Vec<ResearchSection>,
    pub markdown_report: String,
    pub financial_snapshot: Option<Value>,
    pub valuation_snapshot: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsArticle {
    pub id: String,
    pub ticker: String,
    pub title: String,
    pub source: String,
    pub url: String,
    pub published_at: Option<String>,
    pub raw_snippet: Option<String>,
    pub ai_highlight: Option<String>,
    pub sentiment: Option<String>,   // "bullish" | "neutral" | "bearish"
    pub materiality: Option<String>, // "high" | "medium" | "low"
    pub category: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsDigest {
    pub id: String,
    pub ticker: String,
    pub digest_date: String,
    pub summary: String,
    pub sentiment: String,
    pub key_takeaways: Vec<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockNewsResponse {
    pub ticker: String,
    pub latest_digest: Option<NewsDigest>,
    pub digests: Vec<NewsDigest>,
    pub articles: Vec<NewsArticle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsRefreshResponse {
    pub ticker: String,
    pub new_articles_count: usize,
    pub analyzed_count: usize,
    pub latest_digest: Option<NewsDigest>,
    pub articles: Vec<NewsArticle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsFeedResponse {
    pub articles: Vec<NewsArticle>,
    pub digests: Vec<NewsDigest>,
}
