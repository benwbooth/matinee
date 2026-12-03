//! Matinee server: accounts and the web UI for now; streaming, downloads,
//! requests and the rest arrive phase by phase (docs/DESIGN.md).

pub mod mkv;
pub mod accounts;
pub mod acquire;
pub mod auth;
pub mod backup;
pub mod calendar;
pub mod config;
pub mod crypt;
pub mod about;
pub mod discover;
pub mod debrid;
pub mod downloads;
pub mod error;
pub mod events;
pub mod family;
pub mod health;
pub mod indexers;
pub mod issues;
pub mod library;
pub mod lists;
pub mod logs;
pub mod notify;
pub mod premiumize;
pub mod qbit;
pub mod remote_cache;
pub mod requests;
pub mod retention;
pub mod settings;
pub mod stream;
pub mod subtitles;
pub mod tags;
pub mod tasks;
pub mod torrent_stream;
pub mod watch;

use axum::Router;
use axum::http::{HeaderValue, header};
use config::Config;
use sqlx::SqlitePool;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub config: Arc<Config>,
    pub throttle: Arc<auth::Throttle>,
    pub settings: settings::Settings,
    pub events: events::Events,
    pub scheduler: tasks::Scheduler,
    pub health: health::Health,
    pub logs: logs::Logs,
    pub qbit: qbit::Qbit,
    pub debrid: debrid::Debrid,
    pub downloads: downloads::Downloads,
    pub sessions: stream::Sessions,
    pub indexers: indexers::Indexers,
    pub watch: watch::WatchFeed,
}

impl AppState {
    pub async fn new(db: SqlitePool, config: Config, logs: logs::Logs) -> anyhow::Result<AppState> {
        crypt::init(&config.data_dir)?;
        let settings = settings::Settings::load(&db).await?;
        logs::Logs::set_level(&settings.text("logs.level"));
        Ok(AppState {
            events: events::Events::new(db.clone()),
            db,
            config: Arc::new(config),
            throttle: Arc::default(),
            settings,
            scheduler: tasks::Scheduler::default(),
            health: health::Health::default(),
            logs,
            qbit: qbit::Qbit::new(),
            debrid: debrid::Debrid::new(&std::env::var("MATINEE_PREMIUMIZE_URL").unwrap_or_else(|_| "https://www.premiumize.me/api".into())),
            downloads: downloads::Downloads::default(),
            sessions: stream::Sessions::default(),
            indexers: indexers::Indexers::default(),
            watch: watch::WatchFeed::default(),
        })
    }

    /// Settings that take effect right away.
    pub fn on_settings_changed(&self, keys: &[String]) {
        if keys.iter().any(|k| k == "logs.level") {
            logs::Logs::set_level(&self.settings.text("logs.level"));
        }
        if keys.iter().any(|k| k.starts_with("backup.")) {
            self.scheduler.reschedule(self);
        }
        if keys.iter().any(|k| k.starts_with("library.") && k != "library.roots") {
            self.scheduler.run_now("library_import");
        }
        if keys.iter().any(|k| k == "library.roots") {
            self.scheduler.run_now("library_scan");
        }
        if keys.iter().any(|k| k.starts_with("downloads.")) {
            self.scheduler.run_now("speed");
            self.debrid.nudge();
        }
        if keys.iter().any(|k| k.starts_with("premiumize.")) {
            *self.debrid.account.lock().unwrap() = None;
            self.debrid.nudge();
        }
        if keys.iter().any(|k| k.starts_with("qbit.")) {
            self.qbit.reset();
        }
        if keys.iter().any(|k| k.starts_with("health.") || k.starts_with("vpn.") || k.starts_with("qbit.") || k.starts_with("premiumize.")) {
            self.scheduler.run_now("health");
        }
    }
}

/// Response header carrying the web UI's version, so a page left open across
/// an upgrade notices and reloads.
pub const UI_VERSION_HEADER: &str = "x-matinee-ui";

const CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: https:; media-src 'self' blob: https:; connect-src 'self' ws: wss:; frame-ancestors 'none'; \
    base-uri 'none'; form-action 'self'";

pub fn router(state: AppState) -> Router {
    use axum::http::HeaderName;
    use tower_http::set_header::SetResponseHeaderLayer;

    let web_dir = state.config.web_dir.clone();
    let mut app = Router::new()
        .route("/healthz", axum::routing::get(|| async { "ok" }))
        .merge(accounts::routes())
        .merge(settings::routes())
        .merge(events::routes())
        .merge(tasks::routes())
        .merge(health::routes())
        .merge(backup::routes())
        .merge(logs::routes())
        .merge(tags::routes())
        .merge(qbit::routes())
        .merge(downloads::routes())
        .merge(library::routes())
        .merge(stream::routes())
        .merge(indexers::routes())
        .merge(acquire::routes())
        .merge(subtitles::routes())
        .merge(family::routes())
        .merge(requests::routes())
        .merge(notify::routes())
        .merge(discover::routes())
        .merge(about::routes())
        .merge(lists::routes())
        .merge(issues::routes())
        .merge(retention::routes())
        .merge(calendar::routes())
        .merge(watch::routes())
        // Unknown API paths are 404s, never the web UI's index.html.
        .route("/api/{*rest}", axum::routing::any(|| async { error::AppError::NotFound }))
        .with_state(state);
    let mut ui_version = None;
    match web_dir {
        Some(dir) => {
            let index = tower_http::services::ServeFile::new(dir.join("index.html"));
            let etag = web_etag(&dir);
            ui_version = Some(etag.clone());
            let files = tower_http::services::ServeDir::new(&dir).fallback(index);
            app = app.fallback_service(
                tower::ServiceBuilder::new()
                    .layer(axum::middleware::from_fn(move |req, next| revalidate(etag.clone(), req, next)))
                    .service(files),
            );
        }
        None => tracing::warn!("no web UI found; set MATINEE_WEB_DIR to serve it"),
    }
    let header = |name: HeaderName, value: &'static str| {
        SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value))
    };
    if let Some(v) = ui_version {
        app = app.layer(SetResponseHeaderLayer::overriding(HeaderName::from_static(UI_VERSION_HEADER), v));
    }
    app.layer(header(header::CONTENT_SECURITY_POLICY, CSP))
        .layer(header(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(header(header::REFERRER_POLICY, "no-referrer"))
        .layer(header(header::CACHE_CONTROL, "no-cache"))
        .layer(tower_http::compression::CompressionLayer::new())
}

/// One tag for the whole web UI, from its files' contents (nix store files all
/// date from 1970, so dates can't tell versions apart).
fn web_etag(dir: &std::path::Path) -> HeaderValue {
    use sha2::{Digest, Sha256};
    let mut paths: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    paths.sort();
    let mut hash = Sha256::new();
    for path in paths {
        hash.update(path.file_name().unwrap_or_default().as_encoded_bytes());
        hash.update(std::fs::read(&path).unwrap_or_default());
    }
    HeaderValue::from_str(&format!("\"{}\"", &hex::encode(hash.finalize())[..16])).expect("hex is a valid header")
}

async fn revalidate(etag: HeaderValue, mut req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    use axum::response::IntoResponse;
    if req.headers().get(header::IF_NONE_MATCH) == Some(&etag) {
        return (axum::http::StatusCode::NOT_MODIFIED, [(header::ETAG, etag)]).into_response();
    }
    req.headers_mut().remove(header::IF_MODIFIED_SINCE);
    let mut res = next.run(req).await;
    res.headers_mut().remove(header::LAST_MODIFIED);
    if res.status().is_success() {
        res.headers_mut().insert(header::ETAG, etag);
    }
    res
}

/// Open (creating if needed) the database and bring its schema up to date.
pub async fn open_db(url: &str) -> anyhow::Result<SqlitePool> {
    use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
    use std::str::FromStr;
    let options = SqliteConnectOptions::from_str(url)?
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(std::time::Duration::from_secs(30));
    let pool = SqlitePoolOptions::new()
        // A request cancelled mid-transaction leaves its connection inside the
        // transaction, holding the write lock; roll back whatever comes back open.
        .after_release(|conn, _| {
            Box::pin(async move {
                use sqlx::TransactionManager;
                use sqlx::sqlite::SqliteTransactionManager as Tm;
                while Tm::get_transaction_depth(conn) > 0 {
                    tracing::warn!("a database connection came back with a transaction open; rolling it back");
                    if Tm::rollback(conn).await.is_err() {
                        return Ok(false);
                    }
                }
                Ok(true)
            })
        })
        .connect_with(options)
        .await?;
    sqlx::migrate!().run(&pool).await?;
    Ok(pool)
}
