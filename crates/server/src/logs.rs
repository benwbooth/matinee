//! The server log: printed to stdout (Docker keeps it) and the most recent
//! lines kept in memory for the Logs page. The detail level is a setting and
//! changes without a restart.

use crate::AppState;
use crate::auth::Owner;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use matinee_core::LogLine;
use serde::Deserialize;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, Registry, reload};

const KEEP: usize = 5000;

#[derive(Clone, Default)]
pub struct Logs {
    lines: Arc<Mutex<VecDeque<LogLine>>>,
}

static FILTER: OnceLock<reload::Handle<EnvFilter, Registry>> = OnceLock::new();

/// Library crates stay quiet unless something is wrong.
fn filter(level: &str) -> EnvFilter {
    // html5ever warns about every odd table on indexer pages: harmless noise.
    EnvFilter::new(format!("warn,html5ever=error,matinee_server={level},matinee_core={level}"))
}

impl Logs {
    /// Install the global logger. `RUST_LOG` overrides the setting when set.
    pub fn init() -> Logs {
        let logs = Logs::default();
        let initial = std::env::var("RUST_LOG").ok().map(EnvFilter::new).unwrap_or_else(|| filter("info"));
        let (filter_layer, handle) = reload::Layer::new(initial);
        let _ = FILTER.set(handle);
        let _ = tracing_subscriber::registry()
            .with(filter_layer)
            .with(tracing_subscriber::fmt::layer())
            .with(Capture { logs: logs.clone() })
            .try_init();
        logs
    }

    pub fn set_level(level: &str) {
        if std::env::var_os("RUST_LOG").is_some() {
            return;
        }
        if let Some(h) = FILTER.get() {
            let _ = h.reload(filter(level));
        }
    }

    pub fn recent(&self, min_level: Level, query: Option<&str>, limit: usize) -> Vec<LogLine> {
        let lines = self.lines.lock().unwrap();
        let query = query.map(str::to_lowercase);
        lines
            .iter()
            .rev()
            .filter(|l| level_rank(&l.level) >= level_rank(min_level.as_str()))
            .filter(|l| {
                query.as_ref().is_none_or(|q| l.message.to_lowercase().contains(q) || l.target.to_lowercase().contains(q))
            })
            .take(limit)
            .cloned()
            .collect()
    }
}

fn level_rank(level: &str) -> u8 {
    match level.to_ascii_uppercase().as_str() {
        "TRACE" => 0,
        "DEBUG" => 1,
        "INFO" => 2,
        "WARN" => 3,
        _ => 4,
    }
}

struct Capture {
    logs: Logs,
}

#[derive(Default)]
struct Fields {
    message: String,
    extra: Vec<String>,
}

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{value:?}");
        } else {
            self.extra.push(format!("{}={value:?}", field.name()));
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_owned();
        } else {
            self.extra.push(format!("{}={value}", field.name()));
        }
    }
}

impl<S: Subscriber> Layer<S> for Capture {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let mut fields = Fields::default();
        event.record(&mut fields);
        let mut message = fields.message;
        if !fields.extra.is_empty() {
            message = format!("{message} ({})", fields.extra.join(", "));
        }
        let line = LogLine {
            at: chrono::Utc::now().to_rfc3339(),
            level: event.metadata().level().to_string(),
            target: event.metadata().target().to_owned(),
            message,
        };
        let mut lines = self.logs.lines.lock().unwrap();
        if lines.len() == KEEP {
            lines.pop_front();
        }
        lines.push_back(line);
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/logs", get(recent))
}

#[derive(Deserialize)]
struct LogQuery {
    level: Option<String>,
    q: Option<String>,
    limit: Option<usize>,
}

async fn recent(State(state): State<AppState>, _owner: Owner, Query(q): Query<LogQuery>) -> Json<Vec<LogLine>> {
    let level = match q.level.as_deref() {
        Some("trace") => Level::TRACE,
        Some("debug") => Level::DEBUG,
        Some("warn") => Level::WARN,
        Some("error") => Level::ERROR,
        _ => Level::INFO,
    };
    Json(state.logs.recent(level, q.q.as_deref().filter(|s| !s.is_empty()), q.limit.unwrap_or(500).min(KEEP)))
}
