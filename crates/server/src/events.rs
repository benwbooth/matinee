//! The event bus and history log. Every subsystem reports what happened here;
//! each event is stored (the History page) and pushed live to signed-in
//! owners over `/api/events` (a WebSocket), so pages update without polling.

use crate::AppState;
use crate::auth::Owner;
use crate::error::AppResult;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use matinee_core::{Event, HistoryPage, Level};
use serde::Deserialize;
use serde_json::Value;
use sqlx::SqlitePool;
use tokio::sync::broadcast;

/// An event before it is stored.
pub struct EventInput {
    kind: String,
    level: Level,
    source: String,
    message: String,
    user_id: Option<i64>,
    data: Value,
}

impl EventInput {
    pub fn new(kind: &str, level: Level, source: &str, message: impl Into<String>) -> EventInput {
        EventInput {
            kind: kind.into(),
            level,
            source: source.into(),
            message: message.into(),
            user_id: None,
            data: Value::Null,
        }
    }

    /// The account that did it (or that it happened to).
    pub fn by(mut self, user_id: i64) -> EventInput {
        self.user_id = Some(user_id);
        self
    }

    pub fn data(mut self, data: Value) -> EventInput {
        self.data = data;
        self
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }
}

#[derive(Clone)]
pub struct Events {
    db: SqlitePool,
    live: broadcast::Sender<Event>,
}

impl Events {
    pub fn new(db: SqlitePool) -> Events {
        Events { db, live: broadcast::channel(256).0 }
    }

    /// Store and broadcast. A failure to store is logged, never passed on:
    /// reporting something must not make the thing itself fail.
    pub async fn emit(&self, input: EventInput) {
        let at = Utc::now().to_rfc3339();
        let stored = sqlx::query(
            "INSERT INTO events (at, kind, level, source, message, user_id, data) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&at)
        .bind(&input.kind)
        .bind(input.level.as_str())
        .bind(&input.source)
        .bind(&input.message)
        .bind(input.user_id)
        .bind(input.data.to_string())
        .execute(&self.db)
        .await;
        let id = match stored {
            Ok(r) => r.last_insert_rowid(),
            Err(e) => {
                tracing::error!("couldn't record event {}: {e}", input.kind);
                0
            }
        };
        let user_name = match input.user_id {
            Some(uid) => sqlx::query_scalar("SELECT display_name FROM users WHERE id = ?")
                .bind(uid)
                .fetch_optional(&self.db)
                .await
                .ok()
                .flatten(),
            None => None,
        };
        match input.level {
            Level::Error => tracing::error!(kind = %input.kind, "{}", input.message),
            Level::Warning => tracing::warn!(kind = %input.kind, "{}", input.message),
            Level::Info => tracing::info!(kind = %input.kind, "{}", input.message),
        }
        let _ = self.live.send(Event {
            id,
            at,
            kind: input.kind,
            level: input.level,
            source: input.source,
            message: input.message,
            user_id: input.user_id,
            user_name,
            data: input.data,
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.live.subscribe()
    }

    /// Delete events older than `days`. Returns how many went.
    pub async fn prune(&self, days: i64) -> anyhow::Result<u64> {
        let cutoff = (Utc::now() - chrono::TimeDelta::days(days)).to_rfc3339();
        Ok(sqlx::query("DELETE FROM events WHERE at < ?").bind(cutoff).execute(&self.db).await?.rows_affected())
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/history", get(history)).route("/api/events", get(live))
}

#[derive(Deserialize)]
struct HistoryQuery {
    /// Only events with an id below this (the last one of the previous page).
    before: Option<i64>,
    limit: Option<i64>,
    /// Minimum level.
    level: Option<String>,
    /// Kind prefix, e.g. `user.` or `task.`.
    kind: Option<String>,
    source: Option<String>,
    /// Free text in the message.
    q: Option<String>,
}

#[derive(sqlx::FromRow)]
struct EventRow {
    id: i64,
    at: String,
    kind: String,
    level: String,
    source: String,
    message: String,
    user_id: Option<i64>,
    user_name: Option<String>,
    data: String,
}

async fn history(State(state): State<AppState>, _owner: Owner, Query(q): Query<HistoryQuery>) -> AppResult<Json<HistoryPage>> {
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let min_level = q.level.as_deref().and_then(Level::parse).unwrap_or(Level::Info);
    let levels: Vec<&str> = [Level::Info, Level::Warning, Level::Error]
        .into_iter()
        .filter(|l| *l >= min_level)
        .map(Level::as_str)
        .collect();
    let mut sql = String::from(
        "SELECT e.id, e.at, e.kind, e.level, e.source, e.message, e.user_id, u.display_name AS user_name, e.data
         FROM events e LEFT JOIN users u ON u.id = e.user_id WHERE e.id < ?",
    );
    sql.push_str(&format!(" AND e.level IN ({})", vec!["?"; levels.len()].join(", ")));
    if q.kind.is_some() {
        sql.push_str(" AND e.kind LIKE ? ESCAPE '\\'");
    }
    if q.source.is_some() {
        sql.push_str(" AND e.source = ?");
    }
    if q.q.is_some() {
        sql.push_str(" AND e.message LIKE ? ESCAPE '\\'");
    }
    sql.push_str(" ORDER BY e.id DESC LIMIT ?");
    let escape = |s: &str| s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let mut query = sqlx::query_as::<_, EventRow>(&sql).bind(q.before.unwrap_or(i64::MAX));
    for l in levels {
        query = query.bind(l);
    }
    if let Some(k) = &q.kind {
        query = query.bind(format!("{}%", escape(k)));
    }
    if let Some(s) = &q.source {
        query = query.bind(s);
    }
    if let Some(t) = &q.q {
        query = query.bind(format!("%{}%", escape(t)));
    }
    let mut rows = query.bind(limit + 1).fetch_all(&state.db).await?;
    let more = rows.len() as i64 > limit;
    rows.truncate(limit as usize);
    Ok(Json(HistoryPage {
        events: rows
            .into_iter()
            .map(|r| Event {
                id: r.id,
                at: r.at,
                kind: r.kind,
                level: Level::parse(&r.level).unwrap_or(Level::Info),
                source: r.source,
                message: r.message,
                user_id: r.user_id,
                user_name: r.user_name,
                data: serde_json::from_str(&r.data).unwrap_or(Value::Null),
            })
            .collect(),
        more,
    }))
}

/// Live events for the owner's open pages.
async fn live(State(state): State<AppState>, _owner: Owner, ws: WebSocketUpgrade) -> Response {
    let rx = state.events.subscribe();
    ws.on_upgrade(move |socket| forward(socket, rx))
}

async fn forward(socket: WebSocket, mut rx: broadcast::Receiver<Event>) {
    use futures_util::{SinkExt, StreamExt};
    let (mut tx, mut incoming) = socket.split();
    loop {
        tokio::select! {
            event = rx.recv() => match event {
                Ok(event) => {
                    let Ok(text) = serde_json::to_string(&event) else { continue };
                    if tx.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                // Too slow to keep up: tell the page to reload what it shows.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    if tx.send(Message::Text("{\"lagged\":true}".into())).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
            msg = incoming.next() => match msg {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                _ => {}
            },
        }
    }
    let _ = socket_close(&mut tx).await;
}

async fn socket_close<S: futures_util::Sink<Message> + Unpin>(tx: &mut S) -> Result<(), S::Error> {
    use futures_util::SinkExt;
    tx.close().await
}
