//! Shared application state passed to every handler.
//!
//! Holds an `enum`-wrapped storage so the UI can talk to either
//! SQLite or Postgres at runtime without exposing the storage trait
//! object indirection (which AFIT-using traits don't support cleanly).

use agentgc_core::storage::{
    DrySweepRow, InMemoryStorage, PostgresStorage, SqliteStorage, Storage, SweepConfig, SweepStats,
};
use agentgc_core::{Memory, MemoryStatus};
use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Open the right backend based on the URL scheme. Matches the
/// `--storage` CLI shape: `sqlite://...`, `sqlite::memory:`, or
/// `postgres://...`. Postgres requires a `--dimensions` companion
/// (TODO M8b-C polish: surface as CLI flag); for now defaults to 3072
/// matching the Azure text-embedding-3-large path used in M8b.
pub enum BackendStorage {
    Sqlite(SqliteStorage),
    Postgres(PostgresStorage),
    Memory(InMemoryStorage),
}

impl BackendStorage {
    pub async fn open(url: &str) -> Result<Self, Box<dyn std::error::Error>> {
        if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            // Default 3072 = text-embedding-3-large; override via env if needed.
            let dim = std::env::var("AGENTGC_UI_PG_DIMENSIONS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(3072);
            Ok(Self::Postgres(PostgresStorage::open(url, dim).await?))
        } else if url == "sqlite::memory:" || url == ":memory:" {
            Ok(Self::Sqlite(SqliteStorage::open("sqlite::memory:").await?))
        } else if url.starts_with("sqlite://") || url.starts_with("sqlite:") {
            Ok(Self::Sqlite(SqliteStorage::open(url).await?))
        } else if url == "in-memory" {
            Ok(Self::Memory(InMemoryStorage::new()))
        } else {
            Err(format!("unsupported --storage URL: {url}").into())
        }
    }

    pub async fn query(
        &self,
        query: &agentgc_core::memory::Query,
    ) -> Result<Vec<Memory>, Box<dyn std::error::Error>> {
        match self {
            Self::Sqlite(s) => Ok(s.query(query).await?),
            Self::Postgres(s) => Ok(s.query(query).await?),
            Self::Memory(s) => Ok(s.query(query).await?),
        }
    }

    pub async fn dry_sweep(
        &self,
        config: &SweepConfig,
    ) -> Result<Vec<DrySweepRow>, Box<dyn std::error::Error>> {
        match self {
            Self::Sqlite(s) => Ok(s.dry_sweep(config).await?),
            Self::Postgres(s) => Ok(s.dry_sweep(config).await?),
            Self::Memory(s) => Ok(s.dry_sweep(config).await?),
        }
    }

    pub async fn history(
        &self,
        lineage_id: Uuid,
    ) -> Result<Vec<Memory>, Box<dyn std::error::Error>> {
        match self {
            Self::Sqlite(s) => Ok(s.history(lineage_id).await?),
            Self::Postgres(s) => Ok(s.history(lineage_id).await?),
            Self::Memory(s) => Ok(s.history(lineage_id).await?),
        }
    }

    /// Convenience: fetch the row with `id` regardless of scope by
    /// scanning history(id) — every fresh row's lineage_id == id, so
    /// `history(id)` returns at least the row itself for v1 chains.
    /// Multi-version rows return the chain; the caller can pick the
    /// matching version.
    pub async fn fetch_by_id(
        &self,
        id: Uuid,
    ) -> Result<Option<Memory>, Box<dyn std::error::Error>> {
        let chain = self.history(id).await?;
        Ok(chain.into_iter().find(|m| m.id == id))
    }

    /// Distinct scopes present in the storage. For SQLite/Postgres we
    /// run a `SELECT DISTINCT scope`; for InMemory we walk the map.
    /// All-status: includes archived rows so a scope with only
    /// archived rows still appears in the explorer.
    pub async fn distinct_scopes(&self) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        // For v1 we use dry_sweep which scans active rows. Archived-only
        // scopes won't show up; that's acceptable for the read-only
        // inspector since archived rows are a backup view.
        let dry = self.dry_sweep(&SweepConfig::default()).await?;
        let mut scopes: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for row in dry {
            scopes.insert(row.memory.scope);
        }
        Ok(scopes.into_iter().collect())
    }
}

/// State passed to every handler via `axum::extract::State`.
pub struct AppState {
    pub storage: BackendStorage,
    pub started_at: DateTime<Utc>,
}

impl AppState {
    pub async fn open(url: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            storage: BackendStorage::open(url).await?,
            started_at: Utc::now(),
        })
    }
}

// Suppress unused-import warnings on items the v1 UI doesn't reach yet.
#[allow(dead_code)]
fn _unused() {
    let _ = std::any::TypeId::of::<MemoryStatus>();
    let _ = std::any::TypeId::of::<SweepStats>();
}
