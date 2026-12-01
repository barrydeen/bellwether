use std::time::Duration;

use tokio::time::Instant;
use tracing::{info, warn};

use crate::agents;
use crate::state::AppState;

/// Background Tokio task that checks watchlist stocks periodically (every `news_refresh_hours`,
/// default 24h) and refreshes public news + runs AI highlight analysis if an LLM endpoint is configured.
pub fn spawn_daily_news_scheduler(state: AppState) {
    tokio::spawn(async move {
        // Check once every 15 minutes whether the configured interval has elapsed.
        // This allows changes to `news_refresh_hours` in Settings to take effect without restart.
        let mut last_run: Option<Instant> = None;
        let check_interval = Duration::from_secs(15 * 60);

        // Give the server a short warm-up delay before the first scheduler check
        tokio::time::sleep(Duration::from_secs(30)).await;

        loop {
            let settings = match state.db.get_settings().await {
                Ok(s) => s,
                Err(err) => {
                    warn!(error = %err, "Scheduler failed to read settings");
                    tokio::time::sleep(check_interval).await;
                    continue;
                }
            };

            let refresh_secs = (settings.news_refresh_hours.max(1) as u64) * 3600;
            let should_run = match last_run {
                None => false, // Avoid hammering external RSS/LLM immediately on cold startup; wait 1 interval or manual refresh
                Some(prev) => prev.elapsed() >= Duration::from_secs(refresh_secs),
            };

            if last_run.is_none() {
                last_run = Some(Instant::now());
            }

            if should_run {
                last_run = Some(Instant::now());
                run_scheduled_news_cycle(&state).await;
            }

            tokio::time::sleep(check_interval).await;
        }
    });
}

async fn run_scheduled_news_cycle(state: &AppState) {
    let watchlist = match state.db.list_watchlist().await {
        Ok(items) => items,
        Err(err) => {
            warn!(error = %err, "Scheduler failed to load watchlist");
            return;
        }
    };

    if watchlist.is_empty() {
        return;
    }

    info!(
        count = watchlist.len(),
        "Starting scheduled daily news refresh cycle"
    );

    for item in watchlist {
        match agents::refresh_and_analyze_news(state, &item.ticker).await {
            Ok(resp) => {
                info!(
                    ticker = %item.ticker,
                    new_articles = resp.new_articles_count,
                    analyzed = resp.analyzed_count,
                    "Scheduled news refresh completed"
                );
            }
            Err(err) => {
                warn!(
                    ticker = %item.ticker,
                    error = %err,
                    "Scheduled news refresh failed for ticker"
                );
            }
        }
        // Polite delay between tickers to respect public RSS / SEC rate limits
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
