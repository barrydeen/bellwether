pub mod error;
pub mod financials;
pub mod market;
pub mod news;
pub mod sec;
pub mod valuation;

use std::time::{Duration, Instant};

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

pub use error::{DataError, Result};
pub use financials::{
    backfill_shares_and_recompute_ratios, build_financials_bundle, compute_growth_metrics,
    compute_period_ratios, compute_single_ratio, extract_latest_public_float, CagrSet,
    FinancialPeriod, FinancialRatios, FinancialsBundle, GrowthMetrics,
};
pub use market::{MarketClient, MarketHistory, MarketQuote, PricePoint};
pub use news::{NewsClient, RawNewsItem};
pub use sec::{
    CompanyMetadata, FilingExcerpt, FilingExcerpts, SecClient, SecFiling, TickerEntry,
    DEFAULT_SEC_USER_AGENT,
};
pub use valuation::{
    compute_multiples_valuation, compute_sensitivity_matrix, compute_valuation_summary,
    derive_scenario_assumptions, extract_valuation_inputs, reverse_dcf_implied_growth, run_dcf,
    DcfAssumptions, DcfProjectionYear, DcfResult, FootballFieldItem, MultipleRange,
    MultiplesValuation, SensitivityMatrix, ValuationInputs, ValuationSummary,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockOverview {
    pub ticker: String,
    pub cik: String,
    pub company_name: String,
    pub sic: Option<String>,
    pub sector: Option<String>,
    pub exchanges: Vec<String>,
    pub fiscal_year_end: Option<String>,
    pub quote: MarketQuote,
    pub market_cap: Option<f64>,
    pub enterprise_value: Option<f64>,
    pub shares_outstanding: Option<f64>,
    pub pe_ratio: Option<f64>,
    pub ev_to_ebitda: Option<f64>,
    pub price_to_fcf: Option<f64>,
    pub latest_revenue: Option<f64>,
    pub latest_net_income: Option<f64>,
    pub latest_free_cash_flow: Option<f64>,
    pub daily_1y: Vec<PricePoint>,
    pub weekly_5y: Vec<PricePoint>,
    pub recent_filings: Vec<SecFiling>,
    pub as_of: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomDcfResponse {
    pub dcf: DcfResult,
    pub sensitivity: SensitivityMatrix,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullStockData {
    pub overview: StockOverview,
    pub financials: FinancialsBundle,
    pub valuation: ValuationSummary,
}

/// High-level facade for all Bellwether public equity data ingestion & deterministic modeling.
/// Cheaply cloneable (internally shares HTTP client, SEC rate limiter, and ticker cache via `Arc`).
#[derive(Clone)]
pub struct DataClient {
    sec: SecClient,
    market: MarketClient,
    news: NewsClient,
}

impl DataClient {
    pub fn new(sec_user_agent: Option<String>) -> Result<Self> {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .read_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(25))
            .pool_idle_timeout(Duration::from_secs(20))
            .tcp_keepalive(Duration::from_secs(20))
            .gzip(true)
            .build()?;

        Ok(Self {
            sec: SecClient::new(http.clone(), sec_user_agent),
            market: MarketClient::new(http.clone()),
            news: NewsClient::new(http),
        })
    }

    pub async fn set_sec_user_agent(&self, user_agent: String) {
        self.sec.set_user_agent(user_agent).await;
    }

    pub async fn search_tickers(&self, query: &str, limit: usize) -> Result<Vec<TickerEntry>> {
        self.sec.search_tickers(query, limit).await
    }

    pub async fn resolve_ticker(&self, ticker: &str) -> Result<TickerEntry> {
        self.sec.resolve_ticker(ticker).await
    }

    /// Fetches SEC submissions, XBRL companyfacts, and market price history once in parallel
    /// and returns `(overview, financials, valuation)` together.
    pub async fn fetch_full_bundle(&self, ticker: &str) -> Result<FullStockData> {
        let started = Instant::now();
        let norm = ticker.trim().to_uppercase();
        info!(ticker = %norm, "Starting full SEC EDGAR + market data bundle fetch");

        let res = tokio::time::timeout(
            Duration::from_secs(35),
            self.fetch_full_bundle_inner(&norm),
        )
        .await
        .map_err(|_| {
            warn!(
                ticker = %norm,
                elapsed_ms = started.elapsed().as_millis(),
                "Full SEC + market bundle fetch timed out after 35s"
            );
            DataError::Upstream(format!(
                "Timed out after 35s fetching SEC EDGAR & market data for {norm}"
            ))
        })?;

        match &res {
            Ok(full) => info!(
                ticker = %full.overview.ticker,
                cik = %full.overview.cik,
                price = full.overview.quote.price,
                annual_periods = full.financials.annual.len(),
                quarterly_periods = full.financials.quarterly.len(),
                elapsed_ms = started.elapsed().as_millis(),
                "Completed full SEC EDGAR + market data bundle fetch"
            ),
            Err(e) => warn!(
                ticker = %norm,
                elapsed_ms = started.elapsed().as_millis(),
                error = %e,
                "Full SEC EDGAR + market data bundle fetch failed"
            ),
        }

        res
    }

    async fn fetch_full_bundle_inner(&self, ticker: &str) -> Result<FullStockData> {
        let entry = self.sec.resolve_ticker(ticker).await?;

        let (sub_res, facts_res, mkt_res) = tokio::join!(
            self.sec.fetch_submissions(&entry.ticker, &entry.cik),
            self.sec.fetch_company_facts(&entry.cik),
            self.market.fetch_market_history(&entry.ticker),
        );

        let (meta, recent_filings) = sub_res?;
        let company_facts = facts_res?;
        let market_hist = mkt_res?;

        let mut all_prices = market_hist.weekly_5y.clone();
        all_prices.extend(market_hist.daily_1y.iter().cloned());

        let mut financials = build_financials_bundle(
            &entry.ticker,
            &entry.cik,
            &meta.company_name,
            &company_facts,
            &all_prices,
            Some(market_hist.quote.price),
        );

        // Multi-class filers (e.g. Visa `V`) report shares dimensionally, which SEC companyfacts omits.
        // Backfill total shares from Nasdaq MarketCap / current_price (or SEC EntityPublicFloat) only when missing.
        self.ensure_shares_populated(
            &mut financials,
            &company_facts,
            &all_prices,
            Some(market_hist.quote.price),
        )
        .await;

        let valuation = compute_valuation_summary(&financials, &market_hist.quote)?;
        let overview = assemble_overview(meta, recent_filings, market_hist, &financials);

        Ok(FullStockData {
            overview,
            financials,
            valuation,
        })
    }

    async fn ensure_shares_populated(
        &self,
        financials: &mut FinancialsBundle,
        company_facts: &serde_json::Value,
        historical_prices: &[PricePoint],
        current_price: Option<f64>,
    ) {
        let has_shares = financials
            .ttm
            .as_ref()
            .and_then(|t| t.shares_outstanding)
            .filter(|&s| s > 0.0)
            .or_else(|| {
                financials
                    .annual
                    .last()
                    .and_then(|a| a.shares_outstanding)
                    .filter(|&s| s > 0.0)
            })
            .is_some();

        if has_shares {
            return;
        }

        let Some(price) = current_price.filter(|&p| p > 0.0) else {
            return;
        };

        let fallback_mc = match self.market.fetch_market_cap_fallback(&financials.ticker).await {
            Ok(Some(mc)) => Some(("nasdaq_market_cap", mc)),
            _ => extract_latest_public_float(company_facts).map(|pf| ("sec_public_float", pf)),
        };

        if let Some((source, mc)) = fallback_mc {
            let implied_shares = mc / price;
            if implied_shares.is_finite() && implied_shares > 0.0 {
                info!(
                    ticker = %financials.ticker,
                    implied_shares,
                    market_cap = mc,
                    source,
                    "Backfilled missing XBRL shares_outstanding for multi-class filer"
                );
                backfill_shares_and_recompute_ratios(
                    financials,
                    implied_shares,
                    historical_prices,
                    current_price,
                );
            }
        }
    }

    pub async fn fetch_stock_overview(&self, ticker: &str) -> Result<StockOverview> {
        let full = self.fetch_full_bundle(ticker).await?;
        Ok(full.overview)
    }

    pub async fn fetch_financials(&self, ticker: &str) -> Result<FinancialsBundle> {
        let entry = self.sec.resolve_ticker(ticker).await?;
        let (facts_res, mkt_res) = tokio::join!(
            self.sec.fetch_company_facts(&entry.cik),
            self.market.fetch_market_history(&entry.ticker),
        );
        let company_facts = facts_res?;
        let (prices, current_price) = match mkt_res {
            Ok(h) => {
                let mut all = h.weekly_5y;
                all.extend(h.daily_1y);
                (all, Some(h.quote.price))
            }
            Err(_) => (Vec::new(), None),
        };

        let mut financials = build_financials_bundle(
            &entry.ticker,
            &entry.cik,
            &entry.company_name,
            &company_facts,
            &prices,
            current_price,
        );
        self.ensure_shares_populated(&mut financials, &company_facts, &prices, current_price)
            .await;
        Ok(financials)
    }

    pub async fn compute_valuation(&self, ticker: &str) -> Result<ValuationSummary> {
        let full = self.fetch_full_bundle(ticker).await?;
        Ok(full.valuation)
    }

    pub fn compute_valuation_from_data(
        &self,
        financials: &FinancialsBundle,
        quote: &MarketQuote,
    ) -> Result<ValuationSummary> {
        compute_valuation_summary(financials, quote)
    }

    pub fn compute_custom_dcf(
        &self,
        financials: &FinancialsBundle,
        current_price: f64,
        assumptions: DcfAssumptions,
    ) -> Result<CustomDcfResponse> {
        let inputs = extract_valuation_inputs(financials, current_price)?;
        let dcf = run_dcf("custom", &inputs, &assumptions)?;
        let sensitivity = compute_sensitivity_matrix(&inputs, &assumptions);
        Ok(CustomDcfResponse { dcf, sensitivity })
    }

    pub async fn compute_custom_dcf_for_ticker(
        &self,
        ticker: &str,
        assumptions: DcfAssumptions,
    ) -> Result<CustomDcfResponse> {
        let full = self.fetch_full_bundle(ticker).await?;
        self.compute_custom_dcf(&full.financials, full.overview.quote.price, assumptions)
    }

    pub async fn fetch_filing_excerpts(&self, ticker: &str) -> Result<FilingExcerpts> {
        let started = Instant::now();
        let norm = ticker.trim().to_uppercase();
        info!(ticker = %norm, "Fetching SEC 10-K/10-Q filing excerpts");
        let res = tokio::time::timeout(Duration::from_secs(45), async {
            let entry = self.sec.resolve_ticker(&norm).await?;
            let (_, filings) = self.sec.fetch_submissions(&entry.ticker, &entry.cik).await?;
            self.sec
                .fetch_filing_excerpts(&entry.ticker, &entry.cik, &filings)
                .await
        })
        .await
        .map_err(|_| {
            warn!(
                ticker = %norm,
                elapsed_ms = started.elapsed().as_millis(),
                "SEC filing excerpts fetch timed out after 45s"
            );
            DataError::Upstream(format!(
                "Timed out after 45s fetching SEC filing excerpts for {norm}"
            ))
        })?;
        if let Ok(ref ex) = res {
            info!(
                ticker = %ex.ticker,
                has_10k = ex.latest_10k.is_some(),
                has_10q = ex.latest_10q.is_some(),
                elapsed_ms = started.elapsed().as_millis(),
                "Completed SEC filing excerpts extraction"
            );
        }
        res
    }

    pub async fn fetch_raw_news(
        &self,
        ticker: &str,
        company_name: Option<&str>,
    ) -> Result<Vec<RawNewsItem>> {
        let sym = ticker.trim().to_uppercase();
        let (resolved_name, filings) = match self.sec.resolve_ticker(&sym).await {
            Ok(entry) => {
                let filings = self
                    .sec
                    .fetch_submissions(&entry.ticker, &entry.cik)
                    .await
                    .map(|(_, f)| f)
                    .unwrap_or_default();
                let name = company_name
                    .map(String::from)
                    .unwrap_or(entry.company_name);
                (Some(name), filings)
            }
            Err(_) => (company_name.map(String::from), Vec::new()),
        };

        self.news
            .fetch_raw_news(&sym, resolved_name.as_deref(), &filings)
            .await
    }
}

fn assemble_overview(
    meta: CompanyMetadata,
    recent_filings: Vec<SecFiling>,
    market_hist: MarketHistory,
    financials: &FinancialsBundle,
) -> StockOverview {
    let ref_period = financials
        .ttm
        .as_ref()
        .or_else(|| financials.annual.last());
    let ref_ratios = financials
        .ttm_ratios
        .as_ref()
        .or_else(|| financials.annual_ratios.last());

    let shares_outstanding = ref_period.and_then(|p| p.shares_outstanding);
    let market_cap = shares_outstanding.map(|s| s * market_hist.quote.price);
    let enterprise_value = match (market_cap, ref_period) {
        (Some(mc), Some(p)) => {
            Some(mc + p.total_debt.unwrap_or(0.0) - p.cash_and_equivalents.unwrap_or(0.0))
        }
        _ => None,
    };

    StockOverview {
        ticker: meta.ticker,
        cik: meta.cik,
        company_name: meta.company_name,
        sic: meta.sic,
        sector: meta.sic_description,
        exchanges: meta.exchanges,
        fiscal_year_end: meta.fiscal_year_end,
        quote: market_hist.quote,
        market_cap,
        enterprise_value,
        shares_outstanding,
        pe_ratio: ref_ratios.and_then(|r| r.pe_ratio),
        ev_to_ebitda: ref_ratios.and_then(|r| r.ev_to_ebitda),
        price_to_fcf: ref_ratios.and_then(|r| r.price_to_fcf),
        latest_revenue: ref_period.and_then(|p| p.revenue),
        latest_net_income: ref_period.and_then(|p| p.net_income),
        latest_free_cash_flow: ref_period.and_then(|p| p.free_cash_flow),
        daily_1y: market_hist.daily_1y,
        weekly_5y: market_hist.weekly_5y,
        recent_filings,
        as_of: Utc::now().to_rfc3339(),
    }
}
