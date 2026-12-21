//! D95 stage 5: the background jobs, for every company open on this PC — recurring invoices
//! (D61; first a few seconds after start), automatic backups (D62; after a minute) and the
//! automatic online-shop and payment syncs (D39 / D40; after two minutes), then every hour.
//! Each pass goes through the companies open at that moment, so a company added while the app
//! runs is included, and one company's failure never stops the others'.

use crate::state::AppState;
use std::time::Duration;
use tokio::task::JoinHandle;

const HOUR: Duration = Duration::from_secs(3600);

pub struct Jobs {
    pub recurring: JoinHandle<()>,
    pub scheduler: JoinHandle<()>,
    pub shopify_sync: JoinHandle<()>,
}

pub fn spawn(state: AppState) -> Jobs {
    let s = state.clone();
    let recurring = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        loop {
            for c in s.open_companies() {
                crate::recurring_runner::run_and_record(&c.db).await;
            }
            tokio::time::sleep(HOUR).await;
        }
    });
    let s = state.clone();
    let scheduler = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(60)).await;
        loop {
            backups_due(&s).await;
            tokio::time::sleep(HOUR).await;
        }
    });
    let s = state;
    let shopify_sync = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(120)).await;
        loop {
            for c in s.open_companies() {
                if let Some(home) = &c.home {
                    integrations::sync_due(&c.db, home).await;
                }
            }
            tokio::time::sleep(HOUR).await;
        }
    });
    Jobs { recurring, scheduler, shopify_sync }
}

/// Each company's automatic backup, when it is due (one after the other).
pub async fn backups_due(state: &AppState) {
    for c in state.open_companies() {
        let company = match state.for_company(Some(&c.id)).and_then(|s| s.backup_company()) {
            Ok(company) => company,
            Err(_) => continue,
        };
        match backup::schedule::run_if_due(&c.db, &company).await {
            Some(Ok(info)) => tracing::info!(file = %info.file, "scheduled backup written and verified"),
            Some(Err(e)) => tracing::error!(company = %c.id, "scheduled backup failed: {e}"),
            None => {}
        }
    }
}
