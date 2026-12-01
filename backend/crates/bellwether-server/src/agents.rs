use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use bellwether_data::{
    FilingExcerpts, FinancialPeriod, FinancialRatios, FinancialsBundle, FullStockData,
    StockOverview, ValuationSummary,
};
use chrono::{DateTime, Utc};
use tracing::{error, info, warn};
use uuid::Uuid;

use crate::models::{
    NewsArticle, NewsDigest, NewsRefreshResponse, ResearchJob, ResearchReport, ResearchSection,
    ResearchStageStatus, SettingsResponse,
};
use crate::prompts::{
    assemble_markdown_report, extract_bullet_takeaways, fallback_news_batch_analysis,
    parse_cro_synthesis, parse_news_batch_analysis, BUSINESS_MOAT_SYSTEM, CRO_SYSTEM,
    FINANCIAL_VALUATION_SYSTEM, NEWS_ANALYZER_SYSTEM, NEWS_CATALYST_SYSTEM, RISK_BEAR_SYSTEM,
};
use crate::state::AppState;

const STAGE_DEFS: &[(&str, &str, &str)] = &[
    (
        "data_gatherer",
        "SEC Filings & Data Gatherer",
        "Deterministic Data Engine",
    ),
    (
        "business_moat",
        "Business & Moat Analyst",
        "Strategy Specialist Agent",
    ),
    (
        "financial_valuation",
        "Financial & Valuation Analyst",
        "Quantitative Specialist Agent",
    ),
    (
        "risk_bear",
        "Risk & Bear Case Analyst",
        "Short-Side Risk Specialist Agent",
    ),
    (
        "news_catalyst",
        "News & Catalyst Analyst",
        "Event-Driven Specialist Agent",
    ),
    (
        "chief_research_officer",
        "Chief Research Officer",
        "Lead Editor & Verdict Synthesizer",
    ),
];

/// Resolves the LLM model ID for a specific specialist/summarization task.
/// Priority:
/// 1. Explicit per-task override in `settings.agent_models` (if non-empty and not `"auto"`)
/// 2. Global `settings.llm_model` (if non-empty and not `"auto"`)
/// 3. `discovered_fallback` (the auto-discovered model ID from `/v1/models`)
pub fn resolve_model_for_task(
    settings: &SettingsResponse,
    task_key: &str,
    discovered_fallback: &str,
) -> String {
    let task_override = match task_key {
        "business_moat" => settings.agent_models.business_moat.as_str(),
        "financial_valuation" => settings.agent_models.financial_valuation.as_str(),
        "risk_bear" => settings.agent_models.risk_bear.as_str(),
        "news_catalyst" => settings.agent_models.news_catalyst.as_str(),
        "chief_editor" | "chief_research_officer" => settings.agent_models.chief_editor.as_str(),
        "news_summarizer" => settings.agent_models.news_summarizer.as_str(),
        _ => "",
    }
    .trim();

    if !task_override.is_empty() && !task_override.eq_ignore_ascii_case("auto") {
        return task_override.to_string();
    }

    let global = settings.llm_model.trim();
    if !global.is_empty() && !global.eq_ignore_ascii_case("auto") {
        return global.to_string();
    }

    let fb = discovered_fallback.trim();
    if !fb.is_empty() {
        fb.to_string()
    } else {
        "auto".to_string()
    }
}

/// Summarizes models used across a multi-agent report cleanly.
/// Returns the single model name if uniform, or `"<chief_model> (+N specialist model[s])"` if mixed.
pub fn summarize_models_used(chief_model: &str, specialist_models: &[&str]) -> String {
    let mut others = std::collections::BTreeSet::new();
    for m in specialist_models {
        let trimmed = m.trim();
        if !trimmed.is_empty() && trimmed != chief_model.trim() {
            others.insert(trimmed.to_string());
        }
    }
    if others.is_empty() {
        chief_model.trim().to_string()
    } else {
        let n = others.len();
        format!(
            "{} (+{} specialist model{})",
            chief_model.trim(),
            n,
            if n == 1 { "" } else { "s" }
        )
    }
}

pub fn create_initial_research_job(ticker: &str) -> ResearchJob {
    let now = Utc::now().to_rfc3339();
    let stages = STAGE_DEFS
        .iter()
        .map(|(id, name, role)| ResearchStageStatus {
            id: (*id).to_string(),
            name: (*name).to_string(),
            agent_role: (*role).to_string(),
            status: "pending".to_string(),
            summary: None,
            model_used: None,
            started_at: None,
            completed_at: None,
        })
        .collect();

    ResearchJob {
        id: Uuid::new_v4().to_string(),
        ticker: ticker.trim().to_uppercase(),
        status: "queued".to_string(),
        current_stage: "data_gatherer".to_string(),
        progress_pct: 0,
        stages,
        report_id: None,
        error: None,
        created_at: now.clone(),
        updated_at: now,
    }
}

/// Spawns the multi-agent equity research pipeline in a background Tokio task.
pub async fn launch_research_job(state: AppState, ticker: &str) -> Result<ResearchJob> {
    let ticker_upper = ticker.trim().to_uppercase();
    let settings = state.db.get_settings().await?;
    if !settings.llm_configured {
        return Err(anyhow!(
            "LLM endpoint is not configured. Please configure LLM_BASE_URL in Settings before launching deep research."
        ));
    }

    let job = create_initial_research_job(&ticker_upper);
    state.create_job_channel(&job.id).await;
    state.publish_job_update(&job).await;

    let job_id = job.id.clone();
    let bg_state = state.clone();
    let bg_job = job.clone();

    tokio::spawn(async move {
        if let Err(err) = execute_research_pipeline(bg_state.clone(), bg_job).await {
            error!(job_id = %job_id, error = %err, "Research pipeline failed");
        }
        bg_state.schedule_job_channel_cleanup(job_id).await;
    });

    Ok(job)
}

async fn execute_research_pipeline(state: AppState, mut job: ResearchJob) -> Result<()> {
    let ticker = job.ticker.clone();
    job.status = "running".to_string();
    mark_stage_running(&mut job, "data_gatherer", 5, None);
    state.publish_job_update(&job).await;

    let settings = match state.db.get_settings().await {
        Ok(s) => s,
        Err(err) => {
            fail_job(&state, &mut job, "data_gatherer", &err.to_string()).await;
            return Err(err);
        }
    };

    if !settings.llm_configured {
        let msg = "LLM base URL is not configured";
        fail_job(&state, &mut job, "data_gatherer", msg).await;
        return Err(anyhow!(msg));
    }

    // Discover fallback model only if any research stage inherits global "auto" / empty default
    let research_tasks = [
        "business_moat",
        "financial_valuation",
        "risk_bear",
        "news_catalyst",
        "chief_editor",
    ];
    let needs_discovery = research_tasks
        .iter()
        .any(|k| resolve_model_for_task(&settings, k, "").eq_ignore_ascii_case("auto"));

    let discovered_fallback = if needs_discovery {
        match state
            .llm
            .resolve_model(
                &settings.llm_base_url,
                &settings.llm_api_key,
                &settings.llm_model,
            )
            .await
        {
            Ok(m) => m,
            Err(err) => {
                let msg = format!("Failed to resolve default LLM model: {err}");
                fail_job(&state, &mut job, "data_gatherer", &msg).await;
                return Err(anyhow!(msg));
            }
        }
    } else {
        String::new()
    };

    let model_business = resolve_model_for_task(&settings, "business_moat", &discovered_fallback);
    let model_financial =
        resolve_model_for_task(&settings, "financial_valuation", &discovered_fallback);
    let model_risk = resolve_model_for_task(&settings, "risk_bear", &discovered_fallback);
    let model_news = resolve_model_for_task(&settings, "news_catalyst", &discovered_fallback);
    let model_chief = resolve_model_for_task(&settings, "chief_editor", &discovered_fallback);

    // -------------------------------------------------------------------------
    // Stage 1: Data & Filings Gatherer (deterministic)
    // -------------------------------------------------------------------------
    let full_data = match fetch_or_load_full_bundle(&state, &ticker).await {
        Ok(d) => d,
        Err(err) => {
            let msg = format!("Failed to gather SEC/market data for {ticker}: {err}");
            fail_job(&state, &mut job, "data_gatherer", &msg).await;
            return Err(anyhow!(msg));
        }
    };

    let (excerpts_res, raw_news_res) = tokio::join!(
        tokio::time::timeout(
            Duration::from_secs(45),
            state.data_client.fetch_filing_excerpts(&ticker)
        ),
        tokio::time::timeout(
            Duration::from_secs(30),
            state
                .data_client
                .fetch_raw_news(&ticker, Some(&full_data.overview.company_name))
        ),
    );

    let excerpts = match excerpts_res {
        Ok(Ok(ex)) => Some(ex),
        Ok(Err(err)) => {
            warn!(ticker = %ticker, error = %err, "Could not fetch 10-K/10-Q HTML excerpts; continuing with XBRL + metadata");
            None
        }
        Err(_) => {
            warn!(ticker = %ticker, "Timed out fetching 10-K/10-Q HTML excerpts after 45s; continuing with XBRL + metadata");
            None
        }
    };

    let mut new_news_count = 0usize;
    if let Ok(Ok(raw_items)) = raw_news_res {
        for item in raw_items {
            let art = NewsArticle {
                id: Uuid::new_v4().to_string(),
                ticker: ticker.clone(),
                title: item.title,
                source: item.source,
                url: item.url,
                published_at: Some(item.published_at),
                raw_snippet: item.snippet,
                ai_highlight: None,
                sentiment: None,
                materiality: None,
                category: None,
                created_at: Utc::now().to_rfc3339(),
            };
            if state
                .db
                .insert_news_article_if_new(&art)
                .await
                .unwrap_or(false)
            {
                new_news_count += 1;
            }
        }
    }

    let recent_articles = state
        .db
        .list_news_for_ticker(&ticker, 20)
        .await
        .unwrap_or_default();

    let excerpt_chars = excerpts
        .as_ref()
        .and_then(|e| e.latest_10k.as_ref())
        .map(|k| k.full_excerpt.len())
        .unwrap_or(0);

    mark_stage_completed(
        &mut job,
        "data_gatherer",
        16,
        format!(
            "Gathered {}Y annual / {}Q SEC XBRL financials, DCF valuation, {} chars of 10-K prose, and {} news/8-K items ({} new)",
            full_data.financials.annual.len(),
            full_data.financials.quarterly.len(),
            excerpt_chars,
            recent_articles.len(),
            new_news_count
        ),
        None,
    );
    state.publish_job_update(&job).await;

    // Pre-format deterministic context blocks
    let profile_block = format_company_profile(&full_data.overview);
    let financials_block = format_financials_table(&full_data.financials);
    let valuation_block = format_valuation_summary(&full_data.valuation);
    let key_metrics_md = format_key_metrics_table(&full_data);

    // -------------------------------------------------------------------------
    // Stages 2 & 3 in parallel: Business & Moat + Financial & Valuation Analysts
    // -------------------------------------------------------------------------
    mark_stage_running(&mut job, "business_moat", 22, Some(&model_business));
    mark_stage_running(&mut job, "financial_valuation", 22, Some(&model_financial));
    state.publish_job_update(&job).await;

    let business_prompt = build_business_moat_prompt(&profile_block, excerpts.as_ref());
    let financial_prompt = format!(
        "{}\n\n{}\n\n{}",
        profile_block, financials_block, valuation_block
    );

    let (business_res, financial_res) = tokio::join!(
        state.llm.chat_completion(
            &settings.llm_base_url,
            &settings.llm_api_key,
            &model_business,
            BUSINESS_MOAT_SYSTEM,
            &business_prompt,
            0.3,
            8192,
        ),
        state.llm.chat_completion(
            &settings.llm_base_url,
            &settings.llm_api_key,
            &model_financial,
            FINANCIAL_VALUATION_SYSTEM,
            &financial_prompt,
            0.2,
            8192,
        ),
    );

    let business_out = match business_res {
        Ok(c) => c,
        Err(err) => {
            let msg = format!("Business & Moat Analyst failed: {err}");
            fail_job(&state, &mut job, "business_moat", &msg).await;
            return Err(anyhow!(msg));
        }
    };
    let business_section = ResearchSection {
        id: "business_moat".to_string(),
        title: "Business Model, Competitive Moat & Growth Drivers".to_string(),
        agent_name: "Business & Moat Analyst".to_string(),
        model_used: Some(business_out.model_used.clone()),
        key_points: extract_bullet_takeaways(&business_out.content),
        content_markdown: business_out.content.clone(),
    };
    mark_stage_completed(
        &mut job,
        "business_moat",
        38,
        format!(
            "Completed business model & economic moat assessment ({} chars)",
            business_section.content_markdown.len()
        ),
        Some(&business_out.model_used),
    );

    let financial_out = match financial_res {
        Ok(c) => c,
        Err(err) => {
            let msg = format!("Financial & Valuation Analyst failed: {err}");
            fail_job(&state, &mut job, "financial_valuation", &msg).await;
            return Err(anyhow!(msg));
        }
    };
    let financial_section = ResearchSection {
        id: "financial_valuation".to_string(),
        title: "Quantitative Financial Quality & Valuation Analysis".to_string(),
        agent_name: "Financial & Valuation Analyst".to_string(),
        model_used: Some(financial_out.model_used.clone()),
        key_points: extract_bullet_takeaways(&financial_out.content),
        content_markdown: financial_out.content.clone(),
    };
    mark_stage_completed(
        &mut job,
        "financial_valuation",
        52,
        format!(
            "Completed multi-year ratios, DCF & multiples evaluation ({} chars)",
            financial_section.content_markdown.len()
        ),
        Some(&financial_out.model_used),
    );
    state.publish_job_update(&job).await;

    // -------------------------------------------------------------------------
    // Stages 4 & 5 in parallel: Risk & Bear Case + News & Catalyst Analysts
    // -------------------------------------------------------------------------
    mark_stage_running(&mut job, "risk_bear", 56, Some(&model_risk));
    mark_stage_running(&mut job, "news_catalyst", 56, Some(&model_news));
    state.publish_job_update(&job).await;

    // Only run batch news highlight analysis if there are no analyzed articles yet
    let has_analyzed_news = recent_articles
        .iter()
        .any(|a| a.ai_highlight.as_deref().is_some_and(|h| !h.trim().is_empty()));
    let refreshed_articles = if !has_analyzed_news && !recent_articles.is_empty() {
        let slice_len = recent_articles.len().min(12);
        if let Err(err) = analyze_news_batch(&state, &ticker, &recent_articles[..slice_len]).await {
            warn!(ticker = %ticker, error = %err, "Non-fatal error analyzing news during research");
        }
        state
            .db
            .list_news_for_ticker(&ticker, 20)
            .await
            .unwrap_or(recent_articles)
    } else {
        recent_articles
    };

    let risk_prompt =
        build_risk_bear_prompt(&profile_block, &financials_block, &valuation_block, excerpts.as_ref());
    let news_prompt =
        build_news_catalyst_prompt(&profile_block, &full_data.overview, &refreshed_articles);

    let (risk_res, news_res) = tokio::join!(
        state.llm.chat_completion(
            &settings.llm_base_url,
            &settings.llm_api_key,
            &model_risk,
            RISK_BEAR_SYSTEM,
            &risk_prompt,
            0.3,
            8192,
        ),
        state.llm.chat_completion(
            &settings.llm_base_url,
            &settings.llm_api_key,
            &model_news,
            NEWS_CATALYST_SYSTEM,
            &news_prompt,
            0.3,
            8192,
        ),
    );

    let risk_out = match risk_res {
        Ok(c) => c,
        Err(err) => {
            let msg = format!("Risk & Bear Case Analyst failed: {err}");
            fail_job(&state, &mut job, "risk_bear", &msg).await;
            return Err(anyhow!(msg));
        }
    };
    let risk_section = ResearchSection {
        id: "risk_bear".to_string(),
        title: "Risks, Bear Case & Key Watch Items".to_string(),
        agent_name: "Risk & Bear Case Analyst".to_string(),
        model_used: Some(risk_out.model_used.clone()),
        key_points: extract_bullet_takeaways(&risk_out.content),
        content_markdown: risk_out.content.clone(),
    };
    mark_stage_completed(
        &mut job,
        "risk_bear",
        70,
        format!(
            "Completed 10-K risk factor audit & bear case stress test ({} chars)",
            risk_section.content_markdown.len()
        ),
        Some(&risk_out.model_used),
    );

    let news_out = match news_res {
        Ok(c) => c,
        Err(err) => {
            let msg = format!("News & Catalyst Analyst failed: {err}");
            fail_job(&state, &mut job, "news_catalyst", &msg).await;
            return Err(anyhow!(msg));
        }
    };
    let news_section = ResearchSection {
        id: "news_catalyst".to_string(),
        title: "Recent Developments & Near-Term Catalysts".to_string(),
        agent_name: "News & Catalyst Analyst".to_string(),
        model_used: Some(news_out.model_used.clone()),
        key_points: extract_bullet_takeaways(&news_out.content),
        content_markdown: news_out.content.clone(),
    };
    mark_stage_completed(
        &mut job,
        "news_catalyst",
        84,
        format!(
            "Analyzed {} news & 8-K items and near-term catalysts",
            refreshed_articles.len()
        ),
        Some(&news_out.model_used),
    );
    state.publish_job_update(&job).await;

    // -------------------------------------------------------------------------
    // Stage 6: Chief Research Officer (Lead Editor)
    // -------------------------------------------------------------------------
    mark_stage_running(&mut job, "chief_research_officer", 88, Some(&model_chief));
    state.publish_job_update(&job).await;

    let cro_prompt = build_cro_prompt(
        &profile_block,
        &valuation_block,
        &key_metrics_md,
        &business_section.content_markdown,
        &financial_section.content_markdown,
        &risk_section.content_markdown,
        &news_section.content_markdown,
    );

    let cro_out = match state
        .llm
        .chat_completion(
            &settings.llm_base_url,
            &settings.llm_api_key,
            &model_chief,
            CRO_SYSTEM,
            &cro_prompt,
            0.2,
            12288,
        )
        .await
    {
        Ok(c) => c,
        Err(err) => {
            let msg = format!("Chief Research Officer synthesis failed: {err}");
            fail_job(&state, &mut job, "chief_research_officer", &msg).await;
            return Err(anyhow!(msg));
        }
    };

    let current_price = Some(full_data.overview.quote.price).filter(|p| *p > 0.0);
    let fallback_fv = Some(full_data.valuation.base_case.intrinsic_value_per_share)
        .filter(|v| v.is_finite() && *v > 0.0);

    let cro = parse_cro_synthesis(&cro_out.content, fallback_fv, current_price);
    let upside_pct = match (cro.fair_value_estimate, current_price) {
        (Some(fv), Some(px)) if px > 0.0 => Some(((fv - px) / px) * 100.0),
        _ => None,
    };

    let mut verdict_key_points = Vec::new();
    for b in &cro.bull_thesis_points {
        verdict_key_points.push(format!("Bull: {b}"));
    }
    for r in &cro.bear_risk_points {
        verdict_key_points.push(format!("Risk: {r}"));
    }

    let verdict_section = ResearchSection {
        id: "investment_verdict".to_string(),
        title: "Investment Verdict & Valuation Synthesis".to_string(),
        agent_name: "Chief Research Officer".to_string(),
        model_used: Some(cro_out.model_used.clone()),
        content_markdown: cro.verdict_rationale_markdown.clone(),
        key_points: verdict_key_points,
    };

    let report_model_summary = summarize_models_used(
        &cro_out.model_used,
        &[
            &business_out.model_used,
            &financial_out.model_used,
            &risk_out.model_used,
            &news_out.model_used,
        ],
    );

    let sections = vec![
        business_section,
        financial_section,
        risk_section,
        news_section,
        verdict_section,
    ];

    let markdown_report = assemble_markdown_report(
        &ticker,
        &full_data.overview.company_name,
        &report_model_summary,
        &cro.verdict,
        &cro.conviction,
        current_price,
        cro.fair_value_estimate,
        upside_pct,
        &cro.executive_summary,
        &key_metrics_md,
        &sections,
    );

    let report_id = Uuid::new_v4().to_string();
    let report = ResearchReport {
        id: report_id.clone(),
        ticker: ticker.clone(),
        company_name: full_data.overview.company_name.clone(),
        created_at: Utc::now().to_rfc3339(),
        model_used: report_model_summary,
        verdict: cro.verdict.clone(),
        conviction: cro.conviction.clone(),
        fair_value_estimate: cro.fair_value_estimate,
        current_price_at_report: current_price,
        upside_pct,
        executive_summary: cro.executive_summary.clone(),
        sections,
        markdown_report,
        financial_snapshot: serde_json::to_value(&full_data.financials).ok(),
        valuation_snapshot: serde_json::to_value(&full_data.valuation).ok(),
    };

    if let Err(err) = state.db.insert_research_report(&report).await {
        let msg = format!("Failed to persist research report: {err}");
        fail_job(&state, &mut job, "chief_research_officer", &msg).await;
        return Err(anyhow!(msg));
    }

    job.report_id = Some(report_id.clone());
    job.status = "completed".to_string();
    mark_stage_completed(
        &mut job,
        "chief_research_officer",
        100,
        format!(
            "Published standardized report: {} ({} conviction, Fair Value {})",
            cro.verdict,
            cro.conviction,
            cro.fair_value_estimate
                .map(|v| format!("${v:.2}"))
                .unwrap_or_else(|| "N/A".to_string())
        ),
        Some(&cro_out.model_used),
    );
    state.publish_job_update(&job).await;

    info!(
        ticker = %ticker,
        report_id = %report_id,
        verdict = %cro.verdict,
        "Multi-agent equity research report completed"
    );

    Ok(())
}

/// Pulls fresh public news + SEC 8-Ks for a ticker, upserts new items, runs the LLM highlight
/// analyzer (if an LLM endpoint is configured), and saves today's daily news digest.
pub async fn refresh_and_analyze_news(
    state: &AppState,
    ticker: &str,
) -> Result<NewsRefreshResponse> {
    let ticker_upper = ticker.trim().to_uppercase();

    let company_name = state
        .db
        .get_watchlist_item(&ticker_upper)
        .await
        .ok()
        .flatten()
        .map(|w| w.company_name);

    let raw_items = state
        .data_client
        .fetch_raw_news(&ticker_upper, company_name.as_deref())
        .await
        .with_context(|| format!("Failed to fetch public news for {ticker_upper}"))?;

    let mut new_articles_count = 0usize;
    let now = Utc::now().to_rfc3339();

    for item in raw_items {
        let article = NewsArticle {
            id: Uuid::new_v4().to_string(),
            ticker: ticker_upper.clone(),
            title: item.title,
            source: item.source,
            url: item.url,
            published_at: Some(item.published_at),
            raw_snippet: item.snippet,
            ai_highlight: None,
            sentiment: None,
            materiality: None,
            category: None,
            created_at: now.clone(),
        };
        if state.db.insert_news_article_if_new(&article).await? {
            new_articles_count += 1;
        }
    }

    // Pick unanalyzed articles (up to 15), or if all are already analyzed but there is no digest today,
    // use the top 12 recent articles to generate today's digest.
    let mut to_analyze = state
        .db
        .list_unanalyzed_news_for_ticker(&ticker_upper, 15)
        .await?;
    let today = Utc::now().format("%Y-%m-%d").to_string();
    let existing_digests = state.db.list_digests_for_ticker(&ticker_upper, 1).await?;
    let has_today_digest = existing_digests
        .first()
        .map(|d| d.digest_date == today)
        .unwrap_or(false);

    if to_analyze.is_empty() && !has_today_digest {
        to_analyze = state.db.list_news_for_ticker(&ticker_upper, 12).await?;
    }

    let mut analyzed_count = 0usize;
    if !to_analyze.is_empty() {
        analyzed_count = analyze_news_batch(state, &ticker_upper, &to_analyze).await?;
    }

    let articles = state.db.list_news_for_ticker(&ticker_upper, 40).await?;
    let latest_digest = state
        .db
        .list_digests_for_ticker(&ticker_upper, 1)
        .await?
        .into_iter()
        .next();

    Ok(NewsRefreshResponse {
        ticker: ticker_upper,
        new_articles_count,
        analyzed_count,
        latest_digest,
        articles,
    })
}

pub async fn analyze_news_batch(
    state: &AppState,
    ticker: &str,
    articles: &[NewsArticle],
) -> Result<usize> {
    if articles.is_empty() {
        return Ok(0);
    }

    let settings = state.db.get_settings().await?;
    let batch_analysis = if settings.llm_configured {
        let mut prompt = format!(
            "Ticker: {}\nDate: {}\n\nAnalyze the following {} recent news items and SEC filings:\n\n",
            ticker,
            Utc::now().format("%Y-%m-%d"),
            articles.len()
        );
        for (idx, art) in articles.iter().enumerate() {
            prompt.push_str(&format!(
                "[{}] Title: {}\n    Source: {} | Published: {}\n",
                idx,
                art.title,
                art.source,
                art.published_at.as_deref().unwrap_or("recent")
            ));
            if let Some(snippet) = &art.raw_snippet {
                let trimmed = snippet.trim();
                if !trimmed.is_empty() {
                    let short: String = trimmed.chars().take(280).collect();
                    prompt.push_str(&format!("    Snippet: {}\n", short));
                }
            }
        }

        let news_model = resolve_model_for_task(&settings, "news_summarizer", "auto");
        match state
            .llm
            .chat_completion(
                &settings.llm_base_url,
                &settings.llm_api_key,
                &news_model,
                NEWS_ANALYZER_SYSTEM,
                &prompt,
                0.2,
                8192,
            )
            .await
        {
            Ok(completion) => parse_news_batch_analysis(&completion.content, articles),
            Err(err) => {
                warn!(ticker = %ticker, error = %err, "LLM news analysis failed; falling back to deterministic highlights");
                fallback_news_batch_analysis(articles)
            }
        }
    } else {
        fallback_news_batch_analysis(articles)
    };

    let mut updated = 0usize;
    for item in &batch_analysis.articles {
        if let Some(art) = articles.get(item.index) {
            state
                .db
                .update_news_article_analysis(
                    &art.id,
                    &item.ai_highlight,
                    &item.sentiment,
                    &item.materiality,
                    &item.category,
                )
                .await?;
            updated += 1;
        }
    }

    let digest = NewsDigest {
        id: Uuid::new_v4().to_string(),
        ticker: ticker.trim().to_uppercase(),
        digest_date: Utc::now().format("%Y-%m-%d").to_string(),
        summary: batch_analysis.digest_summary,
        sentiment: batch_analysis.digest_sentiment,
        key_takeaways: batch_analysis.key_takeaways,
        created_at: Utc::now().to_rfc3339(),
    };
    state.db.upsert_news_digest(&digest).await?;

    Ok(updated)
}

pub const SNAPSHOT_TTL_SECS: i64 = 6 * 3600;
const FULL_BUNDLE_TIMEOUT: Duration = Duration::from_secs(45);

pub fn is_snapshot_fresh(updated_at: &str) -> bool {
    DateTime::parse_from_rfc3339(updated_at)
        .map(|dt| (Utc::now() - dt.with_timezone(&Utc)).num_seconds() < SNAPSHOT_TTL_SECS)
        .unwrap_or(false)
}

pub async fn load_cached_full_bundle(
    state: &AppState,
    ticker: &str,
    require_fresh: bool,
) -> Result<Option<FullStockData>> {
    let ticker_upper = ticker.trim().to_uppercase();
    let Some(snap) = state.db.get_stock_snapshot(&ticker_upper).await? else {
        return Ok(None);
    };
    if require_fresh && !is_snapshot_fresh(&snap.updated_at) {
        return Ok(None);
    }
    if let (Some(o), Some(f), Some(v)) = (
        snap.overview_json,
        snap.financials_json,
        snap.valuation_json,
    ) {
        if let (Ok(overview), Ok(financials), Ok(valuation)) = (
            serde_json::from_str::<StockOverview>(&o),
            serde_json::from_str::<FinancialsBundle>(&f),
            serde_json::from_str::<ValuationSummary>(&v),
        ) {
            return Ok(Some(FullStockData {
                overview,
                financials,
                valuation,
            }));
        }
    }
    Ok(None)
}

/// Fetches or loads a stock's full SEC + market bundle with per-ticker singleflight coalescing
/// and a strict timeout so concurrent `/overview`, `/financials`, and `/valuation` calls only
/// hit SEC EDGAR / Yahoo once and can never hang indefinitely.
pub async fn fetch_or_load_full_bundle(state: &AppState, ticker: &str) -> Result<FullStockData> {
    fetch_full_bundle_coalesced(state, ticker, false, FULL_BUNDLE_TIMEOUT).await
}

pub async fn force_refresh_full_bundle(state: &AppState, ticker: &str) -> Result<FullStockData> {
    fetch_full_bundle_coalesced(state, ticker, true, FULL_BUNDLE_TIMEOUT).await
}

pub async fn fetch_full_bundle_coalesced(
    state: &AppState,
    ticker: &str,
    force_refresh: bool,
    timeout_dur: Duration,
) -> Result<FullStockData> {
    let ticker_upper = ticker.trim().to_uppercase();
    let lock = state.ticker_fetch_lock(&ticker_upper).await;
    let _guard = lock.lock().await;

    // Re-check fresh cache after acquiring per-ticker lock (coalesces concurrent page-load requests)
    if !force_refresh {
        if let Some(cached) = load_cached_full_bundle(state, &ticker_upper, true).await? {
            info!(
                ticker = %ticker_upper,
                "Served fresh SEC/market bundle from cache (coalesced)"
            );
            return Ok(cached);
        }
    }

    let started = Instant::now();
    info!(
        ticker = %ticker_upper,
        force_refresh = force_refresh,
        timeout_secs = timeout_dur.as_secs(),
        "Starting SEC EDGAR & market data fetch"
    );

    let fetch_res = tokio::time::timeout(
        timeout_dur,
        state.data_client.fetch_full_bundle(&ticker_upper),
    )
    .await;

    match fetch_res {
        Ok(Ok(full)) => {
            cache_full_bundle(state, &full).await;
            info!(
                ticker = %ticker_upper,
                elapsed_ms = started.elapsed().as_millis() as u64,
                price = full.overview.quote.price,
                annual_periods = full.financials.annual.len(),
                "Completed SEC EDGAR & market data fetch"
            );
            Ok(full)
        }
        Ok(Err(fetch_err)) => {
            warn!(
                ticker = %ticker_upper,
                elapsed_ms = started.elapsed().as_millis() as u64,
                error = %fetch_err,
                "Live SEC/market fetch failed"
            );
            if !force_refresh {
                if let Some(cached) = load_cached_full_bundle(state, &ticker_upper, false).await? {
                    warn!(
                        ticker = %ticker_upper,
                        "Falling back to stale cached stock snapshot after live fetch failure"
                    );
                    return Ok(cached);
                }
            }
            Err(anyhow!(fetch_err))
        }
        Err(_) => {
            warn!(
                ticker = %ticker_upper,
                elapsed_ms = started.elapsed().as_millis() as u64,
                timeout_secs = timeout_dur.as_secs(),
                "SEC/market data fetch timed out"
            );
            if !force_refresh {
                if let Some(cached) = load_cached_full_bundle(state, &ticker_upper, false).await? {
                    warn!(
                        ticker = %ticker_upper,
                        "Falling back to stale cached stock snapshot after timeout"
                    );
                    return Ok(cached);
                }
            }
            Err(anyhow!(
                "Timed out fetching SEC EDGAR & market data for {} after {}s",
                ticker_upper,
                timeout_dur.as_secs()
            ))
        }
    }
}

pub async fn cache_full_bundle(state: &AppState, full: &FullStockData) {
    let ov_json = serde_json::to_string(&full.overview).ok();
    let fin_json = serde_json::to_string(&full.financials).ok();
    let val_json = serde_json::to_string(&full.valuation).ok();

    if let Err(err) = state
        .db
        .upsert_stock_snapshot(
            &full.overview.ticker,
            ov_json.as_deref(),
            fin_json.as_deref(),
            val_json.as_deref(),
        )
        .await
    {
        warn!(ticker = %full.overview.ticker, error = %err, "Failed to cache stock snapshot");
    }

    let _ = state
        .db
        .update_watchlist_market_cache(
            &full.overview.ticker,
            Some(&full.overview.company_name),
            Some(&full.overview.cik),
            full.overview.sector.as_deref(),
            Some(full.overview.quote.price),
            full.overview.quote.change_pct,
            full.overview.market_cap,
        )
        .await;
}

// =============================================================================
// Stage State Helpers
// =============================================================================

fn mark_stage_running(
    job: &mut ResearchJob,
    stage_id: &str,
    progress_pct: i32,
    model_used: Option<&str>,
) {
    let now = Utc::now().to_rfc3339();
    job.current_stage = stage_id.to_string();
    job.progress_pct = progress_pct;
    job.updated_at = now.clone();
    if let Some(s) = job.stages.iter_mut().find(|s| s.id == stage_id) {
        s.status = "running".to_string();
        if let Some(m) = model_used {
            s.model_used = Some(m.to_string());
        }
        s.started_at = Some(now);
    }
}

fn mark_stage_completed(
    job: &mut ResearchJob,
    stage_id: &str,
    progress_pct: i32,
    summary: String,
    model_used: Option<&str>,
) {
    let now = Utc::now().to_rfc3339();
    job.current_stage = stage_id.to_string();
    job.progress_pct = progress_pct;
    job.updated_at = now.clone();
    if let Some(s) = job.stages.iter_mut().find(|s| s.id == stage_id) {
        s.status = "completed".to_string();
        s.summary = Some(summary);
        if let Some(m) = model_used {
            s.model_used = Some(m.to_string());
        }
        s.completed_at = Some(now);
    }
}

async fn fail_job(state: &AppState, job: &mut ResearchJob, stage_id: &str, error_msg: &str) {
    let now = Utc::now().to_rfc3339();
    job.status = "failed".to_string();
    job.current_stage = stage_id.to_string();
    job.error = Some(error_msg.to_string());
    job.updated_at = now.clone();
    if let Some(s) = job.stages.iter_mut().find(|s| s.id == stage_id) {
        s.status = "failed".to_string();
        s.summary = Some(error_msg.to_string());
        s.completed_at = Some(now);
    }
    state.publish_job_update(job).await;
}

// =============================================================================
// Prompt Formatting Helpers
// =============================================================================

fn fmt_usd_compact(v: Option<f64>) -> String {
    match v {
        Some(n) if n.abs() >= 1e12 => format!("${:.2}T", n / 1e12),
        Some(n) if n.abs() >= 1e9 => format!("${:.2}B", n / 1e9),
        Some(n) if n.abs() >= 1e6 => format!("${:.1}M", n / 1e6),
        Some(n) => format!("${:.2}", n),
        None => "N/A".to_string(),
    }
}

fn fmt_pct_dec(v: Option<f64>) -> String {
    match v {
        Some(n) => format!("{:.1}%", n * 100.0),
        None => "N/A".to_string(),
    }
}

fn fmt_mult(v: Option<f64>) -> String {
    match v {
        Some(n) => format!("{:.1}x", n),
        None => "N/A".to_string(),
    }
}

fn format_company_profile(ov: &StockOverview) -> String {
    format!(
        "### Company Profile\n\
        - Company: {} ({})\n\
        - SEC CIK: {}\n\
        - Sector / Industry: {}\n\
        - Exchanges: {}\n\
        - Current Share Price: ${:.2} (Daily Change: {})\n\
        - 52-Week Range: {} - {}\n\
        - Market Cap: {} | Enterprise Value: {}\n\
        - Latest Revenue: {} | Net Income: {} | Free Cash Flow: {}\n\
        - Multiples: P/E {} | EV/EBITDA {} | P/FCF {}\n",
        ov.company_name,
        ov.ticker,
        ov.cik,
        ov.sector.as_deref().unwrap_or("N/A"),
        ov.exchanges.join(", "),
        ov.quote.price,
        ov.quote
            .change_pct
            .map(|c| format!("{:+.2}%", c))
            .unwrap_or_else(|| "N/A".to_string()),
        ov.quote
            .fifty_two_week_low
            .map(|p| format!("${p:.2}"))
            .unwrap_or_else(|| "N/A".to_string()),
        ov.quote
            .fifty_two_week_high
            .map(|p| format!("${p:.2}"))
            .unwrap_or_else(|| "N/A".to_string()),
        fmt_usd_compact(ov.market_cap),
        fmt_usd_compact(ov.enterprise_value),
        fmt_usd_compact(ov.latest_revenue),
        fmt_usd_compact(ov.latest_net_income),
        fmt_usd_compact(ov.latest_free_cash_flow),
        fmt_mult(ov.pe_ratio),
        fmt_mult(ov.ev_to_ebitda),
        fmt_mult(ov.price_to_fcf),
    )
}

fn format_financials_table(fin: &FinancialsBundle) -> String {
    let mut out = String::from("### Multi-Year SEC XBRL Annual Financials\n");
    out.push_str("| FY | Revenue | Op Income | Net Income | EPS | OCF | CapEx | FCF | Cash | Total Debt | Equity |\n");
    out.push_str("|---|---|---|---|---|---|---|---|---|---|---|\n");

    let recent_annual: Vec<&FinancialPeriod> = fin.annual.iter().rev().take(7).collect();
    for p in recent_annual.into_iter().rev() {
        out.push_str(&format!(
            "| FY{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            p.fiscal_year,
            fmt_usd_compact(p.revenue),
            fmt_usd_compact(p.operating_income),
            fmt_usd_compact(p.net_income),
            p.eps_diluted
                .map(|e| format!("${e:.2}"))
                .unwrap_or_else(|| "N/A".to_string()),
            fmt_usd_compact(p.operating_cash_flow),
            fmt_usd_compact(p.capex),
            fmt_usd_compact(p.free_cash_flow),
            fmt_usd_compact(p.cash_and_equivalents),
            fmt_usd_compact(p.total_debt),
            fmt_usd_compact(p.stockholders_equity),
        ));
    }

    if let Some(ttm) = &fin.ttm {
        out.push_str(&format!(
            "| TTM | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            fmt_usd_compact(ttm.revenue),
            fmt_usd_compact(ttm.operating_income),
            fmt_usd_compact(ttm.net_income),
            ttm.eps_diluted
                .map(|e| format!("${e:.2}"))
                .unwrap_or_else(|| "N/A".to_string()),
            fmt_usd_compact(ttm.operating_cash_flow),
            fmt_usd_compact(ttm.capex),
            fmt_usd_compact(ttm.free_cash_flow),
            fmt_usd_compact(ttm.cash_and_equivalents),
            fmt_usd_compact(ttm.total_debt),
            fmt_usd_compact(ttm.stockholders_equity),
        ));
    }

    out.push_str("\n### Financial Ratios Over Time\n");
    out.push_str("| FY | Gross Mgn | Op Mgn | Net Mgn | FCF Mgn | ROE | ROA | ROIC | D/E | Curr Ratio | Rev YoY | P/E |\n");
    out.push_str("|---|---|---|---|---|---|---|---|---|---|---|---|\n");

    let recent_ratios: Vec<&FinancialRatios> = fin.annual_ratios.iter().rev().take(6).collect();
    for r in recent_ratios.into_iter().rev() {
        out.push_str(&format!(
            "| FY{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            r.fiscal_year,
            fmt_pct_dec(r.gross_margin),
            fmt_pct_dec(r.operating_margin),
            fmt_pct_dec(r.net_margin),
            fmt_pct_dec(r.fcf_margin),
            fmt_pct_dec(r.roe),
            fmt_pct_dec(r.roa),
            fmt_pct_dec(r.roic),
            r.debt_to_equity
                .map(|v| format!("{v:.2}x"))
                .unwrap_or_else(|| "N/A".to_string()),
            r.current_ratio
                .map(|v| format!("{v:.2}x"))
                .unwrap_or_else(|| "N/A".to_string()),
            fmt_pct_dec(r.revenue_yoy),
            fmt_mult(r.pe_ratio),
        ));
    }

    out.push_str(&format!(
        "\n### Historical CAGRs\n\
        - Revenue CAGR: 1Y {}, 3Y {}, 5Y {}\n\
        - Operating Income CAGR: 1Y {}, 3Y {}, 5Y {}\n\
        - Net Income CAGR: 1Y {}, 3Y {}, 5Y {}\n\
        - Free Cash Flow CAGR: 1Y {}, 3Y {}, 5Y {}\n\
        - Diluted EPS CAGR: 1Y {}, 3Y {}, 5Y {}\n",
        fmt_pct_dec(fin.growth.revenue.cagr_1y),
        fmt_pct_dec(fin.growth.revenue.cagr_3y),
        fmt_pct_dec(fin.growth.revenue.cagr_5y),
        fmt_pct_dec(fin.growth.operating_income.cagr_1y),
        fmt_pct_dec(fin.growth.operating_income.cagr_3y),
        fmt_pct_dec(fin.growth.operating_income.cagr_5y),
        fmt_pct_dec(fin.growth.net_income.cagr_1y),
        fmt_pct_dec(fin.growth.net_income.cagr_3y),
        fmt_pct_dec(fin.growth.net_income.cagr_5y),
        fmt_pct_dec(fin.growth.free_cash_flow.cagr_1y),
        fmt_pct_dec(fin.growth.free_cash_flow.cagr_3y),
        fmt_pct_dec(fin.growth.free_cash_flow.cagr_5y),
        fmt_pct_dec(fin.growth.eps_diluted.cagr_1y),
        fmt_pct_dec(fin.growth.eps_diluted.cagr_3y),
        fmt_pct_dec(fin.growth.eps_diluted.cagr_5y),
    ));

    out
}

fn format_valuation_summary(val: &ValuationSummary) -> String {
    let mut out = format!(
        "### Deterministic Valuation & DCF Models\n\
        - Current Price: ${:.2} | Base Revenue: {} | Base FCF: {} (FCF Margin: {:.1}%)\n\
        - DCF Bear Case: ${:.2}/sh ({:+.1}%) [WACC {:.1}%, Terminal {:.1}%, Target FCF Margin {:.1}%]\n\
        - DCF Base Case: ${:.2}/sh ({:+.1}%) [WACC {:.1}%, Terminal {:.1}%, Target FCF Margin {:.1}%]\n\
        - DCF Bull Case: ${:.2}/sh ({:+.1}%) [WACC {:.1}%, Terminal {:.1}%, Target FCF Margin {:.1}%]\n\
        - Reverse DCF Implied 5Y Growth Rate: {}\n\
        - Graham Number: {}\n",
        val.current_price,
        fmt_usd_compact(Some(val.base_revenue)),
        fmt_usd_compact(Some(val.base_fcf)),
        val.base_fcf_margin * 100.0,
        val.bear_case.intrinsic_value_per_share,
        val.bear_case.upside_pct,
        val.bear_case.assumptions.wacc * 100.0,
        val.bear_case.assumptions.terminal_growth * 100.0,
        val.bear_case.assumptions.target_fcf_margin * 100.0,
        val.base_case.intrinsic_value_per_share,
        val.base_case.upside_pct,
        val.base_case.assumptions.wacc * 100.0,
        val.base_case.assumptions.terminal_growth * 100.0,
        val.base_case.assumptions.target_fcf_margin * 100.0,
        val.bull_case.intrinsic_value_per_share,
        val.bull_case.upside_pct,
        val.bull_case.assumptions.wacc * 100.0,
        val.bull_case.assumptions.terminal_growth * 100.0,
        val.bull_case.assumptions.target_fcf_margin * 100.0,
        fmt_pct_dec(val.reverse_dcf_implied_growth),
        val.multiples
            .graham_number
            .map(|g| format!("${g:.2}"))
            .unwrap_or_else(|| "N/A".to_string()),
    );

    out.push_str("\n### Multiples Valuation Ranges\n");
    for opt in [
        &val.multiples.pe_valuation,
        &val.multiples.ev_ebitda_valuation,
        &val.multiples.p_fcf_valuation,
    ] {
        let fmt_px = |p: Option<f64>| {
            p.map(|v| format!("${v:.2}"))
                .unwrap_or_else(|| "N/A".to_string())
        };
        out.push_str(&format!(
            "- {}: Low {} ({:.1}x) | Mid {} ({:.1}x) | High {} ({:.1}x) [Current: {}]\n",
            opt.metric,
            fmt_px(opt.low_price),
            opt.low_multiple,
            fmt_px(opt.mid_price),
            opt.mid_multiple,
            fmt_px(opt.high_price),
            opt.high_multiple,
            fmt_mult(opt.current_multiple),
        ));
    }

    out
}

fn format_key_metrics_table(full: &FullStockData) -> String {
    let ov = &full.overview;
    let val = &full.valuation;
    let latest_ratio = full
        .financials
        .ttm_ratios
        .as_ref()
        .or_else(|| full.financials.annual_ratios.last());

    format!(
        "| Metric | Value | Metric | Value |\n\
        |---|---|---|---|\n\
        | Current Price | ${:.2} | Market Cap | {} |\n\
        | Revenue (Latest) | {} | Net Income (Latest) | {} |\n\
        | Free Cash Flow | {} | Gross / Op Margin | {} / {} |\n\
        | ROE / ROIC | {} / {} | P/E / EV-EBITDA | {} / {} |\n\
        | DCF Bear / Base / Bull | ${:.2} / ${:.2} / ${:.2} | Reverse DCF Implied Growth | {} |",
        ov.quote.price,
        fmt_usd_compact(ov.market_cap),
        fmt_usd_compact(ov.latest_revenue),
        fmt_usd_compact(ov.latest_net_income),
        fmt_usd_compact(ov.latest_free_cash_flow),
        fmt_pct_dec(latest_ratio.and_then(|r| r.gross_margin)),
        fmt_pct_dec(latest_ratio.and_then(|r| r.operating_margin)),
        fmt_pct_dec(latest_ratio.and_then(|r| r.roe)),
        fmt_pct_dec(latest_ratio.and_then(|r| r.roic)),
        fmt_mult(ov.pe_ratio),
        fmt_mult(ov.ev_to_ebitda),
        val.bear_case.intrinsic_value_per_share,
        val.base_case.intrinsic_value_per_share,
        val.bull_case.intrinsic_value_per_share,
        fmt_pct_dec(val.reverse_dcf_implied_growth),
    )
}

fn build_business_moat_prompt(profile: &str, excerpts: Option<&FilingExcerpts>) -> String {
    let mut prompt = String::from(profile);
    if let Some(ex) = excerpts {
        if let Some(k10) = &ex.latest_10k {
            prompt.push_str(&format!(
                "\n### Latest SEC {} (Filed {})\n",
                k10.form, k10.filing_date
            ));
            if let Some(biz) = &k10.business {
                prompt.push_str("#### Item 1: Business Excerpt\n");
                prompt.push_str(&truncate_chars(biz, 5500));
                prompt.push('\n');
            }
            if let Some(mda) = &k10.mda {
                prompt.push_str("\n#### Item 7: MD&A Excerpt\n");
                prompt.push_str(&truncate_chars(mda, 4500));
                prompt.push('\n');
            }
            if k10.business.is_none() && k10.mda.is_none() {
                prompt.push_str(&truncate_chars(&k10.full_excerpt, 7000));
                prompt.push('\n');
            }
        }
        if let Some(q10) = &ex.latest_10q {
            prompt.push_str(&format!(
                "\n### Latest SEC {} (Filed {})\n",
                q10.form, q10.filing_date
            ));
            let text = q10.mda.as_deref().unwrap_or(&q10.full_excerpt);
            prompt.push_str(&truncate_chars(text, 2500));
            prompt.push('\n');
        }
    }
    prompt
}

fn build_risk_bear_prompt(
    profile: &str,
    financials: &str,
    valuation: &str,
    excerpts: Option<&FilingExcerpts>,
) -> String {
    let mut prompt = format!("{profile}\n\n{valuation}\n\n");
    // Include compact financials tail for balance sheet & leverage context
    prompt.push_str(&truncate_chars(financials, 3500));
    prompt.push('\n');

    if let Some(ex) = excerpts {
        if let Some(k10) = &ex.latest_10k {
            prompt.push_str(&format!(
                "\n### SEC {} Risk Factors (Filed {})\n",
                k10.form, k10.filing_date
            ));
            if let Some(rf) = &k10.risk_factors {
                prompt.push_str(&truncate_chars(rf, 6500));
            } else {
                prompt.push_str(&truncate_chars(&k10.full_excerpt, 4000));
            }
            prompt.push('\n');
        }
    }
    prompt
}

fn build_news_catalyst_prompt(
    profile: &str,
    ov: &StockOverview,
    articles: &[NewsArticle],
) -> String {
    let mut prompt = String::from(profile);
    prompt.push_str("\n### Recent SEC Filings\n");
    for f in ov.recent_filings.iter().take(10) {
        prompt.push_str(&format!(
            "- {} (Filed {}): {}\n",
            f.form,
            f.filing_date,
            f.primary_doc_description
                .as_deref()
                .unwrap_or(&f.primary_document)
        ));
    }

    prompt.push_str("\n### Recent News & Material Events\n");
    if articles.is_empty() {
        prompt.push_str("No recent public news articles were retrieved.\n");
    } else {
        for art in articles.iter().take(18) {
            prompt.push_str(&format!(
                "- [{} | {} | {}] {}\n",
                art.published_at.as_deref().unwrap_or("recent"),
                art.source,
                art.sentiment.as_deref().unwrap_or("unrated"),
                art.title
            ));
            if let Some(h) = art.ai_highlight.as_deref().or(art.raw_snippet.as_deref()) {
                let clean = h.trim();
                if !clean.is_empty() {
                    prompt.push_str(&format!("  Detail: {}\n", truncate_chars(clean, 240)));
                }
            }
        }
    }
    prompt
}

#[allow(clippy::too_many_arguments)]
fn build_cro_prompt(
    profile: &str,
    valuation: &str,
    key_metrics_md: &str,
    business_md: &str,
    financial_md: &str,
    risk_md: &str,
    news_md: &str,
) -> String {
    format!(
        "{profile}\n\n### Key Metrics Snapshot\n{key_metrics_md}\n\n{valuation}\n\n\
        === SPECIALIST REPORT 1: BUSINESS & MOAT ANALYST ===\n{business_md}\n\n\
        === SPECIALIST REPORT 2: FINANCIAL & VALUATION ANALYST ===\n{financial_md}\n\n\
        === SPECIALIST REPORT 3: RISK & BEAR CASE ANALYST ===\n{risk_md}\n\n\
        === SPECIALIST REPORT 4: NEWS & CATALYST ANALYST ===\n{news_md}\n\n\
        Synthesize these reports into the required JSON verdict object."
    )
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{taken}...")
    } else {
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AgentModelConfig;

    fn sample_settings(global_model: &str, agent_models: AgentModelConfig) -> SettingsResponse {
        SettingsResponse {
            llm_base_url: "http://localhost:11434/v1".to_string(),
            llm_api_key: String::new(),
            llm_model: global_model.to_string(),
            sec_user_agent: "BellwetherTest/0.1".to_string(),
            news_refresh_hours: 24,
            llm_configured: true,
            agent_models,
        }
    }

    #[test]
    fn test_resolve_model_for_task_priority() {
        let cfg = AgentModelConfig {
            business_moat: "claude-sonnet-4".to_string(),
            financial_valuation: "auto".to_string(),
            risk_bear: String::new(),
            news_catalyst: "gpt-4.1-mini".to_string(),
            chief_editor: "claude-opus-4".to_string(),
            news_summarizer: "qwen3-8b".to_string(),
        };

        // 1. Explicit global default + per-task overrides
        let settings = sample_settings("DeepSeek-V4.1-Flash-1017", cfg.clone());
        assert_eq!(
            resolve_model_for_task(&settings, "business_moat", "fallback-m"),
            "claude-sonnet-4"
        );
        // "auto" on task falls back to global explicit model
        assert_eq!(
            resolve_model_for_task(&settings, "financial_valuation", "fallback-m"),
            "DeepSeek-V4.1-Flash-1017"
        );
        // Empty task falls back to global explicit model
        assert_eq!(
            resolve_model_for_task(&settings, "risk_bear", "fallback-m"),
            "DeepSeek-V4.1-Flash-1017"
        );
        assert_eq!(
            resolve_model_for_task(&settings, "chief_editor", "fallback-m"),
            "claude-opus-4"
        );
        assert_eq!(
            resolve_model_for_task(&settings, "news_summarizer", "fallback-m"),
            "qwen3-8b"
        );

        // 2. Global "auto" falls back to discovered_fallback when task override is empty/"auto"
        let auto_settings = sample_settings("auto", cfg);
        assert_eq!(
            resolve_model_for_task(&auto_settings, "risk_bear", "discovered-default"),
            "discovered-default"
        );
        assert_eq!(
            resolve_model_for_task(&auto_settings, "financial_valuation", "discovered-default"),
            "discovered-default"
        );
        // Explicit task override still wins over global "auto"
        assert_eq!(
            resolve_model_for_task(&auto_settings, "news_catalyst", "discovered-default"),
            "gpt-4.1-mini"
        );
    }

    #[test]
    fn test_summarize_models_used() {
        // Uniform single model
        assert_eq!(
            summarize_models_used(
                "DeepSeek-V4.1-Flash-1017",
                &[
                    "DeepSeek-V4.1-Flash-1017",
                    "DeepSeek-V4.1-Flash-1017",
                    "DeepSeek-V4.1-Flash-1017",
                    "DeepSeek-V4.1-Flash-1017",
                ]
            ),
            "DeepSeek-V4.1-Flash-1017"
        );

        // One distinct specialist model
        assert_eq!(
            summarize_models_used(
                "claude-opus-4",
                &["gpt-4.1-mini", "claude-opus-4", "gpt-4.1-mini", "claude-opus-4"]
            ),
            "claude-opus-4 (+1 specialist model)"
        );

        // Multiple distinct specialist models
        assert_eq!(
            summarize_models_used(
                "claude-opus-4",
                &["claude-sonnet-4", "o3-mini", "claude-sonnet-4", "gpt-4o-mini"]
            ),
            "claude-opus-4 (+3 specialist models)"
        );
    }
}
