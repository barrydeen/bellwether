use std::collections::HashSet;
use std::time::{Duration, Instant};

use chrono::{DateTime, NaiveDate, Utc};
use quick_xml::events::Event;
use quick_xml::Reader;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

use crate::error::Result;
use crate::sec::{decode_html_entities, strip_html_to_text, truncate_on_char_boundary, SecFiling};

const RSS_USER_AGENT: &str = "BellwetherResearch/0.1";
const NASDAQ_USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0";
const NEWS_FEED_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawNewsItem {
    pub title: String,
    pub source: String,
    pub url: String,
    pub published_at: String,
    pub snippet: Option<String>,
    /// `"news"` or `"sec_filing"`
    pub item_type: String,
}

#[derive(Clone)]
pub struct NewsClient {
    http: Client,
}

impl NewsClient {
    pub fn new(http: Client) -> Self {
        Self { http }
    }

    pub async fn fetch_raw_news(
        &self,
        ticker: &str,
        company_name: Option<&str>,
        recent_filings: &[SecFiling],
    ) -> Result<Vec<RawNewsItem>> {
        let started = Instant::now();
        let sym = ticker.trim().to_uppercase();
        let clean_company = company_name
            .map(simplify_company_name)
            .filter(|s| !s.is_empty());

        let (google_res, yahoo_res, nasdaq_res) = tokio::join!(
            self.fetch_google_news_rss(&sym, clean_company.as_deref()),
            self.fetch_yahoo_finance_rss(&sym),
            self.fetch_nasdaq_news(&sym),
        );

        let mut combined = Vec::new();
        match google_res {
            Ok(items) => combined.extend(items),
            Err(e) => warn!(ticker = %sym, error = %e, "Google News RSS fetch failed"),
        }
        match yahoo_res {
            Ok(items) => {
                // Keep Yahoo RSS headlines that actually mention the ticker or company name
                // (Yahoo's feed often includes general market listicles tagged loosely to a ticker)
                let keywords = relevance_keywords(&sym, clean_company.as_deref());
                for item in items {
                    if is_relevant_item(&item, &keywords) {
                        combined.push(item);
                    }
                }
            }
            Err(e) => warn!(ticker = %sym, error = %e, "Yahoo Finance RSS fetch failed"),
        }
        match nasdaq_res {
            Ok(items) => {
                let keywords = relevance_keywords(&sym, clean_company.as_deref());
                for item in items {
                    if is_relevant_item(&item, &keywords) {
                        combined.push(item);
                    }
                }
            }
            Err(e) => warn!(ticker = %sym, error = %e, "Nasdaq News API fetch failed"),
        }

        // Add recent SEC 8-K (and recent 10-K/10-Q) filings as material event items
        for f in recent_filings
            .iter()
            .filter(|f| f.form == "8-K" || f.form == "8-K/A")
            .take(8)
        {
            let desc = f
                .primary_doc_description
                .as_deref()
                .filter(|d| !d.is_empty())
                .unwrap_or("Current Report (Material Event)");
            let published_at = NaiveDate::parse_from_str(&f.filing_date, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(16, 0, 0))
                .map(|dt| DateTime::<Utc>::from_naive_utc_and_offset(dt, Utc).to_rfc3339())
                .unwrap_or_else(|| Utc::now().to_rfc3339());

            combined.push(RawNewsItem {
                title: format!(
                    "{sym} SEC Form {}: {desc} ({})",
                    f.form, f.filing_date
                ),
                source: "SEC EDGAR 8-K".to_string(),
                url: f.document_url.clone(),
                published_at,
                snippet: Some(format!(
                    "SEC Form {} filed on {} (Accession {}).",
                    f.form, f.filing_date, f.accession_number
                )),
                item_type: "sec_filing".to_string(),
            });
        }

        let deduped = deduplicate_and_sort(combined, 40);
        info!(
            ticker = %sym,
            items = deduped.len(),
            elapsed_ms = started.elapsed().as_millis(),
            "Fetched and deduplicated public news + SEC 8-K feed"
        );
        Ok(deduped)
    }

    async fn fetch_google_news_rss(
        &self,
        ticker: &str,
        company_name: Option<&str>,
    ) -> Result<Vec<RawNewsItem>> {
        let query = match company_name {
            Some(name) => format!("{ticker} OR \"{name}\" stock"),
            None => format!("{ticker} stock"),
        };
        let encoded = urlencoding::encode(&query);
        let url = format!(
            "https://news.google.com/rss/search?q={encoded}&hl=en-US&gl=US&ceid=US:en"
        );
        debug!(url = %url, "Fetching Google News RSS");

        let resp = self
            .http
            .get(&url)
            .timeout(NEWS_FEED_TIMEOUT)
            .header(reqwest::header::USER_AGENT, RSS_USER_AGENT)
            .header(reqwest::header::ACCEPT, "application/rss+xml, application/xml, text/xml")
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(crate::error::DataError::Upstream(format!(
                "Google News RSS HTTP {}",
                resp.status()
            )));
        }

        let xml = resp.text().await?;
        let mut items = parse_rss_items(&xml, "Google News");
        items.truncate(20);
        Ok(items)
    }

    async fn fetch_yahoo_finance_rss(&self, ticker: &str) -> Result<Vec<RawNewsItem>> {
        let url = format!(
            "https://feeds.finance.yahoo.com/rss/2.0/headline?s={ticker}&region=US&lang=en-US"
        );
        debug!(url = %url, "Fetching Yahoo Finance RSS");

        let resp = self
            .http
            .get(&url)
            .timeout(NEWS_FEED_TIMEOUT)
            .header(reqwest::header::USER_AGENT, RSS_USER_AGENT)
            .header(reqwest::header::ACCEPT, "application/rss+xml, application/xml, text/xml")
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(crate::error::DataError::Upstream(format!(
                "Yahoo Finance RSS HTTP {}",
                resp.status()
            )));
        }

        let xml = resp.text().await?;
        let mut items = parse_rss_items(&xml, "Yahoo Finance");
        items.truncate(20);
        Ok(items)
    }

    async fn fetch_nasdaq_news(&self, ticker: &str) -> Result<Vec<RawNewsItem>> {
        let url = format!(
            "https://api.nasdaq.com/api/news/topic/articlebysymbol?q={ticker}|STOCKS&offset=0&limit=15&fallback=true"
        );
        debug!(url = %url, "Fetching Nasdaq symbol news");

        let resp = self
            .http
            .get(&url)
            .timeout(NEWS_FEED_TIMEOUT)
            .header(reqwest::header::USER_AGENT, NASDAQ_USER_AGENT)
            .header(reqwest::header::ACCEPT, "application/json, text/plain, */*")
            .header("Origin", "https://www.nasdaq.com")
            .header("Referer", "https://www.nasdaq.com/")
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(crate::error::DataError::Upstream(format!(
                "Nasdaq news HTTP {}",
                resp.status()
            )));
        }

        let v: serde_json::Value = resp.json().await?;
        let Some(rows) = v.pointer("/data/rows").and_then(|r| r.as_array()) else {
            return Ok(Vec::new());
        };

        let mut items = Vec::new();
        for row in rows {
            let Some(title) = row.get("title").and_then(|x| x.as_str()).map(str::trim) else {
                continue;
            };
            if title.is_empty() {
                continue;
            }
            let raw_url = row.get("url").and_then(|x| x.as_str()).unwrap_or("");
            let url = if raw_url.starts_with("http") {
                raw_url.to_string()
            } else if raw_url.starts_with('/') {
                format!("https://www.nasdaq.com{raw_url}")
            } else {
                continue;
            };
            let source = row
                .get("publisher")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Nasdaq")
                .to_string();
            let published_at = row
                .get("created")
                .and_then(|x| x.as_str())
                .and_then(parse_timestamp)
                .unwrap_or_else(|| Utc::now().to_rfc3339());

            items.push(RawNewsItem {
                title: decode_html_entities(title),
                source,
                url,
                published_at,
                snippet: None,
                item_type: "news".to_string(),
            });
        }
        Ok(items)
    }
}

pub fn parse_rss_items(xml: &str, default_source: &str) -> Vec<RawNewsItem> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut items = Vec::new();
    let mut buf = Vec::new();

    let mut in_item = false;
    let mut current_tag = String::new();

    let mut title = String::new();
    let mut link = String::new();
    let mut pub_date = String::new();
    let mut description = String::new();
    let mut source = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_lowercase();
                if tag == "item" || tag == "entry" {
                    in_item = true;
                    title.clear();
                    link.clear();
                    pub_date.clear();
                    description.clear();
                    source.clear();
                } else if in_item {
                    current_tag = tag;
                    if current_tag == "link" {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"href" {
                                if let Ok(val) = attr.unescape_value() {
                                    link = val.into_owned();
                                }
                            }
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if in_item {
                    let tag = String::from_utf8_lossy(e.name().as_ref()).to_lowercase();
                    if tag == "link" {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"href" {
                                if let Ok(val) = attr.unescape_value() {
                                    link = val.into_owned();
                                }
                            }
                        }
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if in_item {
                    if let Ok(text) = e.unescape() {
                        match current_tag.as_str() {
                            "title" => title.push_str(&text),
                            "link" => link.push_str(&text),
                            "pubdate" | "published" | "updated" => pub_date.push_str(&text),
                            "description" | "summary" => description.push_str(&text),
                            "source" => source.push_str(&text),
                            _ => {}
                        }
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if in_item {
                    let text = String::from_utf8_lossy(e.as_ref());
                    match current_tag.as_str() {
                        "title" => title.push_str(&text),
                        "link" => link.push_str(&text),
                        "description" | "summary" => description.push_str(&text),
                        "source" => source.push_str(&text),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_lowercase();
                if tag == "item" || tag == "entry" {
                    in_item = false;
                    let mut clean_title = decode_html_entities(title.trim());
                    let mut clean_source = decode_html_entities(source.trim());

                    // Google News appends " - Publisher" to title; split cleanly if source is missing
                    if clean_source.is_empty() {
                        if let Some((head, tail)) = clean_title.rsplit_once(" - ") {
                            if tail.len() <= 45 && head.len() >= 15 {
                                clean_source = tail.trim().to_string();
                                clean_title = head.trim().to_string();
                            }
                        }
                    }
                    if clean_source.is_empty() {
                        clean_source = default_source.to_string();
                    }

                    let clean_url = link.trim().to_string();
                    if !clean_title.is_empty() && !clean_url.is_empty() {
                        let snippet_plain = strip_html_to_text(&description).trim().to_string();
                        let snippet = if snippet_plain.is_empty()
                            || snippet_plain.eq_ignore_ascii_case(&clean_title)
                        {
                            None
                        } else {
                            Some(truncate_on_char_boundary(&snippet_plain, 400))
                        };
                        let published_at = parse_timestamp(pub_date.trim())
                            .unwrap_or_else(|| Utc::now().to_rfc3339());

                        items.push(RawNewsItem {
                            title: clean_title,
                            source: clean_source,
                            url: clean_url,
                            published_at,
                            snippet,
                            item_type: "news".to_string(),
                        });
                    }
                } else {
                    current_tag.clear();
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    items
}

pub fn parse_timestamp(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(s) {
        return Some(dt.with_timezone(&Utc).to_rfc3339());
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc).to_rfc3339());
    }
    // Common Nasdaq / human formats like "Dec 1, 2026" or "Nov 30, 2026"
    for fmt in ["%b %e, %Y", "%B %e, %Y", "%Y-%m-%d"] {
        if let Ok(nd) = NaiveDate::parse_from_str(s, fmt) {
            if let Some(ndt) = nd.and_hms_opt(12, 0, 0) {
                return Some(DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc).to_rfc3339());
            }
        }
    }
    None
}

fn deduplicate_and_sort(mut items: Vec<RawNewsItem>, max_items: usize) -> Vec<RawNewsItem> {
    items.sort_by(|a, b| b.published_at.cmp(&a.published_at));

    let mut seen_urls = HashSet::new();
    let mut seen_titles = HashSet::new();
    let mut out = Vec::new();

    for item in items {
        let norm_url = canonical_url(&item.url);
        let norm_title = normalize_title_key(&item.title);
        if seen_urls.contains(&norm_url) || seen_titles.contains(&norm_title) {
            continue;
        }
        seen_urls.insert(norm_url);
        seen_titles.insert(norm_title);
        out.push(item);
        if out.len() >= max_items {
            break;
        }
    }

    out
}

fn canonical_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    // Strip tracking query params after `?` for yahoo/nasdaq while preserving google news unique paths
    if trimmed.contains("news.google.com") {
        trimmed.to_lowercase()
    } else {
        trimmed.split('?').next().unwrap_or(trimmed).to_lowercase()
    }
}

fn normalize_title_key(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .take(64)
        .collect()
}

fn simplify_company_name(name: &str) -> String {
    let mut s = name.trim().to_string();
    for suffix in [
        ", Inc.", " Inc.", " Inc", " Corporation", " Corp.", " Corp", " Holdings", " Ltd.",
        " Ltd", " PLC", " plc", " LLC", " N.V.", " S.A.",
    ] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.trim().to_string();
        }
    }
    s
}

fn relevance_keywords(ticker: &str, company_name: Option<&str>) -> Vec<String> {
    let mut kws = vec![ticker.to_lowercase()];
    if let Some(name) = company_name {
        let lower = name.to_lowercase();
        if lower.len() >= 3 {
            kws.push(lower.clone());
        }
        if let Some(first_word) = lower.split_whitespace().next() {
            if first_word.len() >= 4 && !kws.iter().any(|k| k == first_word) {
                kws.push(first_word.to_string());
            }
        }
    }
    // Common brand alias for Alphabet
    if ticker == "GOOGL" || ticker == "GOOG" {
        kws.push("google".to_string());
        kws.push("alphabet".to_string());
    }
    kws
}

fn is_relevant_item(item: &RawNewsItem, keywords: &[String]) -> bool {
    let haystack = format!(
        "{} {}",
        item.title.to_lowercase(),
        item.snippet.as_deref().unwrap_or("").to_lowercase()
    );
    keywords.iter().any(|kw| haystack.contains(kw))
}
