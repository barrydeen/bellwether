use std::convert::Infallible;
use std::time::{Duration, Instant};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use bellwether_data::{
    CustomDcfResponse, DcfAssumptions, FinancialsBundle, StockOverview, TickerEntry,
    ValuationSummary,
};
use chrono::Utc;
use futures::stream::Stream;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use tracing::{error, info, warn};

use crate::agents::{
    fetch_full_bundle_coalesced, fetch_or_load_full_bundle, force_refresh_full_bundle,
    is_snapshot_fresh, launch_research_job, refresh_and_analyze_news,
};
use crate::models::{
    CreateWatchlistRequest, DeleteWatchlistResponse, DiscoverModelsRequest,
    DiscoverModelsResponse, HealthResponse, NewsFeedResponse, NewsRefreshResponse, ResearchJob,
    ResearchReport, ResearchReportSummary, SettingsResponse, StockNewsResponse, TestLlmRequest,
    TestLlmResponse, UpdateSettingsRequest, UpdateWatchlistRequest, WatchlistItem,
};
use crate::state::AppState;

const WATCHLIST_FETCH_TIMEOUT: Duration = Duration::from_secs(20);

pub fn router(state: AppState) -> Router {
    Router::new()
        // Health
        .route("/api/health", get(health))
        // Settings
        .route("/api/settings", get(get_settings).put(update_settings))
        .route("/api/settings/models", post(discover_models))
        .route("/api/settings/test-llm", post(test_llm))
        // Watchlist
        .route("/api/watchlist", get(list_watchlist).post(add_watchlist))
        .route(
            "/api/watchlist/:ticker",
            patch(update_watchlist).delete(delete_watchlist),
        )
        // Stocks & SEC data
        .route("/api/stocks/search", get(search_stocks))
        .route("/api/stocks/:ticker/overview", get(get_stock_overview))
        .route("/api/stocks/:ticker/refresh", post(refresh_stock))
        .route("/api/stocks/:ticker/financials", get(get_stock_financials))
        .route("/api/stocks/:ticker/valuation", get(get_stock_valuation))
        .route(
            "/api/stocks/:ticker/valuation/dcf",
            post(compute_custom_dcf),
        )
        // Multi-Agent Deep Research
        .route("/api/stocks/:ticker/research", post(start_research))
        .route(
            "/api/stocks/:ticker/research/jobs/:job_id",
            get(get_research_job),
        )
        .route(
            "/api/stocks/:ticker/research/jobs/:job_id/stream",
            get(stream_research_job),
        )
        .route("/api/stocks/:ticker/reports", get(list_stock_reports))
        .route("/api/reports/:id", get(get_report))
        // Daily News & Highlights
        .route("/api/stocks/:ticker/news", get(get_stock_news))
        .route("/api/stocks/:ticker/news/refresh", post(refresh_stock_news))
        .route("/api/news/feed", get(get_news_feed))
        .route("/api/*rest", axum::routing::any(api_not_found))
        .with_state(state)
}

async fn api_not_found() -> ApiError {
    ApiError::not_found("API endpoint not found")
}

// =============================================================================
// Error Handling
// =============================================================================

pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn bad_request(msg: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: msg.into(),
        }
    }

    fn not_found(msg: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            message: msg.into(),
        }
    }

    fn internal(err: impl std::fmt::Display) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: err.to_string(),
        }
    }

    fn bad_gateway(err: impl std::fmt::Display) -> Self {
        Self {
            status: StatusCode::BAD_GATEWAY,
            message: err.to_string(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if self.status.is_server_error() {
            error!(status = %self.status, error = %self.message, "API request failed");
        } else {
            warn!(status = %self.status, error = %self.message, "API request rejected");
        }
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        Self::internal(err)
    }
}

impl From<bellwether_data::DataError> for ApiError {
    fn from(err: bellwether_data::DataError) -> Self {
        let msg = err.to_string();
        if msg.to_ascii_lowercase().contains("not found") {
            Self::not_found(msg)
        } else {
            Self::bad_gateway(msg)
        }
    }
}

// =============================================================================
// Health & Settings
// =============================================================================

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

async fn get_settings(State(state): State<AppState>) -> Result<Json<SettingsResponse>, ApiError> {
    let settings = state.db.get_settings().await?;
    Ok(Json(settings))
}

async fn update_settings(
    State(state): State<AppState>,
    Json(req): Json<UpdateSettingsRequest>,
) -> Result<Json<SettingsResponse>, ApiError> {
    let settings = state.db.update_settings(&req).await?;
    if req.sec_user_agent.is_some() {
        state
            .data_client
            .set_sec_user_agent(settings.sec_user_agent.clone())
            .await;
    }
    Ok(Json(settings))
}

async fn discover_models(
    State(state): State<AppState>,
    payload: Option<Json<DiscoverModelsRequest>>,
) -> Result<Json<DiscoverModelsResponse>, ApiError> {
    let saved = state.db.get_settings().await?;
    let req = payload.map(|Json(r)| r).unwrap_or_default();

    let base_url = req
        .llm_base_url
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(saved.llm_base_url);
    let api_key = req.llm_api_key.unwrap_or(saved.llm_api_key);

    let res = state.llm.discover_models(&base_url, &api_key).await;
    Ok(Json(res))
}

async fn test_llm(
    State(state): State<AppState>,
    payload: Option<Json<TestLlmRequest>>,
) -> Result<Json<TestLlmResponse>, ApiError> {
    let saved = state.db.get_settings().await?;
    let req = payload.map(|Json(r)| r).unwrap_or_default();

    let base_url = req
        .llm_base_url
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(saved.llm_base_url);
    let api_key = req.llm_api_key.unwrap_or(saved.llm_api_key);
    let model = req
        .llm_model
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(saved.llm_model);

    let res = state.llm.test_connection(&base_url, &api_key, &model).await;
    Ok(Json(res))
}

// =============================================================================
// Watchlist
// =============================================================================

async fn list_watchlist(State(state): State<AppState>) -> Result<Json<Vec<WatchlistItem>>, ApiError> {
    let items = state.db.list_watchlist().await?;
    Ok(Json(items))
}

async fn add_watchlist(
    State(state): State<AppState>,
    Json(req): Json<CreateWatchlistRequest>,
) -> Result<Json<WatchlistItem>, ApiError> {
    let ticker = req.ticker.trim().to_uppercase();
    if ticker.is_empty() {
        return Err(ApiError::bad_request("ticker is required"));
    }

    let mut company_name = req.company_name.clone().unwrap_or_default();
    let mut cik = req.cik.clone();
    let mut sector = req.sector.clone();
    let mut price = None;
    let mut change_pct = None;
    let mut market_cap = None;

    let started = Instant::now();
    info!(ticker = %ticker, "Adding ticker to watchlist");

    // Best-effort resolve from SEC + fetch initial market/SEC bundle (coalesced & bounded to 20s)
    // so watchlist shows live stats immediately without ever hanging the modal.
    match fetch_full_bundle_coalesced(&state, &ticker, false, WATCHLIST_FETCH_TIMEOUT).await {
        Ok(full) => {
            if company_name.is_empty() {
                company_name = full.overview.company_name.clone();
            }
            if cik.is_none() {
                cik = Some(full.overview.cik.clone());
            }
            if sector.is_none() {
                sector = full.overview.sector.clone();
            }
            price = Some(full.overview.quote.price);
            change_pct = full.overview.quote.change_pct;
            market_cap = full.overview.market_cap;
        }
        Err(err) => {
            warn!(
                ticker = %ticker,
                elapsed_ms = started.elapsed().as_millis() as u64,
                error = %err,
                "Full bundle fetch failed/timed out during watchlist add; trying fast SEC ticker resolve"
            );
            if let Ok(Ok(entry)) = tokio::time::timeout(
                Duration::from_secs(5),
                state.data_client.resolve_ticker(&ticker),
            )
            .await
            {
                if company_name.is_empty() {
                    company_name = entry.company_name;
                }
                if cik.is_none() {
                    cik = Some(entry.cik);
                }
            }
        }
    }

    if company_name.is_empty() {
        company_name = ticker.clone();
    }

    let category = req.category.as_deref().unwrap_or("watchlist");
    let item = state
        .db
        .upsert_watchlist_item(
            &ticker,
            &company_name,
            cik.as_deref(),
            sector.as_deref(),
            category,
            req.shares_owned,
            req.avg_cost,
            req.notes.as_deref(),
            price,
            change_pct,
            market_cap,
        )
        .await?;

    info!(
        ticker = %ticker,
        elapsed_ms = started.elapsed().as_millis() as u64,
        price = ?item.cached_price,
        "Saved ticker to watchlist"
    );

    Ok(Json(item))
}

async fn update_watchlist(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
    Json(req): Json<UpdateWatchlistRequest>,
) -> Result<Json<WatchlistItem>, ApiError> {
    let updated = state
        .db
        .patch_watchlist_item(
            &ticker,
            req.category,
            req.shares_owned,
            req.avg_cost,
            req.notes,
        )
        .await?;

    match updated {
        Some(item) => Ok(Json(item)),
        None => Err(ApiError::not_found(format!(
            "Ticker {} not found in watchlist",
            ticker.to_uppercase()
        ))),
    }
}

async fn delete_watchlist(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
) -> Result<Json<DeleteWatchlistResponse>, ApiError> {
    let ticker_upper = ticker.trim().to_uppercase();
    let deleted = state.db.delete_watchlist_item(&ticker_upper).await?;
    Ok(Json(DeleteWatchlistResponse {
        deleted,
        ticker: ticker_upper,
    }))
}

// =============================================================================
// Stocks: Search, Overview, Financials, Valuation, Custom DCF
// =============================================================================

#[derive(Deserialize)]
struct SearchQuery {
    q: Option<String>,
    limit: Option<usize>,
}

async fn search_stocks(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<TickerEntry>>, ApiError> {
    let q = query.q.unwrap_or_default();
    let limit = query.limit.unwrap_or(12).clamp(1, 50);
    if q.trim().is_empty() {
        return Ok(Json(vec![]));
    }
    let results = state.data_client.search_tickers(q.trim(), limit).await?;
    Ok(Json(results))
}

#[derive(Serialize)]
struct RefreshStockResponse {
    ticker: String,
    overview: StockOverview,
    financials: FinancialsBundle,
    valuation: ValuationSummary,
    updated_at: String,
}

async fn refresh_stock(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
) -> Result<Json<RefreshStockResponse>, ApiError> {
    let ticker_upper = ticker.trim().to_uppercase();
    let full = force_refresh_full_bundle(&state, &ticker_upper).await?;

    Ok(Json(RefreshStockResponse {
        ticker: full.overview.ticker.clone(),
        overview: full.overview,
        financials: full.financials,
        valuation: full.valuation,
        updated_at: Utc::now().to_rfc3339(),
    }))
}

async fn get_stock_overview(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
) -> Result<Json<StockOverview>, ApiError> {
    let ticker_upper = ticker.trim().to_uppercase();
    if let Some(snap) = state.db.get_stock_snapshot(&ticker_upper).await? {
        if is_snapshot_fresh(&snap.updated_at) {
            if let Some(ov_str) = snap.overview_json {
                if let Ok(ov) = serde_json::from_str::<StockOverview>(&ov_str) {
                    return Ok(Json(ov));
                }
            }
        }
    }

    let full = fetch_or_load_full_bundle(&state, &ticker_upper).await?;
    Ok(Json(full.overview))
}

async fn get_stock_financials(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
) -> Result<Json<FinancialsBundle>, ApiError> {
    let ticker_upper = ticker.trim().to_uppercase();
    if let Some(snap) = state.db.get_stock_snapshot(&ticker_upper).await? {
        if is_snapshot_fresh(&snap.updated_at) {
            if let Some(fin_str) = snap.financials_json {
                if let Ok(fin) = serde_json::from_str::<FinancialsBundle>(&fin_str) {
                    return Ok(Json(fin));
                }
            }
        }
    }

    let full = fetch_or_load_full_bundle(&state, &ticker_upper).await?;
    Ok(Json(full.financials))
}

async fn get_stock_valuation(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
) -> Result<Json<ValuationSummary>, ApiError> {
    let ticker_upper = ticker.trim().to_uppercase();
    if let Some(snap) = state.db.get_stock_snapshot(&ticker_upper).await? {
        if is_snapshot_fresh(&snap.updated_at) {
            if let Some(val_str) = snap.valuation_json {
                if let Ok(val) = serde_json::from_str::<ValuationSummary>(&val_str) {
                    return Ok(Json(val));
                }
            }
        }
    }

    let full = fetch_or_load_full_bundle(&state, &ticker_upper).await?;
    Ok(Json(full.valuation))
}

async fn compute_custom_dcf(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
    Json(assumptions): Json<DcfAssumptions>,
) -> Result<Json<CustomDcfResponse>, ApiError> {
    let ticker_upper = ticker.trim().to_uppercase();

    // Fast path: reuse cached financials + overview price if available
    if let Some(snap) = state.db.get_stock_snapshot(&ticker_upper).await? {
        if let (Some(ov_str), Some(fin_str)) = (snap.overview_json, snap.financials_json) {
            if let (Ok(ov), Ok(fin)) = (
                serde_json::from_str::<StockOverview>(&ov_str),
                serde_json::from_str::<FinancialsBundle>(&fin_str),
            ) {
                let res = state
                    .data_client
                    .compute_custom_dcf(&fin, ov.quote.price, assumptions)
                    .map_err(|e| ApiError::bad_request(e.to_string()))?;
                return Ok(Json(res));
            }
        }
    }

    let full = fetch_or_load_full_bundle(&state, &ticker_upper).await?;
    let res = state
        .data_client
        .compute_custom_dcf(&full.financials, full.overview.quote.price, assumptions)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(res))
}

// =============================================================================
// Research Jobs, SSE Stream, and Reports
// =============================================================================

async fn start_research(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
) -> Result<(StatusCode, Json<ResearchJob>), ApiError> {
    let ticker_upper = ticker.trim().to_uppercase();
    if ticker_upper.is_empty() {
        return Err(ApiError::bad_request("ticker is required"));
    }

    let job = launch_research_job(state, &ticker_upper)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok((StatusCode::ACCEPTED, Json(job)))
}

async fn get_research_job(
    State(state): State<AppState>,
    Path((_ticker, job_id)): Path<(String, String)>,
) -> Result<Json<ResearchJob>, ApiError> {
    match state.db.get_research_job(&job_id).await? {
        Some(job) => Ok(Json(job)),
        None => Err(ApiError::not_found(format!(
            "Research job {job_id} not found"
        ))),
    }
}

async fn stream_research_job(
    State(state): State<AppState>,
    Path((_ticker, job_id)): Path<(String, String)>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, ApiError> {
    let initial_job = state
        .db
        .get_research_job(&job_id)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("Research job {job_id} not found")))?;

    let is_terminal = initial_job.status == "completed" || initial_job.status == "failed";
    let maybe_rx = if is_terminal {
        None
    } else {
        state.subscribe_job(&job_id).await
    };

    let initial_event = job_to_sse_event(&initial_job);
    let initial_stream = futures::stream::once(async move { Ok::<_, Infallible>(initial_event) });

    let updates_stream = match maybe_rx {
        Some(rx) => {
            let s = BroadcastStream::new(rx)
                .filter_map(|res| match res {
                    Ok(job) => Some(job),
                    Err(_) => None,
                })
                .map(|job| {
                    let done = job.status == "completed" || job.status == "failed";
                    (job_to_sse_event(&job), done)
                });
            // Stop stream right after emitting terminal completed/failed event
            let bounded = futures::stream::unfold((Box::pin(s), false), |(mut inner, finished)| async move {
                if finished {
                    return None;
                }
                match inner.next().await {
                    Some((ev, done)) => Some((Ok::<_, Infallible>(ev), (inner, done))),
                    None => None,
                }
            });
            futures::future::Either::Left(bounded)
        }
        None => futures::future::Either::Right(futures::stream::empty()),
    };

    let combined = initial_stream.chain(match updates_stream {
        futures::future::Either::Left(s) => futures::stream::StreamExt::boxed(s),
        futures::future::Either::Right(s) => futures::stream::StreamExt::boxed(s),
    });

    Ok(Sse::new(combined).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(10))
            .text("keep-alive"),
    ))
}

fn job_to_sse_event(job: &ResearchJob) -> Event {
    let payload = serde_json::to_string(job).unwrap_or_else(|_| "{}".to_string());
    Event::default().event("progress").data(payload)
}

async fn list_stock_reports(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
) -> Result<Json<Vec<ResearchReportSummary>>, ApiError> {
    let reports = state.db.list_reports_for_ticker(&ticker).await?;
    Ok(Json(reports))
}

async fn get_report(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<ResearchReport>, ApiError> {
    match state.db.get_report_by_id(&id).await? {
        Some(report) => Ok(Json(report)),
        None => Err(ApiError::not_found(format!("Report {id} not found"))),
    }
}

// =============================================================================
// Daily News & Highlights
// =============================================================================

async fn get_stock_news(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
) -> Result<Json<StockNewsResponse>, ApiError> {
    let ticker_upper = ticker.trim().to_uppercase();
    let digests = state.db.list_digests_for_ticker(&ticker_upper, 10).await?;
    let latest_digest = digests.first().cloned();
    let articles = state.db.list_news_for_ticker(&ticker_upper, 50).await?;

    Ok(Json(StockNewsResponse {
        ticker: ticker_upper,
        latest_digest,
        digests,
        articles,
    }))
}

async fn refresh_stock_news(
    State(state): State<AppState>,
    Path(ticker): Path<String>,
) -> Result<Json<NewsRefreshResponse>, ApiError> {
    let res = refresh_and_analyze_news(&state, &ticker).await?;
    Ok(Json(res))
}

#[derive(Deserialize)]
struct NewsFeedQuery {
    limit: Option<i64>,
    ticker: Option<String>,
    sentiment: Option<String>,
    materiality: Option<String>,
}

async fn get_news_feed(
    State(state): State<AppState>,
    Query(query): Query<NewsFeedQuery>,
) -> Result<Json<NewsFeedResponse>, ApiError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let ticker_f = query.ticker.filter(|s| !s.trim().is_empty());
    let sentiment_f = query.sentiment.filter(|s| !s.trim().is_empty());
    let materiality_f = query.materiality.filter(|s| !s.trim().is_empty());

    let articles = state
        .db
        .list_news_feed(
            limit,
            ticker_f.as_deref(),
            sentiment_f.as_deref(),
            materiality_f.as_deref(),
        )
        .await?;

    let digests = if let Some(ref t) = ticker_f {
        state.db.list_digests_for_ticker(t, 5).await?
    } else {
        state.db.list_latest_digests(20).await?
    };

    Ok(Json(NewsFeedResponse { articles, digests }))
}
