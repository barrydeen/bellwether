use std::collections::BTreeMap;
use std::time::{Duration as StdDuration, Instant};

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

use crate::error::{DataError, Result};

const YAHOO_USER_AGENT: &str = "BellwetherResearch/0.1";
const NASDAQ_USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0";
const YAHOO_TIMEOUT: StdDuration = StdDuration::from_secs(8);
const NASDAQ_TIMEOUT: StdDuration = StdDuration::from_secs(10);
const STOOQ_TIMEOUT: StdDuration = StdDuration::from_secs(8);
const MARKET_OVERALL_TIMEOUT: StdDuration = StdDuration::from_secs(25);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricePoint {
    pub date: String,
    pub open: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub close: f64,
    pub volume: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketQuote {
    pub ticker: String,
    pub price: f64,
    pub previous_close: Option<f64>,
    pub change: Option<f64>,
    pub change_pct: Option<f64>,
    pub fifty_two_week_high: Option<f64>,
    pub fifty_two_week_low: Option<f64>,
    pub currency: String,
    pub exchange: Option<String>,
    pub volume: Option<u64>,
    pub as_of: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketHistory {
    pub quote: MarketQuote,
    pub daily_1y: Vec<PricePoint>,
    pub weekly_5y: Vec<PricePoint>,
}

#[derive(Clone)]
pub struct MarketClient {
    http: Client,
}

impl MarketClient {
    pub fn new(http: Client) -> Self {
        Self { http }
    }

    pub async fn fetch_market_history(&self, ticker: &str) -> Result<MarketHistory> {
        let sym = ticker.trim().to_uppercase();
        if sym.is_empty() {
            return Err(DataError::InvalidInput("Ticker cannot be empty".into()));
        }

        let started = Instant::now();
        let res = tokio::time::timeout(
            MARKET_OVERALL_TIMEOUT,
            self.fetch_market_history_inner(&sym),
        )
        .await
        .map_err(|_| {
            warn!(
                ticker = %sym,
                elapsed_ms = started.elapsed().as_millis(),
                "Market data fetch timed out across all providers"
            );
            DataError::Upstream(format!(
                "Market data fetch timed out after {}s for {sym}",
                MARKET_OVERALL_TIMEOUT.as_secs()
            ))
        })?;

        if let Ok(ref hist) = res {
            info!(
                ticker = %sym,
                source = %hist.quote.source,
                price = hist.quote.price,
                daily_pts = hist.daily_1y.len(),
                weekly_pts = hist.weekly_5y.len(),
                elapsed_ms = started.elapsed().as_millis(),
                "Fetched market price history"
            );
        }
        res
    }

    async fn fetch_market_history_inner(&self, sym: &str) -> Result<MarketHistory> {
        // Primary: Yahoo Finance public chart API
        match self.fetch_yahoo(sym).await {
            Ok(hist) => return Ok(hist),
            Err(e) => {
                warn!(ticker = %sym, error = %e, "Yahoo Finance failed, trying Nasdaq public API fallback");
            }
        }

        // Fallback 1: Nasdaq public quote + 5y historical API (covers both NASDAQ and NYSE stocks)
        match self.fetch_nasdaq(sym).await {
            Ok(hist) => return Ok(hist),
            Err(e) => {
                warn!(ticker = %sym, error = %e, "Nasdaq API failed, trying Stooq CSV fallback");
            }
        }

        // Fallback 2: Stooq CSV
        self.fetch_stooq(sym).await
    }

    /// Lightweight fallback to fetch total market capitalization from Nasdaq's public summary API
    /// (works for both NYSE & NASDAQ equities). Used only when SEC EDGAR `companyfacts` omits
    /// dimensional multi-class share counts (e.g., Visa `V`).
    pub async fn fetch_market_cap_fallback(&self, ticker: &str) -> Result<Option<f64>> {
        let sym = ticker.trim().to_uppercase();
        if sym.is_empty() {
            return Ok(None);
        }
        let url = format!(
            "https://api.nasdaq.com/api/quote/{sym}/summary?assetclass=stocks"
        );
        let started = Instant::now();
        let resp = self
            .http
            .get(&url)
            .timeout(NASDAQ_TIMEOUT)
            .header(reqwest::header::USER_AGENT, NASDAQ_USER_AGENT)
            .header(reqwest::header::ACCEPT, "application/json, text/plain, */*")
            .header("Origin", "https://www.nasdaq.com")
            .header("Referer", "https://www.nasdaq.com/")
            .send()
            .await?;

        if !resp.status().is_success() {
            warn!(
                ticker = %sym,
                status = %resp.status(),
                elapsed_ms = started.elapsed().as_millis(),
                "Nasdaq summary MarketCap fallback returned non-200"
            );
            return Ok(None);
        }

        let v: serde_json::Value = resp.json().await?;
        let mc = v
            .pointer("/data/summaryData/MarketCap/value")
            .and_then(|x| x.as_str())
            .and_then(|s| parse_dollar_f64(Some(s)))
            .filter(|&val| val > 0.0);

        if let Some(val) = mc {
            info!(
                ticker = %sym,
                market_cap = val,
                elapsed_ms = started.elapsed().as_millis(),
                "Fetched MarketCap fallback from Nasdaq summary API"
            );
        }
        Ok(mc)
    }

    async fn fetch_yahoo(&self, ticker: &str) -> Result<MarketHistory> {
        let yahoo_sym = ticker.replace('.', "-");
        let (daily_json, weekly_json) = tokio::try_join!(
            self.fetch_yahoo_chart_json(&yahoo_sym, "1y", "1d"),
            self.fetch_yahoo_chart_json(&yahoo_sym, "5y", "1wk"),
        )?;

        let (mut quote, daily_1y) = parse_yahoo_chart(&daily_json, ticker)?;
        let (_, weekly_5y) = parse_yahoo_chart(&weekly_json, ticker)?;

        // Refine 52-week high/low from daily_1y if missing in meta
        if quote.fifty_two_week_high.is_none() {
            quote.fifty_two_week_high = daily_1y
                .iter()
                .filter_map(|p| p.high.or(Some(p.close)))
                .reduce(f64::max);
        }
        if quote.fifty_two_week_low.is_none() {
            quote.fifty_two_week_low = daily_1y
                .iter()
                .filter_map(|p| p.low.or(Some(p.close)))
                .reduce(f64::min);
        }

        Ok(MarketHistory {
            quote,
            daily_1y,
            weekly_5y,
        })
    }

    async fn fetch_yahoo_chart_json(
        &self,
        yahoo_sym: &str,
        range: &str,
        interval: &str,
    ) -> Result<serde_json::Value> {
        let mut last_err = None;
        for host in ["query1.finance.yahoo.com", "query2.finance.yahoo.com"] {
            let url = format!(
                "https://{host}/v8/finance/chart/{yahoo_sym}?range={range}&interval={interval}&includePrePost=false"
            );
            debug!(url = %url, "Fetching Yahoo Finance chart");
            let resp = self
                .http
                .get(&url)
                .timeout(YAHOO_TIMEOUT)
                .header(reqwest::header::USER_AGENT, YAHOO_USER_AGENT)
                .header(reqwest::header::ACCEPT, "application/json")
                .send()
                .await;

            match resp {
                Ok(r) => {
                    let status = r.status();
                    if status.is_success() {
                        let v: serde_json::Value = r.json().await?;
                        return Ok(v);
                    }
                    if status == reqwest::StatusCode::NOT_FOUND {
                        return Err(DataError::NotFound(format!(
                            "Yahoo chart symbol not found: {yahoo_sym}"
                        )));
                    }
                    last_err = Some(if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                        DataError::RateLimited(format!("Yahoo chart 429 on {host}"))
                    } else {
                        DataError::Upstream(format!("Yahoo chart HTTP {status} on {host}"))
                    });
                }
                Err(e) => {
                    last_err = Some(DataError::Http(e));
                }
            }
        }
        Err(last_err.unwrap_or_else(|| DataError::Upstream("Yahoo Finance request failed".into())))
    }

    async fn fetch_nasdaq(&self, ticker: &str) -> Result<MarketHistory> {
        let today = Utc::now().date_naive();
        let from_date = today - Duration::days(365 * 5 + 10);

        let info_url =
            format!("https://api.nasdaq.com/api/quote/{ticker}/info?assetclass=stocks");
        let hist_url = format!(
            "https://api.nasdaq.com/api/quote/{ticker}/historical?assetclass=stocks&fromdate={}&limit=9999&todate={}",
            from_date.format("%Y-%m-%d"),
            today.format("%Y-%m-%d"),
        );

        let (info_resp, hist_resp) = tokio::try_join!(
            self.http
                .get(&info_url)
                .timeout(NASDAQ_TIMEOUT)
                .header(reqwest::header::USER_AGENT, NASDAQ_USER_AGENT)
                .header(reqwest::header::ACCEPT, "application/json, text/plain, */*")
                .header("Origin", "https://www.nasdaq.com")
                .header("Referer", "https://www.nasdaq.com/")
                .send(),
            self.http
                .get(&hist_url)
                .timeout(NASDAQ_TIMEOUT)
                .header(reqwest::header::USER_AGENT, NASDAQ_USER_AGENT)
                .header(reqwest::header::ACCEPT, "application/json, text/plain, */*")
                .header("Origin", "https://www.nasdaq.com")
                .header("Referer", "https://www.nasdaq.com/")
                .send(),
        )?;

        if !info_resp.status().is_success() {
            return Err(DataError::Upstream(format!(
                "Nasdaq info HTTP {}",
                info_resp.status()
            )));
        }
        if !hist_resp.status().is_success() {
            return Err(DataError::Upstream(format!(
                "Nasdaq historical HTTP {}",
                hist_resp.status()
            )));
        }

        let info_json: serde_json::Value = info_resp.json().await?;
        let hist_json: serde_json::Value = hist_resp.json().await?;

        let data = info_json
            .get("data")
            .filter(|v| !v.is_null())
            .ok_or_else(|| DataError::NotFound(format!("Nasdaq quote not found for {ticker}")))?;

        let primary = data
            .get("primaryData")
            .ok_or_else(|| DataError::Parse("Missing Nasdaq primaryData".into()))?;

        let price = parse_dollar_f64(primary.get("lastSalePrice").and_then(|v| v.as_str()))
            .ok_or_else(|| DataError::Parse("Unable to parse Nasdaq lastSalePrice".into()))?;
        let change = parse_dollar_f64(primary.get("netChange").and_then(|v| v.as_str()));
        let change_pct = parse_pct_f64(primary.get("percentageChange").and_then(|v| v.as_str()));
        let previous_close = change.map(|c| price - c);
        let volume = parse_commas_u64(primary.get("volume").and_then(|v| v.as_str()));
        let exchange = data
            .get("exchange")
            .and_then(|v| v.as_str())
            .map(String::from);

        let (low_52, high_52) = data
            .pointer("/keyStats/fiftyTwoWeekHighLow/value")
            .and_then(|v| v.as_str())
            .and_then(parse_range_pair)
            .unwrap_or((None, None));

        let mut all_daily = parse_nasdaq_rows(&hist_json);
        all_daily.sort_by(|a, b| a.date.cmp(&b.date));

        let one_year_ago = (today - Duration::days(366)).format("%Y-%m-%d").to_string();
        let daily_1y: Vec<PricePoint> = all_daily
            .iter()
            .filter(|p| p.date >= one_year_ago)
            .cloned()
            .collect();
        let weekly_5y = resample_daily_to_weekly(&all_daily);

        let fifty_two_week_high = high_52.or_else(|| {
            daily_1y
                .iter()
                .filter_map(|p| p.high.or(Some(p.close)))
                .reduce(f64::max)
        });
        let fifty_two_week_low = low_52.or_else(|| {
            daily_1y
                .iter()
                .filter_map(|p| p.low.or(Some(p.close)))
                .reduce(f64::min)
        });

        let quote = MarketQuote {
            ticker: ticker.to_string(),
            price,
            previous_close,
            change,
            change_pct,
            fifty_two_week_high,
            fifty_two_week_low,
            currency: "USD".to_string(),
            exchange,
            volume,
            as_of: Utc::now().to_rfc3339(),
            source: "nasdaq".to_string(),
        };

        Ok(MarketHistory {
            quote,
            daily_1y,
            weekly_5y,
        })
    }

    async fn fetch_stooq(&self, ticker: &str) -> Result<MarketHistory> {
        let stooq_sym = ticker.to_lowercase().replace('.', "-");
        let url = format!("https://stooq.com/q/d/l/?s={stooq_sym}.us&i=d");
        debug!(url = %url, "Fetching Stooq CSV fallback");
        let resp = self
            .http
            .get(&url)
            .timeout(STOOQ_TIMEOUT)
            .header(reqwest::header::USER_AGENT, YAHOO_USER_AGENT)
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(DataError::Upstream(format!(
                "Stooq returned HTTP {}",
                resp.status()
            )));
        }

        let body = resp.text().await?;
        if !body.starts_with("Date,") {
            return Err(DataError::Upstream(
                "Stooq did not return CSV data (possibly unavailable or gated)".into(),
            ));
        }

        let mut all_daily = Vec::new();
        for line in body.lines().skip(1) {
            let cols: Vec<&str> = line.split(',').collect();
            if cols.len() < 5 {
                continue;
            }
            let date = cols[0].trim();
            if NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
                continue;
            }
            let close: f64 = match cols[4].trim().parse() {
                Ok(v) if v > 0.0 => v,
                _ => continue,
            };
            let open = cols[1].trim().parse::<f64>().ok();
            let high = cols[2].trim().parse::<f64>().ok();
            let low = cols[3].trim().parse::<f64>().ok();
            let volume = cols.get(5).and_then(|s| s.trim().parse::<u64>().ok());

            all_daily.push(PricePoint {
                date: date.to_string(),
                open,
                high,
                low,
                close,
                volume,
            });
        }

        if all_daily.is_empty() {
            return Err(DataError::NotFound(format!(
                "No Stooq price history for {ticker}"
            )));
        }

        all_daily.sort_by(|a, b| a.date.cmp(&b.date));
        let today = Utc::now().date_naive();
        let five_y_ago = (today - Duration::days(365 * 5 + 10))
            .format("%Y-%m-%d")
            .to_string();
        let one_y_ago = (today - Duration::days(366))
            .format("%Y-%m-%d")
            .to_string();

        let recent_5y: Vec<PricePoint> = all_daily
            .into_iter()
            .filter(|p| p.date >= five_y_ago)
            .collect();
        let daily_1y: Vec<PricePoint> = recent_5y
            .iter()
            .filter(|p| p.date >= one_y_ago)
            .cloned()
            .collect();
        let weekly_5y = resample_daily_to_weekly(&recent_5y);

        let last = recent_5y.last().unwrap();
        let prev = if recent_5y.len() >= 2 {
            Some(recent_5y[recent_5y.len() - 2].close)
        } else {
            None
        };
        let change = prev.map(|p| last.close - p);
        let change_pct = prev.and_then(|p| {
            if p > 0.0 {
                Some(((last.close - p) / p) * 100.0)
            } else {
                None
            }
        });
        let fifty_two_week_high = daily_1y
            .iter()
            .filter_map(|p| p.high.or(Some(p.close)))
            .reduce(f64::max);
        let fifty_two_week_low = daily_1y
            .iter()
            .filter_map(|p| p.low.or(Some(p.close)))
            .reduce(f64::min);

        let quote = MarketQuote {
            ticker: ticker.to_string(),
            price: last.close,
            previous_close: prev,
            change,
            change_pct,
            fifty_two_week_high,
            fifty_two_week_low,
            currency: "USD".to_string(),
            exchange: None,
            volume: last.volume,
            as_of: Utc::now().to_rfc3339(),
            source: "stooq".to_string(),
        };

        Ok(MarketHistory {
            quote,
            daily_1y,
            weekly_5y,
        })
    }
}

fn parse_yahoo_chart(v: &serde_json::Value, ticker: &str) -> Result<(MarketQuote, Vec<PricePoint>)> {
    let result = v
        .pointer("/chart/result/0")
        .ok_or_else(|| DataError::NotFound(format!("Yahoo chart empty for {ticker}")))?;
    let meta = result
        .get("meta")
        .ok_or_else(|| DataError::Parse("Yahoo chart missing meta".into()))?;

    let timestamps = result
        .get("timestamp")
        .and_then(|t| t.as_array())
        .cloned()
        .unwrap_or_default();
    let quote_obj = result.pointer("/indicators/quote/0");
    let opens = f64_opt_vec(quote_obj.and_then(|q| q.get("open")));
    let highs = f64_opt_vec(quote_obj.and_then(|q| q.get("high")));
    let lows = f64_opt_vec(quote_obj.and_then(|q| q.get("low")));
    let closes = f64_opt_vec(quote_obj.and_then(|q| q.get("close")));
    let volumes = u64_opt_vec(quote_obj.and_then(|q| q.get("volume")));

    let mut points = Vec::with_capacity(timestamps.len());
    for (i, ts_val) in timestamps.iter().enumerate() {
        let Some(ts) = ts_val.as_i64() else {
            continue;
        };
        let Some(close) = closes.get(i).copied().flatten() else {
            continue;
        };
        if !close.is_finite() || close <= 0.0 {
            continue;
        }
        let Some(dt) = DateTime::<Utc>::from_timestamp(ts, 0) else {
            continue;
        };
        let date = dt.format("%Y-%m-%d").to_string();
        points.push(PricePoint {
            date,
            open: opens.get(i).copied().flatten(),
            high: highs.get(i).copied().flatten(),
            low: lows.get(i).copied().flatten(),
            close,
            volume: volumes.get(i).copied().flatten(),
        });
    }

    // Deduplicate same-date points (keep latest)
    let mut dedup: BTreeMap<String, PricePoint> = BTreeMap::new();
    for p in points {
        dedup.insert(p.date.clone(), p);
    }
    let points: Vec<PricePoint> = dedup.into_values().collect();

    let price = meta
        .get("regularMarketPrice")
        .and_then(|x| x.as_f64())
        .or_else(|| points.last().map(|p| p.close))
        .ok_or_else(|| DataError::Parse(format!("No market price for {ticker}")))?;

    // Prefer genuine previous daily close over 1y chartPreviousClose
    let previous_close = meta
        .get("regularMarketPreviousClose")
        .and_then(|x| x.as_f64())
        .or_else(|| meta.get("previousClose").and_then(|x| x.as_f64()))
        .or_else(|| {
            if points.len() >= 2 {
                // If the last bar is today's live session bar, previous close is points[len - 2]
                let today_str = Utc::now().format("%Y-%m-%d").to_string();
                let last = points.last().unwrap();
                if last.date == today_str || (last.close - price).abs() < 0.02 {
                    Some(points[points.len() - 2].close)
                } else {
                    Some(last.close)
                }
            } else {
                None
            }
        });

    let change = previous_close.map(|prev| price - prev);
    let change_pct = previous_close.and_then(|prev| {
        if prev > 0.0 {
            Some(((price - prev) / prev) * 100.0)
        } else {
            None
        }
    });

    let fifty_two_week_high = meta.get("fiftyTwoWeekHigh").and_then(|x| x.as_f64());
    let fifty_two_week_low = meta.get("fiftyTwoWeekLow").and_then(|x| x.as_f64());
    let currency = meta
        .get("currency")
        .and_then(|x| x.as_str())
        .unwrap_or("USD")
        .to_string();
    let exchange = meta
        .get("fullExchangeName")
        .or_else(|| meta.get("exchangeName"))
        .and_then(|x| x.as_str())
        .map(String::from);
    let volume = meta
        .get("regularMarketVolume")
        .and_then(|x| x.as_u64())
        .or_else(|| points.last().and_then(|p| p.volume));

    let as_of = meta
        .get("regularMarketTime")
        .and_then(|x| x.as_i64())
        .and_then(|ts| DateTime::<Utc>::from_timestamp(ts, 0))
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_else(|| Utc::now().to_rfc3339());

    let quote = MarketQuote {
        ticker: ticker.to_string(),
        price,
        previous_close,
        change,
        change_pct,
        fifty_two_week_high,
        fifty_two_week_low,
        currency,
        exchange,
        volume,
        as_of,
        source: "yahoo_finance".to_string(),
    };

    Ok((quote, points))
}

fn parse_nasdaq_rows(v: &serde_json::Value) -> Vec<PricePoint> {
    let Some(rows) = v.pointer("/data/tradesTable/rows").and_then(|r| r.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(date_raw) = row.get("date").and_then(|d| d.as_str()) else {
            continue;
        };
        let Ok(nd) = NaiveDate::parse_from_str(date_raw.trim(), "%m/%d/%Y") else {
            continue;
        };
        let Some(close) = parse_dollar_f64(row.get("close").and_then(|x| x.as_str())) else {
            continue;
        };
        if close <= 0.0 {
            continue;
        }
        out.push(PricePoint {
            date: nd.format("%Y-%m-%d").to_string(),
            open: parse_dollar_f64(row.get("open").and_then(|x| x.as_str())),
            high: parse_dollar_f64(row.get("high").and_then(|x| x.as_str())),
            low: parse_dollar_f64(row.get("low").and_then(|x| x.as_str())),
            close,
            volume: parse_commas_u64(row.get("volume").and_then(|x| x.as_str())),
        });
    }
    out
}

pub fn resample_daily_to_weekly(daily: &[PricePoint]) -> Vec<PricePoint> {
    // Group by ISO (year, week) keeping chronological OHLCV aggregation
    let mut buckets: BTreeMap<(i32, u32), PricePoint> = BTreeMap::new();
    for p in daily {
        let Ok(nd) = NaiveDate::parse_from_str(&p.date, "%Y-%m-%d") else {
            continue;
        };
        let iso = nd.iso_week();
        let key = (iso.year(), iso.week());
        buckets
            .entry(key)
            .and_modify(|agg| {
                agg.date = p.date.clone();
                agg.close = p.close;
                agg.high = match (agg.high, p.high.or(Some(p.close))) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
                agg.low = match (agg.low, p.low.or(Some(p.close))) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                agg.volume = match (agg.volume, p.volume) {
                    (Some(a), Some(b)) => Some(a.saturating_add(b)),
                    (a, b) => a.or(b),
                };
            })
            .or_insert_with(|| p.clone());
    }
    buckets.into_values().collect()
}

/// Finds the historical closing price closest to (on or just before, or within 14 days of) a target YYYY-MM-DD date.
pub fn find_price_near_date(points: &[PricePoint], target_date: &str) -> Option<f64> {
    let target = NaiveDate::parse_from_str(target_date, "%Y-%m-%d").ok()?;
    let mut best: Option<(i64, f64)> = None;
    for p in points {
        let Ok(d) = NaiveDate::parse_from_str(&p.date, "%Y-%m-%d") else {
            continue;
        };
        let diff = (d - target).num_days().abs();
        if diff <= 14 {
            match best {
                Some((best_diff, _)) if diff < best_diff => best = Some((diff, p.close)),
                None => best = Some((diff, p.close)),
                _ => {}
            }
        }
    }
    best.map(|(_, close)| close)
}

fn f64_opt_vec(val: Option<&serde_json::Value>) -> Vec<Option<f64>> {
    val.and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(|x| x.as_f64()).collect())
        .unwrap_or_default()
}

fn u64_opt_vec(val: Option<&serde_json::Value>) -> Vec<Option<u64>> {
    val.and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(|x| x.as_u64()).collect())
        .unwrap_or_default()
}

fn parse_dollar_f64(s: Option<&str>) -> Option<f64> {
    let raw = s?.trim();
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+')
        .collect();
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn parse_pct_f64(s: Option<&str>) -> Option<f64> {
    parse_dollar_f64(s)
}

fn parse_commas_u64(s: Option<&str>) -> Option<u64> {
    let raw = s?.trim().replace(',', "");
    if let Ok(v) = raw.parse::<u64>() {
        return Some(v);
    }
    raw.parse::<f64>().ok().filter(|v| *v >= 0.0).map(|v| v as u64)
}

fn parse_range_pair(s: &str) -> Option<(Option<f64>, Option<f64>)> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() == 2 {
        Some((parse_dollar_f64(Some(parts[0])), parse_dollar_f64(Some(parts[1]))))
    } else {
        None
    }
}
