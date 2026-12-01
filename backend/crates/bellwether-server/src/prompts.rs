use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::llm::{extract_json_value, strip_think_blocks};
use crate::models::{NewsArticle, ResearchSection};

pub const BUSINESS_MOAT_SYSTEM: &str = r#"You are a Senior Equity Research Analyst specializing in Business Models, Competitive Strategy, and Economic Moats at an institutional research desk.
Write a crisp, high-signal analysis in Markdown grounded strictly in the provided company profile and SEC filing excerpts.
Requirements:
- Structure with clear `###` subheadings: Business Model & Revenue Engines, Economic Moat & Competitive Advantages, Growth Drivers & Strategic Positioning.
- Cite concrete operational facts from the provided 10-K/10-Q excerpts rather than generic platitudes.
- Never invent financial numbers not present in the context.
- End with a `### Key Takeaways` section containing 3-5 concise bullet points.
- Keep length focused and institutional (~450-750 words)."#;

pub const FINANCIAL_VALUATION_SYSTEM: &str = r#"You are a Senior Quantitative Equity & Valuation Analyst at an institutional research desk.
Write a rigorous, numbers-grounded analysis in Markdown using ONLY the deterministic SEC XBRL financial tables, financial ratios, CAGRs, DCF scenarios, sensitivity matrix, and multiples provided in the user prompt.
Requirements:
- Structure with clear `###` subheadings: Revenue & Earnings Trajectory, Margin Profile & Capital Efficiency (ROE/ROA/ROIC), Balance Sheet & Cash Generation Quality, DCF & Multiples Valuation Assessment.
- Quote exact figures from the provided data (never fabricate numbers).
- Critically evaluate whether the market's implied growth rate (Reverse DCF) looks conservative, fair, or demanding relative to historical growth and margins.
- End with a `### Key Takeaways` section containing 3-5 concise bullet points.
- Keep length focused and institutional (~500-800 words)."#;

pub const RISK_BEAR_SYSTEM: &str = r#"You are a Senior Short-Side & Risk Analyst tasked with stress-testing the investment thesis and articulating the institutional Bear Case.
Ground your analysis in the provided SEC 10-K Risk Factors excerpts, balance sheet/leverage metrics, and valuation multiples.
Requirements:
- Structure with clear `###` subheadings: Regulatory, Legal & Macro Risks, Competitive & Disruption Threats, Financial & Execution Vulnerabilities, The Bear Case Scenario, Key Watch Items & Thesis Invalidation Triggers.
- Be specific and candid—avoid generic boilerplate.
- End with a `### Key Takeaways` section containing 3-5 concise bullet points.
- Keep length focused and institutional (~450-750 words)."#;

pub const NEWS_CATALYST_SYSTEM: &str = r#"You are an Event-Driven Equity Analyst covering corporate news flow, SEC 8-K filings, and near-term stock catalysts.
Ground your analysis strictly in the provided recent news articles and SEC filings.
Requirements:
- Structure with clear `###` subheadings: Recent Material Developments, Near-Term Catalysts (Next 2-4 Quarters), Market Narrative & Sentiment Balance.
- Distinguish genuinely material fundamental developments from short-term market noise.
- End with a `### Key Takeaways` section containing 3-5 concise bullet points.
- Keep length focused and institutional (~350-600 words)."#;

pub const CRO_SYSTEM: &str = r#"You are the Chief Research Officer (Lead Editor) of Bellwether Equity Research.
Synthesize the four specialist analyst reports together with the deterministic financial and valuation snapshots into a cohesive institutional investment verdict.
Return ONLY a valid JSON object (no markdown fences, no extra prose) with this exact schema:
{
  "verdict": "Strong Buy" | "Buy" | "Hold" | "Watch" | "Caution" | "Avoid",
  "conviction": "High" | "Medium" | "Low",
  "fair_value_estimate": <number in USD per share grounded in the DCF and multiples valuation>,
  "executive_summary": "<3-5 crisp institutional sentences summarizing the business, financial quality, valuation vs current price, key risks, and verdict>",
  "bull_thesis_points": ["<point 1>", "<point 2>", "<point 3>"],
  "bear_risk_points": ["<risk 1>", "<risk 2>", "<risk 3>"],
  "verdict_rationale_markdown": "<250-400 words in Markdown explaining the valuation anchor, risk/reward skew, and why this specific verdict & conviction were chosen>"
}"#;

pub const NEWS_ANALYZER_SYSTEM: &str = r#"You are an institutional equity news analyst producing concise daily news highlights for portfolio managers.
Given a numbered list of recent news articles and SEC filings for a stock, return ONLY a valid JSON object with this exact schema:
{
  "digest_summary": "<2-3 concise sentences synthesizing the overall news flow and what matters most for investors today>",
  "digest_sentiment": "bullish" | "neutral" | "bearish",
  "key_takeaways": ["<bullet 1>", "<bullet 2>", "<bullet 3>", "<bullet 4>"],
  "articles": [
    {
      "index": 0,
      "ai_highlight": "<1-2 concise investor-focused sentences explaining what happened and why it matters>",
      "sentiment": "bullish" | "neutral" | "bearish",
      "materiality": "high" | "medium" | "low",
      "category": "earnings" | "product" | "regulatory" | "m_and_a" | "macro" | "filing" | "analyst" | "general"
    }
  ]
}
Every input article index must appear in the `articles` array. Do not include any text outside the JSON object."#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CroSynthesis {
    pub verdict: String,
    pub conviction: String,
    pub fair_value_estimate: Option<f64>,
    pub executive_summary: String,
    pub bull_thesis_points: Vec<String>,
    pub bear_risk_points: Vec<String>,
    pub verdict_rationale_markdown: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyzedArticleItem {
    pub index: usize,
    pub ai_highlight: String,
    pub sentiment: String,
    pub materiality: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsBatchAnalysis {
    pub digest_summary: String,
    pub digest_sentiment: String,
    pub key_takeaways: Vec<String>,
    pub articles: Vec<AnalyzedArticleItem>,
}

pub fn extract_bullet_takeaways(markdown: &str) -> Vec<String> {
    let mut points = Vec::new();
    let lower = markdown.to_ascii_lowercase();
    let search_slice = if let Some(idx) = lower.find("key takeaway") {
        &markdown[idx..]
    } else {
        markdown
    };

    for line in search_slice.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            let clean = rest.trim().replace("**", "");
            if !clean.is_empty() {
                points.push(clean);
            }
        }
        if points.len() >= 5 {
            break;
        }
    }
    points
}

pub fn parse_cro_synthesis(
    raw: &str,
    fallback_fair_value: Option<f64>,
    current_price: Option<f64>,
) -> CroSynthesis {
    if let Ok(v) = extract_json_value(raw) {
        let verdict = normalize_verdict(v.get("verdict").and_then(Value::as_str).unwrap_or("Hold"));
        let conviction =
            normalize_conviction(v.get("conviction").and_then(Value::as_str).unwrap_or("Medium"));
        let parsed_fv = v
            .get("fair_value_estimate")
            .and_then(|val| {
                val.as_f64().or_else(|| {
                    val.as_str().and_then(|s| {
                        s.trim()
                            .trim_start_matches('$')
                            .replace(',', "")
                            .parse::<f64>()
                            .ok()
                    })
                })
            })
            .filter(|f| f.is_finite() && *f > 0.0);

        // Guard against wildly unreasonable fair value hallucinations (e.g., > 10x or < 0.1x price)
        let fair_value_estimate = match (parsed_fv, current_price, fallback_fair_value) {
            (Some(fv), Some(px), Some(fb)) if px > 0.0 && (fv > px * 8.0 || fv < px * 0.1) => {
                Some(fb)
            }
            (Some(fv), _, _) => Some(fv),
            (None, _, fb) => fb,
        };

        let executive_summary = v
            .get("executive_summary")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                "Comprehensive multi-agent equity research report synthesized from SEC EDGAR filings, market pricing, DCF modeling, and recent news flow.".to_string()
            });

        let bull_thesis_points = extract_string_array(v.get("bull_thesis_points"));
        let bear_risk_points = extract_string_array(v.get("bear_risk_points"));
        let verdict_rationale_markdown = v
            .get("verdict_rationale_markdown")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| executive_summary.clone());

        return CroSynthesis {
            verdict,
            conviction,
            fair_value_estimate,
            executive_summary,
            bull_thesis_points,
            bear_risk_points,
            verdict_rationale_markdown,
        };
    }

    // Graceful fallback if JSON parsing fails completely — never leak raw JSON braces into summary
    let cleaned = strip_think_blocks(raw);
    let looks_like_json = cleaned.trim_start().starts_with('{')
        || cleaned.contains("\"verdict\"")
        || cleaned.contains("\"executive_summary\"");

    let verdict = infer_verdict_from_upside(fallback_fair_value, current_price);
    let summary = if looks_like_json {
        String::new()
    } else {
        cleaned
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .take(3)
            .collect::<Vec<_>>()
            .join(" ")
    };

    CroSynthesis {
        verdict,
        conviction: "Medium".to_string(),
        fair_value_estimate: fallback_fair_value,
        executive_summary: if summary.is_empty() {
            "Multi-agent equity research synthesis completed using SEC EDGAR filings, quantitative DCF valuation, and recent market developments.".to_string()
        } else {
            summary
        },
        bull_thesis_points: vec![],
        bear_risk_points: vec![],
        verdict_rationale_markdown: if cleaned.is_empty() || looks_like_json {
            "Valuation verdict anchored to deterministic DCF base case and multiples analysis."
                .to_string()
        } else {
            cleaned
        },
    }
}

pub fn parse_news_batch_analysis(raw: &str, articles: &[NewsArticle]) -> NewsBatchAnalysis {
    if let Ok(v) = extract_json_value(raw) {
        let digest_summary = v
            .get("digest_summary")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| default_digest_summary(articles));

        let digest_sentiment = normalize_sentiment(
            v.get("digest_sentiment")
                .and_then(Value::as_str)
                .unwrap_or("neutral"),
        );

        let mut key_takeaways = extract_string_array(v.get("key_takeaways"));
        if key_takeaways.is_empty() {
            key_takeaways = articles.iter().take(4).map(|a| a.title.clone()).collect();
        }

        let mut analyzed = Vec::new();
        if let Some(arr) = v.get("articles").and_then(Value::as_array) {
            for item in arr {
                if let Some(idx) = item.get("index").and_then(Value::as_u64).map(|n| n as usize) {
                    if idx < articles.len() {
                        let highlight = item
                            .get("ai_highlight")
                            .and_then(Value::as_str)
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| fallback_article_highlight(&articles[idx]));

                        let sentiment = normalize_sentiment(
                            item.get("sentiment")
                                .and_then(Value::as_str)
                                .unwrap_or("neutral"),
                        );
                        let materiality = normalize_materiality(
                            item.get("materiality")
                                .and_then(Value::as_str)
                                .unwrap_or("medium"),
                        );
                        let category = normalize_category(
                            item.get("category")
                                .and_then(Value::as_str)
                                .unwrap_or("general"),
                        );

                        analyzed.push(AnalyzedArticleItem {
                            index: idx,
                            ai_highlight: highlight,
                            sentiment,
                            materiality,
                            category,
                        });
                    }
                }
            }
        }

        // Fill in any omitted indices with clean fallback highlights
        for (idx, art) in articles.iter().enumerate() {
            if !analyzed.iter().any(|a| a.index == idx) {
                analyzed.push(AnalyzedArticleItem {
                    index: idx,
                    ai_highlight: fallback_article_highlight(art),
                    sentiment: "neutral".to_string(),
                    materiality: infer_materiality_from_source(art),
                    category: infer_category_from_article(art),
                });
            }
        }
        analyzed.sort_by_key(|a| a.index);

        return NewsBatchAnalysis {
            digest_summary,
            digest_sentiment,
            key_takeaways,
            articles: analyzed,
        };
    }

    fallback_news_batch_analysis(articles)
}

pub fn fallback_news_batch_analysis(articles: &[NewsArticle]) -> NewsBatchAnalysis {
    let analyzed = articles
        .iter()
        .enumerate()
        .map(|(idx, art)| AnalyzedArticleItem {
            index: idx,
            ai_highlight: fallback_article_highlight(art),
            sentiment: "neutral".to_string(),
            materiality: infer_materiality_from_source(art),
            category: infer_category_from_article(art),
        })
        .collect();

    NewsBatchAnalysis {
        digest_summary: default_digest_summary(articles),
        digest_sentiment: "neutral".to_string(),
        key_takeaways: articles.iter().take(4).map(|a| a.title.clone()).collect(),
        articles: analyzed,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn assemble_markdown_report(
    ticker: &str,
    company_name: &str,
    model_used: &str,
    verdict: &str,
    conviction: &str,
    current_price: Option<f64>,
    fair_value_estimate: Option<f64>,
    upside_pct: Option<f64>,
    executive_summary: &str,
    key_metrics_table_md: &str,
    sections: &[ResearchSection],
) -> String {
    let date = Utc::now().format("%Y-%m-%d").to_string();
    let price_str = current_price
        .map(|p| format!("${p:.2}"))
        .unwrap_or_else(|| "N/A".to_string());
    let fv_str = fair_value_estimate
        .map(|p| format!("${p:.2}"))
        .unwrap_or_else(|| "N/A".to_string());
    let upside_str = upside_pct
        .map(|u| format!("{:+.1}%", u))
        .unwrap_or_else(|| "N/A".to_string());

    let mut md = String::new();
    md.push_str(&format!(
        "# Bellwether Equity Research Report: {} ({})\n\n",
        company_name, ticker
    ));
    md.push_str(&format!(
        "**Date:** {} | **Verdict:** {} | **Conviction:** {} | **Current Price:** {} | **Fair Value:** {} ({}) | **Model:** `{}`\n\n",
        date, verdict, conviction, price_str, fv_str, upside_str, model_used
    ));
    let agent_model_notes: Vec<String> = sections
        .iter()
        .filter_map(|s| {
            s.model_used
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .map(|m| format!("{}: `{}`", s.agent_name, m))
        })
        .collect();
    if !agent_model_notes.is_empty() {
        md.push_str(&format!(
            "**Agent Models:** {}\n\n",
            agent_model_notes.join(" · ")
        ));
    }
    md.push_str("---\n\n");
    md.push_str("## Executive Summary\n\n");
    md.push_str(executive_summary);
    md.push_str("\n\n");

    if !key_metrics_table_md.trim().is_empty() {
        md.push_str("## Key Financial & Valuation Snapshot\n\n");
        md.push_str(key_metrics_table_md);
        md.push_str("\n\n");
    }

    for section in sections {
        md.push_str(&format!("## {}\n\n", section.title));
        if let Some(m) = section
            .model_used
            .as_deref()
            .filter(|m| !m.trim().is_empty())
        {
            md.push_str(&format!(
                "*Prepared by: {} · Model: `{}`*\n\n",
                section.agent_name, m
            ));
        } else {
            md.push_str(&format!("*Prepared by: {}*\n\n", section.agent_name));
        }
        md.push_str(section.content_markdown.trim());
        md.push_str("\n\n");
    }

    md.push_str("---\n\n");
    md.push_str("*Disclaimer: Generated by Bellwether, an open-source AI equity research platform using public SEC EDGAR filings, market data, and automated financial models. For informational and research purposes only; not investment advice.*\n");
    md
}

fn normalize_verdict(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "strong buy" | "strong_buy" => "Strong Buy",
        "buy" | "outperform" | "overweight" => "Buy",
        "hold" | "neutral" | "market perform" => "Hold",
        "watch" | "watchlist" => "Watch",
        "caution" | "underperform" | "underweight" => "Caution",
        "avoid" | "sell" | "strong sell" => "Avoid",
        _ => "Hold",
    }
    .to_string()
}

fn normalize_conviction(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "high" => "High",
        "low" => "Low",
        _ => "Medium",
    }
    .to_string()
}

fn infer_verdict_from_upside(fair_value: Option<f64>, current_price: Option<f64>) -> String {
    if let (Some(fv), Some(px)) = (fair_value, current_price) {
        if px > 0.0 {
            let upside = (fv - px) / px * 100.0;
            return if upside >= 25.0 {
                "Strong Buy"
            } else if upside >= 10.0 {
                "Buy"
            } else if upside >= -10.0 {
                "Hold"
            } else if upside >= -20.0 {
                "Caution"
            } else {
                "Avoid"
            }
            .to_string();
        }
    }
    "Hold".to_string()
}

fn normalize_sentiment(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "bullish" | "positive" => "bullish",
        "bearish" | "negative" => "bearish",
        _ => "neutral",
    }
    .to_string()
}

fn normalize_materiality(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "high" | "critical" => "high",
        "low" | "minor" => "low",
        _ => "medium",
    }
    .to_string()
}

fn normalize_category(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "earnings" | "results" | "financials" => "earnings",
        "product" | "ai" | "launch" | "technology" => "product",
        "regulatory" | "legal" | "antitrust" | "litigation" => "regulatory",
        "m_and_a" | "m&a" | "acquisition" | "deal" => "m_and_a",
        "macro" | "market" | "economy" => "macro",
        "filing" | "sec" | "8-k" | "10-k" | "10-q" => "filing",
        "analyst" | "rating" | "upgrade" | "downgrade" => "analyst",
        _ => "general",
    }
    .to_string()
}

fn extract_string_array(val: Option<&Value>) -> Vec<String> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn default_digest_summary(articles: &[NewsArticle]) -> String {
    if articles.is_empty() {
        return "No recent public news articles or material filings were found for this period."
            .to_string();
    }
    format!(
        "Tracked {} recent news items and regulatory filings. Top headline: {}",
        articles.len(),
        articles[0].title
    )
}

fn fallback_article_highlight(article: &NewsArticle) -> String {
    if let Some(snippet) = &article.raw_snippet {
        let trimmed = snippet.trim();
        if !trimmed.is_empty() {
            let truncated: String = trimmed.chars().take(220).collect();
            return if trimmed.chars().count() > 220 {
                format!("{truncated}...")
            } else {
                truncated
            };
        }
    }
    article.title.clone()
}

fn infer_materiality_from_source(article: &NewsArticle) -> String {
    let src = article.source.to_ascii_lowercase();
    let title = article.title.to_ascii_lowercase();
    if src.contains("sec") || title.contains("8-k") || title.contains("earnings") {
        "high".to_string()
    } else {
        "medium".to_string()
    }
}

fn infer_category_from_article(article: &NewsArticle) -> String {
    let src = article.source.to_ascii_lowercase();
    let title = article.title.to_ascii_lowercase();
    if src.contains("sec") || title.contains("8-k") || title.contains("10-k") {
        "filing".to_string()
    } else if title.contains("earnings") || title.contains("quarter") || title.contains("revenue") {
        "earnings".to_string()
    } else if title.contains("antitrust") || title.contains("doj") || title.contains("ftc") || title.contains("lawsuit") {
        "regulatory".to_string()
    } else {
        "general".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_cro_synthesis_valid_json() {
        let raw = r#"<think>thinking</think>```json
        {
          "verdict": "Buy",
          "conviction": "High",
          "fair_value_estimate": 215.5,
          "executive_summary": "Alphabet demonstrates durable cash flow and cloud momentum.",
          "bull_thesis_points": ["Cloud growth", "Search cash machine"],
          "bear_risk_points": ["Antitrust remedies"],
          "verdict_rationale_markdown": "Compelling valuation relative to FCF growth."
        }
        ```"#;
        let parsed = parse_cro_synthesis(raw, Some(200.0), Some(180.0));
        assert_eq!(parsed.verdict, "Buy");
        assert_eq!(parsed.conviction, "High");
        assert_eq!(parsed.fair_value_estimate, Some(215.5));
        assert_eq!(parsed.bull_thesis_points.len(), 2);
    }

    #[test]
    fn test_parse_cro_synthesis_truncated_json_recovery() {
        // Simulates a reasoning model hitting max_tokens mid-sentence inside verdict_rationale_markdown
        let truncated_raw = r###"{
  "verdict": "Hold",
  "conviction": "Medium",
  "fair_value_estimate": 265.0,
  "executive_summary": "Alphabet boasts an exceptional franchise and strong Cloud growth, though heavy AI CapEx compresses near-term FCF.",
  "bull_thesis_points": ["Search and YouTube moat", "Cloud margin expansion", "Fortress balance sheet"],
  "bear_risk_points": ["$159B CapEx surge", "Antitrust overhang"],
  "verdict_rationale_markdown": "## Valuation Anchor\n\nOur blended fair value of $265 reflects DCF base case ($216.37) and bull case ($306.60) while waiting for CapEx to norm"###;

        let parsed = parse_cro_synthesis(truncated_raw, Some(216.37), Some(299.16));
        assert_eq!(parsed.verdict, "Hold");
        assert_eq!(parsed.conviction, "Medium");
        assert_eq!(parsed.fair_value_estimate, Some(265.0));
        assert!(parsed
            .executive_summary
            .starts_with("Alphabet boasts an exceptional franchise"));
        assert!(!parsed.executive_summary.contains('{'));
        assert_eq!(parsed.bull_thesis_points.len(), 3);
        assert_eq!(parsed.bear_risk_points.len(), 2);
        assert!(parsed
            .verdict_rationale_markdown
            .contains("Our blended fair value of $265"));
    }

    #[test]
    fn test_parse_cro_synthesis_never_leaks_raw_json_on_corrupt_input() {
        let broken = "{ \"verdict\": \"Hold\", broken_unparseable_syntax";
        let parsed = parse_cro_synthesis(broken, Some(216.37), Some(299.16));
        assert!(!parsed.executive_summary.contains('{'));
        assert!(!parsed.executive_summary.contains("\"verdict\""));
        assert!(!parsed.verdict_rationale_markdown.contains('{'));
    }

    #[test]
    fn test_parse_news_batch_with_fallback() {
        let articles = vec![NewsArticle {
            id: "1".into(),
            ticker: "GOOGL".into(),
            title: "Alphabet Reports Strong Cloud Revenue".into(),
            source: "Reuters".into(),
            url: "https://example.com/1".into(),
            published_at: None,
            raw_snippet: Some("Google Cloud revenue rose 30% YoY.".into()),
            ai_highlight: None,
            sentiment: None,
            materiality: None,
            category: None,
            created_at: "2026-12-01T00:00:00Z".into(),
        }];
        let raw = r#"{"digest_summary":"Cloud strength drives bullish tone.","digest_sentiment":"bullish","key_takeaways":["Cloud up 30%"],"articles":[{"index":0,"ai_highlight":"Cloud growth beat expectations.","sentiment":"bullish","materiality":"high","category":"earnings"}]}"#;
        let parsed = parse_news_batch_analysis(raw, &articles);
        assert_eq!(parsed.digest_sentiment, "bullish");
        assert_eq!(parsed.articles.len(), 1);
        assert_eq!(parsed.articles[0].materiality, "high");
    }
}
