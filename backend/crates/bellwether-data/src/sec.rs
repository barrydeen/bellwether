use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};
use tracing::{info, warn};

use crate::error::{DataError, Result};

pub const DEFAULT_SEC_USER_AGENT: &str = "BellwetherResearch/0.1 (research@bellwether.local)";
const MAX_FILING_HTML_BYTES: usize = 12 * 1024 * 1024; // 12 MB cap for huge 10-K/10-Q filings
const SEC_JSON_TIMEOUT: Duration = Duration::from_secs(18);
const SEC_FILING_TIMEOUT: Duration = Duration::from_secs(22);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickerEntry {
    pub ticker: String,
    pub company_name: String,
    pub cik: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanyMetadata {
    pub ticker: String,
    pub cik: String,
    pub company_name: String,
    pub sic: Option<String>,
    pub sic_description: Option<String>,
    pub exchanges: Vec<String>,
    pub tickers: Vec<String>,
    pub fiscal_year_end: Option<String>,
    pub entity_type: Option<String>,
    pub website: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecFiling {
    pub form: String,
    pub filing_date: String,
    pub report_date: Option<String>,
    pub accession_number: String,
    pub primary_document: String,
    pub primary_doc_description: Option<String>,
    pub document_url: String,
    pub filing_index_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilingExcerpt {
    pub form: String,
    pub filing_date: String,
    pub report_date: Option<String>,
    pub document_url: String,
    pub business: Option<String>,
    pub risk_factors: Option<String>,
    pub mda: Option<String>,
    pub full_excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilingExcerpts {
    pub ticker: String,
    pub cik: String,
    pub latest_10k: Option<FilingExcerpt>,
    pub latest_10q: Option<FilingExcerpt>,
}

struct TickerCache {
    fetched_at: Instant,
    entries: Vec<TickerEntry>,
    by_ticker: HashMap<String, TickerEntry>,
}

/// Enforces polite SEC EDGAR request pacing (<= 7 requests/sec, well under SEC's 10 req/sec limit).
struct SecRateLimiter {
    last_request: Mutex<Option<Instant>>,
    min_interval: Duration,
}

impl SecRateLimiter {
    fn new(min_interval: Duration) -> Self {
        Self {
            last_request: Mutex::new(None),
            min_interval,
        }
    }

    async fn acquire(&self) {
        let mut guard = self.last_request.lock().await;
        if let Some(prev) = *guard {
            let elapsed = prev.elapsed();
            if elapsed < self.min_interval {
                tokio::time::sleep(self.min_interval - elapsed).await;
            }
        }
        *guard = Some(Instant::now());
    }
}

#[derive(Clone)]
pub struct SecClient {
    http: Client,
    user_agent: Arc<RwLock<String>>,
    limiter: Arc<SecRateLimiter>,
    ticker_cache: Arc<RwLock<Option<TickerCache>>>,
    ticker_refresh_lock: Arc<Mutex<()>>,
}

impl SecClient {
    pub fn new(http: Client, user_agent: Option<String>) -> Self {
        let ua = user_agent
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_SEC_USER_AGENT.to_string());
        Self {
            http,
            user_agent: Arc::new(RwLock::new(ua)),
            // ~6.9 req/sec max (<= 8 req/sec requirement)
            limiter: Arc::new(SecRateLimiter::new(Duration::from_millis(145))),
            ticker_cache: Arc::new(RwLock::new(None)),
            ticker_refresh_lock: Arc::new(Mutex::new(())),
        }
    }

    pub async fn set_user_agent(&self, user_agent: String) {
        if !user_agent.trim().is_empty() {
            let mut guard = self.user_agent.write().await;
            *guard = user_agent.trim().to_string();
        }
    }

    pub async fn user_agent(&self) -> String {
        self.user_agent.read().await.clone()
    }

    async fn get_text(&self, url: &str) -> Result<String> {
        self.get_text_with_limits(url, SEC_JSON_TIMEOUT, None).await
    }

    async fn get_text_with_limits(
        &self,
        url: &str,
        req_timeout: Duration,
        max_bytes: Option<usize>,
    ) -> Result<String> {
        let mut attempt = 0u8;
        loop {
            attempt += 1;
            self.limiter.acquire().await;
            let ua = self.user_agent().await;
            let started = Instant::now();

            let send_res = self
                .http
                .get(url)
                .timeout(req_timeout)
                .header(reqwest::header::USER_AGENT, ua)
                .header(reqwest::header::ACCEPT, "application/json, text/html, */*")
                .send()
                .await;

            let mut resp = match send_res {
                Ok(r) => r,
                Err(e) => {
                    let elapsed_ms = started.elapsed().as_millis();
                    if attempt == 1 && (e.is_connect() || e.is_request() || e.is_timeout()) {
                        warn!(
                            url = %url,
                            elapsed_ms,
                            error = %e,
                            "Transient SEC EDGAR error; retrying once"
                        );
                        continue;
                    }
                    warn!(url = %url, elapsed_ms, error = %e, "SEC EDGAR request failed");
                    return Err(DataError::Http(e));
                }
            };

            let status = resp.status();
            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                warn!(url = %url, status = %status, elapsed_ms = started.elapsed().as_millis(), "SEC EDGAR rate limited");
                return Err(DataError::RateLimited(format!(
                    "SEC EDGAR returned 429 for {url}"
                )));
            }
            if status == reqwest::StatusCode::NOT_FOUND {
                warn!(url = %url, status = %status, elapsed_ms = started.elapsed().as_millis(), "SEC EDGAR resource not found");
                return Err(DataError::NotFound(format!("SEC resource not found: {url}")));
            }
            if !status.is_success() {
                warn!(url = %url, status = %status, elapsed_ms = started.elapsed().as_millis(), "SEC EDGAR upstream error");
                return Err(DataError::Upstream(format!(
                    "SEC EDGAR returned HTTP {status} for {url}"
                )));
            }

            let body = if let Some(cap) = max_bytes {
                let mut buf = Vec::with_capacity(cap.min(512 * 1024));
                while let Some(chunk) = resp.chunk().await? {
                    let remaining = cap.saturating_sub(buf.len());
                    if remaining == 0 {
                        break;
                    }
                    if chunk.len() <= remaining {
                        buf.extend_from_slice(&chunk);
                    } else {
                        buf.extend_from_slice(&chunk[..remaining]);
                        break;
                    }
                }
                String::from_utf8_lossy(&buf).into_owned()
            } else {
                resp.text().await?
            };

            info!(
                url = %url,
                status = %status.as_u16(),
                bytes = body.len(),
                elapsed_ms = started.elapsed().as_millis(),
                "Fetched SEC EDGAR resource"
            );
            return Ok(body);
        }
    }

    async fn ensure_ticker_cache(&self) -> Result<()> {
        {
            let guard = self.ticker_cache.read().await;
            if let Some(cache) = guard.as_ref() {
                if cache.fetched_at.elapsed() < Duration::from_secs(60 * 60 * 24) {
                    return Ok(());
                }
            }
        }

        // Serialize cold-start / expired cache refreshes to prevent duplicate downloads
        let _refresh_guard = self.ticker_refresh_lock.lock().await;
        {
            let guard = self.ticker_cache.read().await;
            if let Some(cache) = guard.as_ref() {
                if cache.fetched_at.elapsed() < Duration::from_secs(60 * 60 * 24) {
                    return Ok(());
                }
            }
        }

        let body = self
            .get_text("https://www.sec.gov/files/company_tickers.json")
            .await?;

        #[derive(Deserialize)]
        struct RawTickerRow {
            cik_str: serde_json::Value,
            ticker: String,
            title: String,
        }

        let raw_map: HashMap<String, RawTickerRow> = serde_json::from_str(&body)?;
        let mut entries = Vec::with_capacity(raw_map.len());
        let mut by_ticker = HashMap::with_capacity(raw_map.len());

        for (_, row) in raw_map {
            let cik_num: u64 = match &row.cik_str {
                serde_json::Value::Number(n) => n.as_u64().unwrap_or(0),
                serde_json::Value::String(s) => s.trim().parse::<u64>().unwrap_or(0),
                _ => 0,
            };
            if cik_num == 0 {
                continue;
            }
            let cik = format!("{cik_num:010}");
            let ticker = row.ticker.trim().to_uppercase();
            let entry = TickerEntry {
                ticker: ticker.clone(),
                company_name: row.title.trim().to_string(),
                cik,
            };
            by_ticker.entry(ticker).or_insert_with(|| entry.clone());
            entries.push(entry);
        }

        entries.sort_by(|a, b| a.ticker.cmp(&b.ticker));

        let mut guard = self.ticker_cache.write().await;
        *guard = Some(TickerCache {
            fetched_at: Instant::now(),
            entries,
            by_ticker,
        });
        Ok(())
    }

    pub async fn search_tickers(&self, query: &str, limit: usize) -> Result<Vec<TickerEntry>> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        self.ensure_ticker_cache().await?;
        let guard = self.ticker_cache.read().await;
        let cache = guard
            .as_ref()
            .ok_or_else(|| DataError::Upstream("Ticker cache unavailable".into()))?;

        let q_upper = q.to_uppercase();
        let q_lower = q.to_lowercase();
        let cap = limit.clamp(1, 50);

        let mut scored: Vec<(u8, usize, &TickerEntry)> = Vec::new();
        for entry in &cache.entries {
            let name_lower = entry.company_name.to_lowercase();
            let score = if entry.ticker == q_upper {
                0
            } else if entry.ticker.starts_with(&q_upper) {
                1
            } else if name_lower.starts_with(&q_lower) {
                2
            } else if entry.ticker.contains(&q_upper) {
                3
            } else if name_lower.contains(&q_lower) {
                4
            } else {
                continue;
            };
            scored.push((score, entry.ticker.len(), entry));
        }

        scored.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.ticker.cmp(&b.2.ticker))
        });

        Ok(scored.into_iter().take(cap).map(|(_, _, e)| e.clone()).collect())
    }

    pub async fn resolve_ticker(&self, ticker: &str) -> Result<TickerEntry> {
        let norm = ticker.trim().to_uppercase();
        if norm.is_empty() {
            return Err(DataError::InvalidInput("Ticker cannot be empty".into()));
        }
        self.ensure_ticker_cache().await?;
        let guard = self.ticker_cache.read().await;
        let cache = guard
            .as_ref()
            .ok_or_else(|| DataError::Upstream("Ticker cache unavailable".into()))?;

        if let Some(entry) = cache.by_ticker.get(&norm) {
            return Ok(entry.clone());
        }
        // Handle class share punctuation variants (e.g., BRK.B <-> BRK-B)
        let alt_dash = norm.replace('.', "-");
        if let Some(entry) = cache.by_ticker.get(&alt_dash) {
            return Ok(entry.clone());
        }
        let alt_dot = norm.replace('-', ".");
        if let Some(entry) = cache.by_ticker.get(&alt_dot) {
            return Ok(entry.clone());
        }

        Err(DataError::NotFound(format!(
            "Ticker '{norm}' not found in SEC EDGAR company_tickers.json"
        )))
    }

    pub async fn fetch_submissions(
        &self,
        ticker: &str,
        cik: &str,
    ) -> Result<(CompanyMetadata, Vec<SecFiling>)> {
        let cik_padded = pad_cik(cik)?;
        let cik_numeric = cik_padded.trim_start_matches('0');
        let url = format!("https://data.sec.gov/submissions/CIK{cik_padded}.json");
        let body = self.get_text(&url).await?;
        let v: serde_json::Value = serde_json::from_str(&body)?;

        let company_name = v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or(ticker)
            .to_string();
        let sic = v
            .get("sic")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        let sic_description = v
            .get("sicDescription")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        let fiscal_year_end = v
            .get("fiscalYearEnd")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        let entity_type = v
            .get("entityType")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        let website = v
            .get("website")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);

        let exchanges: Vec<String> = v
            .get("exchanges")
            .and_then(|x| x.as_array())
            .map(|arr| {
                let mut seen = Vec::new();
                for item in arr {
                    if let Some(s) = item.as_str() {
                        if !s.is_empty() && !seen.iter().any(|x| x == s) {
                            seen.push(s.to_string());
                        }
                    }
                }
                seen
            })
            .unwrap_or_default();

        let tickers: Vec<String> = v
            .get("tickers")
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_else(|| vec![ticker.to_uppercase()]);

        let meta = CompanyMetadata {
            ticker: ticker.to_uppercase(),
            cik: cik_padded.clone(),
            company_name,
            sic,
            sic_description,
            exchanges,
            tickers,
            fiscal_year_end,
            entity_type,
            website,
        };

        let mut filings = Vec::new();
        if let Some(recent) = v.pointer("/filings/recent") {
            let forms = str_vec(recent.get("form"));
            let filing_dates = str_vec(recent.get("filingDate"));
            let report_dates = str_vec(recent.get("reportDate"));
            let accessions = str_vec(recent.get("accessionNumber"));
            let primary_docs = str_vec(recent.get("primaryDocument"));
            let primary_descs = str_vec(recent.get("primaryDocDescription"));

            let len = forms
                .len()
                .min(filing_dates.len())
                .min(accessions.len())
                .min(primary_docs.len());

            for i in 0..len {
                let form = &forms[i];
                if !matches!(
                    form.as_str(),
                    "10-K" | "10-K/A" | "10-Q" | "10-Q/A" | "8-K" | "8-K/A" | "DEF 14A" | "20-F"
                ) {
                    continue;
                }
                let acc = &accessions[i];
                let acc_nodash = acc.replace('-', "");
                let primary_doc = &primary_docs[i];
                let document_url = format!(
                    "https://www.sec.gov/Archives/edgar/data/{cik_numeric}/{acc_nodash}/{primary_doc}"
                );
                let filing_index_url = format!(
                    "https://www.sec.gov/Archives/edgar/data/{cik_numeric}/{acc_nodash}/{acc}-index.htm"
                );
                let report_date = report_dates
                    .get(i)
                    .filter(|s| !s.is_empty())
                    .cloned();
                let primary_doc_description = primary_descs
                    .get(i)
                    .filter(|s| !s.is_empty())
                    .cloned();

                filings.push(SecFiling {
                    form: form.clone(),
                    filing_date: filing_dates[i].clone(),
                    report_date,
                    accession_number: acc.clone(),
                    primary_document: primary_doc.clone(),
                    primary_doc_description,
                    document_url,
                    filing_index_url,
                });

                if filings.len() >= 45 {
                    break;
                }
            }
        }

        Ok((meta, filings))
    }

    pub async fn fetch_company_facts(&self, cik: &str) -> Result<serde_json::Value> {
        let cik_padded = pad_cik(cik)?;
        let url = format!("https://data.sec.gov/api/xbrl/companyfacts/CIK{cik_padded}.json");
        let body = self.get_text(&url).await?;
        let val: serde_json::Value = serde_json::from_str(&body)?;
        Ok(val)
    }

    pub async fn fetch_filing_excerpts(
        &self,
        ticker: &str,
        cik: &str,
        filings: &[SecFiling],
    ) -> Result<FilingExcerpts> {
        let cik_padded = pad_cik(cik)?;

        let filing_10k = filings
            .iter()
            .find(|f| f.form == "10-K" || f.form == "20-F")
            .or_else(|| filings.iter().find(|f| f.form == "10-K/A"));

        let filing_10q = filings.iter().find(|f| f.form == "10-Q");

        let latest_10k = match filing_10k {
            Some(f) => match self.fetch_and_extract_filing(f, true).await {
                Ok(ex) => Some(ex),
                Err(e) => {
                    tracing::warn!(ticker = %ticker, form = %f.form, error = %e, "Failed to extract 10-K excerpt");
                    None
                }
            },
            None => None,
        };

        let latest_10q = match filing_10q {
            Some(f) => match self.fetch_and_extract_filing(f, false).await {
                Ok(ex) => Some(ex),
                Err(e) => {
                    tracing::warn!(ticker = %ticker, form = %f.form, error = %e, "Failed to extract 10-Q excerpt");
                    None
                }
            },
            None => None,
        };

        Ok(FilingExcerpts {
            ticker: ticker.to_uppercase(),
            cik: cik_padded,
            latest_10k,
            latest_10q,
        })
    }

    async fn fetch_and_extract_filing(
        &self,
        filing: &SecFiling,
        is_annual: bool,
    ) -> Result<FilingExcerpt> {
        let html = self
            .get_text_with_limits(
                &filing.document_url,
                SEC_FILING_TIMEOUT,
                Some(MAX_FILING_HTML_BYTES),
            )
            .await?;

        let filing_cloned = filing.clone();
        tokio::task::spawn_blocking(move || extract_filing_excerpt_sync(&filing_cloned, &html, is_annual))
            .await
            .map_err(|e| DataError::Parse(format!("Filing extraction task failed: {e}")))
    }
}

fn extract_filing_excerpt_sync(
    filing: &SecFiling,
    html: &str,
    is_annual: bool,
) -> FilingExcerpt {
    let plain = strip_html_to_text(html);

    if is_annual {
        let business = extract_section(
            &plain,
            r"(?i)\bITEM\s+1\s*[\.\:\-\u{2013}\u{2014}]\s*BUSINESS\b",
            r"(?i)\bITEM\s+1A\s*[\.\:\-\u{2013}\u{2014}]?\s*RISK\s+FACTORS\b",
            5_500,
        );
        let risk_factors = extract_section(
            &plain,
            r"(?i)\bITEM\s+1A\s*[\.\:\-\u{2013}\u{2014}]?\s*RISK\s+FACTORS\b",
            r"(?i)\bITEM\s+1[BC]\s*[\.\:\-\u{2013}\u{2014}]|\bITEM\s+2\s*[\.\:\-\u{2013}\u{2014}]?\s*PROPERTIES\b",
            5_500,
        );
        let mda = extract_section(
            &plain,
            r"(?i)\bITEM\s+7\s*[\.\:\-\u{2013}\u{2014}]\s*MANAGEMENT['\u{2019}]?S\s+DISCUSSION",
            r"(?i)\bITEM\s+7A\s*[\.\:\-\u{2013}\u{2014}]|\bITEM\s+8\s*[\.\:\-\u{2013}\u{2014}]?\s*FINANCIAL\s+STATEMENTS\b",
            6_500,
        );

        let full_excerpt = assemble_excerpt(
            &filing.form,
            &filing.filing_date,
            business.as_deref(),
            risk_factors.as_deref(),
            mda.as_deref(),
            &plain,
            18_000,
        );

        FilingExcerpt {
            form: filing.form.clone(),
            filing_date: filing.filing_date.clone(),
            report_date: filing.report_date.clone(),
            document_url: filing.document_url.clone(),
            business,
            risk_factors,
            mda,
            full_excerpt,
        }
    } else {
        let mda = extract_section(
            &plain,
            r"(?i)\bITEM\s+2\s*[\.\:\-\u{2013}\u{2014}]\s*MANAGEMENT['\u{2019}]?S\s+DISCUSSION",
            r"(?i)\bITEM\s+3\s*[\.\:\-\u{2013}\u{2014}]?\s*QUANTITATIVE|\bITEM\s+4\s*[\.\:\-\u{2013}\u{2014}]?\s*CONTROLS",
            5_000,
        );
        let risk_factors = extract_section(
            &plain,
            r"(?i)\bITEM\s+1A\s*[\.\:\-\u{2013}\u{2014}]?\s*RISK\s+FACTORS\b",
            r"(?i)\bITEM\s+2\s*[\.\:\-\u{2013}\u{2014}]?\s*UNREGISTERED|\bITEM\s+5\b|\bITEM\s+6\b",
            2_500,
        );
        let full_excerpt = assemble_excerpt(
            &filing.form,
            &filing.filing_date,
            None,
            risk_factors.as_deref(),
            mda.as_deref(),
            &plain,
            7_500,
        );

        FilingExcerpt {
            form: filing.form.clone(),
            filing_date: filing.filing_date.clone(),
            report_date: filing.report_date.clone(),
            document_url: filing.document_url.clone(),
            business: None,
            risk_factors,
            mda,
            full_excerpt,
        }
    }
}

pub fn pad_cik(cik: &str) -> Result<String> {
    let digits: String = cik.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return Err(DataError::InvalidInput(format!("Invalid CIK: {cik}")));
    }
    let num: u64 = digits
        .parse()
        .map_err(|_| DataError::InvalidInput(format!("Invalid CIK: {cik}")))?;
    Ok(format!("{num:010}"))
}

fn str_vec(val: Option<&serde_json::Value>) -> Vec<String> {
    val.and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|x| x.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Converts SEC Inline XBRL / HTML filing content into clean readable plain text.
pub fn strip_html_to_text(html: &str) -> String {
    // Remove script, style, and ix:header / ix:hidden blocks (Inline XBRL hidden metadata)
    let mut cleaned = remove_tag_blocks(html, "script");
    cleaned = remove_tag_blocks(&cleaned, "style");
    cleaned = remove_tag_blocks(&cleaned, "ix:header");
    cleaned = remove_tag_blocks(&cleaned, "ix:hidden");

    // Stream through HTML bytes/chars: turn block-ending tags into newlines, strip all tags.
    let mut out = String::with_capacity(cleaned.len() / 3);
    let mut in_tag = false;
    let mut tag_buf = String::new();

    for ch in cleaned.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag_buf.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                let t = tag_buf.trim().to_ascii_lowercase();
                if t.starts_with("/p")
                    || t.starts_with("/div")
                    || t.starts_with("/tr")
                    || t.starts_with("/li")
                    || t.starts_with("/h1")
                    || t.starts_with("/h2")
                    || t.starts_with("/h3")
                    || t.starts_with("/h4")
                    || t.starts_with("br")
                {
                    out.push('\n');
                } else if t.starts_with("/td") || t.starts_with("/th") {
                    out.push(' ');
                }
            }
            _ if in_tag => {
                if tag_buf.len() < 32 {
                    tag_buf.push(ch);
                }
            }
            _ => out.push(ch),
        }
    }

    let decoded = decode_html_entities(&out);
    normalize_whitespace(&decoded)
}

fn remove_tag_blocks(input: &str, tag: &str) -> String {
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let lower = input.to_ascii_lowercase();
    let mut result = String::with_capacity(input.len());
    let mut pos = 0;

    while pos < input.len() {
        if let Some(rel_start) = lower[pos..].find(&open_pat) {
            let start = pos + rel_start;
            result.push_str(&input[pos..start]);
            if let Some(rel_end) = lower[start..].find(&close_pat) {
                pos = start + rel_end + close_pat.len();
            } else {
                break;
            }
        } else {
            result.push_str(&input[pos..]);
            break;
        }
    }
    result
}

pub fn decode_html_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            // Bound lookahead to 14 bytes so bare '&' never scans megabytes of filing text
            let lookahead_end = floor_char_boundary(s, (i + 14).min(bytes.len()));
            if let Some(semi) = s[i..lookahead_end].find(';') {
                if semi <= 12 {
                    let entity = &s[i + 1..i + semi];
                    let replacement = match entity {
                        "amp" => Some("&".to_string()),
                        "lt" => Some("<".to_string()),
                        "gt" => Some(">".to_string()),
                        "quot" => Some("\"".to_string()),
                        "apos" => Some("'".to_string()),
                        "nbsp" | "#160" | "#xA0" | "#xa0" => Some(" ".to_string()),
                        "mdash" | "#8212" | "#x2014" => Some("—".to_string()),
                        "ndash" | "#8211" | "#x2013" => Some("–".to_string()),
                        "rsquo" | "lsquo" | "#8217" | "#8216" | "#39" | "#x2019" | "#x2018" => {
                            Some("'".to_string())
                        }
                        "rdquo" | "ldquo" | "#8220" | "#8221" | "#x201C" | "#x201D" => {
                            Some("\"".to_string())
                        }
                        "bull" | "#8226" => Some("•".to_string()),
                        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                            u32::from_str_radix(&entity[2..], 16)
                                .ok()
                                .and_then(char::from_u32)
                                .map(|c| c.to_string())
                        }
                        _ if entity.starts_with('#') => entity[1..]
                            .parse::<u32>()
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string()),
                        _ => None,
                    };
                    if let Some(rep) = replacement {
                        out.push_str(&rep);
                        i += semi + 1;
                        continue;
                    }
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn normalize_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank_lines = 0u32;
    for raw_line in s.lines() {
        let collapsed: String = raw_line
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if collapsed.is_empty() {
            blank_lines += 1;
            if blank_lines <= 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            blank_lines = 0;
            out.push_str(&collapsed);
            out.push('\n');
        }
    }
    out
}

/// Extracts a bounded prose section from plain SEC filing text, skipping Table-of-Contents matches.
fn extract_section(
    text: &str,
    start_pattern: &str,
    end_pattern: &str,
    max_chars: usize,
) -> Option<String> {
    let start_re = Regex::new(start_pattern).ok()?;
    let end_re = Regex::new(end_pattern).ok()?;

    let matches: Vec<regex::Match<'_>> = start_re.find_iter(text).collect();
    if matches.is_empty() {
        return None;
    }

    // Evaluate candidate starts and pick the one with the richest body (skipping TOC entries where
    // the next Item heading appears within a couple hundred characters).
    let mut best_slice: Option<&str> = None;
    let mut best_len: usize = 0;

    for m in matches {
        let start = m.start();
        let after = &text[m.end()..];
        let end_offset = end_re
            .find(after)
            .map(|em| m.end() + em.start())
            .unwrap_or_else(|| text.len());

        let span_len = end_offset.saturating_sub(start);
        // TOC lines usually have < 400 chars before the next Item heading; real sections have thousands.
        if span_len > best_len && span_len > 400 {
            best_len = span_len;
            best_slice = Some(&text[start..end_offset]);
        }
    }

    let slice = best_slice?;
    Some(truncate_on_char_boundary(slice.trim(), max_chars))
}

fn assemble_excerpt(
    form: &str,
    filing_date: &str,
    business: Option<&str>,
    risk_factors: Option<&str>,
    mda: Option<&str>,
    fallback_plain: &str,
    max_total_chars: usize,
) -> String {
    let mut parts = Vec::new();
    parts.push(format!("=== SEC {form} (Filed {filing_date}) ==="));

    if let Some(b) = business {
        parts.push(format!("--- Business Overview ---\n{b}"));
    }
    if let Some(r) = risk_factors {
        parts.push(format!("--- Risk Factors ---\n{r}"));
    }
    if let Some(m) = mda {
        parts.push(format!("--- Management's Discussion & Analysis ---\n{m}"));
    }

    if parts.len() == 1 {
        // Fallback: skip the cover page / TOC (~3% in) and take clean prose
        let skip = (fallback_plain.len() / 20).min(fallback_plain.len());
        let start = floor_char_boundary(fallback_plain, skip);
        parts.push(truncate_on_char_boundary(
            &fallback_plain[start..],
            max_total_chars,
        ));
    }

    truncate_on_char_boundary(&parts.join("\n\n"), max_total_chars)
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

pub fn truncate_on_char_boundary(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let end_byte = s
        .char_indices()
        .nth(max_chars)
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    let cut = &s[..end_byte];
    // Try to cut cleanly at a sentence or whitespace boundary
    if let Some(pos) = cut.rfind('\n').filter(|&p| p > end_byte * 3 / 4) {
        format!("{}\n[...truncated]", cut[..pos].trim_end())
    } else if let Some(pos) = cut.rfind(' ').filter(|&p| p > end_byte * 3 / 4) {
        format!("{} [...truncated]", cut[..pos].trim_end())
    } else {
        format!("{cut} [...truncated]")
    }
}
