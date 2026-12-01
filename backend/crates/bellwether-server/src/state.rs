use std::collections::HashMap;
use std::sync::Arc;

use bellwether_data::DataClient;
use tokio::sync::{broadcast, Mutex, RwLock};
use tracing::warn;

use crate::db::Database;
use crate::llm::LlmClient;
use crate::models::ResearchJob;

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    pub llm: LlmClient,
    pub data_client: DataClient,
    pub job_channels: Arc<RwLock<HashMap<String, broadcast::Sender<ResearchJob>>>>,
    /// Per-ticker mutex used to coalesce concurrent SEC/market bundle fetches (singleflight)
    /// so simultaneous `/overview`, `/financials`, and `/valuation` requests only hit SEC once.
    ticker_fetch_locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

impl AppState {
    pub fn new(db: Database, llm: LlmClient, data_client: DataClient) -> Self {
        Self {
            db,
            llm,
            data_client,
            job_channels: Arc::new(RwLock::new(HashMap::new())),
            ticker_fetch_locks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn ticker_fetch_lock(&self, ticker: &str) -> Arc<Mutex<()>> {
        let key = ticker.trim().to_uppercase();
        let mut map = self.ticker_fetch_locks.lock().await;
        map.entry(key)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    pub async fn create_job_channel(&self, job_id: &str) -> broadcast::Sender<ResearchJob> {
        let (tx, _) = broadcast::channel(64);
        let mut guard = self.job_channels.write().await;
        guard.insert(job_id.to_string(), tx.clone());
        tx
    }

    pub async fn subscribe_job(&self, job_id: &str) -> Option<broadcast::Receiver<ResearchJob>> {
        let guard = self.job_channels.read().await;
        guard.get(job_id).map(|tx| tx.subscribe())
    }

    pub async fn publish_job_update(&self, job: &ResearchJob) {
        if let Err(err) = self.db.upsert_research_job(job).await {
            warn!(job_id = %job.id, error = %err, "Failed to persist research job update");
        }
        let guard = self.job_channels.read().await;
        if let Some(tx) = guard.get(&job.id) {
            let _ = tx.send(job.clone());
        }
    }

    pub async fn schedule_job_channel_cleanup(&self, job_id: String) {
        let channels = self.job_channels.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            let mut guard = channels.write().await;
            guard.remove(&job_id);
        });
    }
}
