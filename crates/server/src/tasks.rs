//! The one scheduler. Every recurring job (health checks, backups, cleanups,
//! and later RSS sync, metadata refresh, retention, subtitles...) is a task
//! here, shown on the Tasks page with its last result, and can be run now or
//! cancelled. Runs are remembered across restarts so a daily job doesn't run
//! again just because the server restarted.

use crate::AppState;
use crate::auth::Owner;
use crate::error::{AppError, AppResult};
use crate::events::EventInput;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, TimeDelta, Utc};
use matinee_core::{Level, TaskInfo, TaskState};
use serde_json::json;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

type TaskFuture = Pin<Box<dyn Future<Output = anyhow::Result<String>> + Send>>;

pub struct TaskDef {
    pub name: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    /// Seconds between runs (0: only when asked).
    pub interval: fn(&AppState) -> u64,
    pub run: fn(AppState) -> TaskFuture,
    /// Record a successful run in the history log (for rare jobs; frequent
    /// ones only log failures and recoveries).
    pub log_success: bool,
}

pub fn defs() -> &'static [TaskDef] {
    &[
        TaskDef {
            name: "health",
            label: "Check health",
            help: "Checks the media drive, free space, the VPN, its proxy and the containers Matinee relies on.",
            interval: |_| 60,
            run: |s| Box::pin(async move { crate::health::run(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "backup",
            label: "Back up",
            help: "Copies Matinee's database (accounts, settings, history) to the backups folder and removes old scheduled copies.",
            interval: |s| s.settings.number("backup.every_hours").max(1) as u64 * 3600,
            run: |s| Box::pin(async move { crate::backup::scheduled(&s).await }),
            log_success: true,
        },
        TaskDef {
            name: "library_import",
            label: "Import the library",
            help: "Reads series, movies and sports from Sonarr, Radarr and Sportarr, and cast, collections and watched state from Jellyfin.",
            interval: |_| 30 * 60,
            run: |s| Box::pin(async move { crate::library::import::run(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "library_scan",
            label: "Scan the library folders",
            help: "Finds video files the other apps don't know about and notices files that went away.",
            interval: |_| 6 * 3600,
            run: |s| Box::pin(async move { crate::library::scan::run(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "speed",
            label: "Download speed",
            help: "Applies the download windows: full speed inside them, slow or paused outside.",
            interval: |_| 60,
            run: |s| Box::pin(async move { crate::downloads::apply_speed(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "space_guard",
            label: "Free-space guard",
            help: "Pauses downloads when the media drive gets nearly full and resumes them when there's room again.",
            interval: |_| 60,
            run: |s| Box::pin(async move { crate::downloads::guard_space(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "indexer_definitions",
            label: "Update indexer definitions",
            help: "Downloads the latest indexer definitions (Prowlarr's files), so sites that change their pages keep working.",
            interval: |_| 24 * 3600,
            run: |s| Box::pin(async move { crate::indexers::sync_definitions(&s).await }),
            log_success: true,
        },
        TaskDef {
            name: "requests",
            label: "Follow up requests",
            help: "Links approved requests to the library as titles arrive (allowing them for the kid who asked) and says when they're ready.",
            interval: |_| 5 * 60,
            run: |s| Box::pin(async move { crate::requests::follow_up(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "acquire_rss",
            label: "Check for new releases",
            help: "Reads every indexer's newest releases and picks the best for each wanted episode or movie (in shadow mode it only writes the pick down).",
            interval: |s| s.settings.number("acquire.rss_minutes").max(0) as u64 * 60,
            run: |s| Box::pin(async move { crate::acquire::sync::rss(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "acquire_search",
            label: "Search for wanted",
            help: "Searches a few missing episodes and movies (then upgrades) each hour.",
            interval: |_| 3600,
            run: |s| Box::pin(async move { crate::acquire::sync::search(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "acquire_queue",
            label: "Follow downloads",
            help: "Follows Matinee's own downloads: imports finished ones into the library, and replaces any that stall or fail with the next best release.",
            interval: |_| 60,
            run: |s| Box::pin(async move { crate::acquire::queue::tick(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "title_refresh",
            label: "Refresh show, movie and sports details",
            help: "Fetches fresh details for the shows and movies Matinee looks after itself: new episodes and seasons, air and release dates, posters. Each title is refreshed about twice a day.",
            interval: |_| 3 * 3600,
            run: |s| {
                Box::pin(async move {
                    let shows = crate::acquire::series::refresh(&s).await?;
                    let movies = crate::acquire::movies::refresh(&s).await?;
                    let sports = crate::acquire::leagues::refresh(&s).await?;
                    Ok(format!("{shows}; {movies}; {sports}"))
                })
            },
            log_success: false,
        },
        TaskDef {
            name: "subtitles",
            label: "Find missing subtitles",
            help: "Looks for subtitles in your languages for every movie and episode that's missing them, saves the best match next to the video, upgrades recent ones and syncs them to the speech (Bazarr's job). Long-missing ones are searched less often.",
            interval: |s| s.settings.number("subtitles.every_hours").max(1) as u64 * 3600,
            run: |s| Box::pin(async move { crate::subtitles::files::run(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "cleanup",
            label: "Clean up watched files",
            help: "Deletes watched files once they and their download are old enough (and a torrent has seeded enough), and frees space when the drive is nearly full. Practice run shows what would go without deleting. Also empties old recycle-bin files.",
            interval: |s| s.settings.number("cleanup.every_minutes").max(5) as u64 * 60,
            run: |s| Box::pin(async move { crate::retention::run(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "discover_warm",
            label: "Keep Discover ready",
            help: "Fetches Discover's lists (trending, popular, coming soon, top rated) ahead of time, so the page opens at once.",
            interval: |_| 20 * 60,
            run: |s| Box::pin(async move { crate::discover::warm(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "stream_cleanup",
            label: "Remove streamed torrents",
            help: "Removes torrents that were only streamed (qBittorrent category \"Matinee streams\") and their files, once nothing has played them for a while (Settings › qBittorrent), so streaming never fills the drive. Also removes Premiumize transfers an Incognito stream started that nobody played within a day.",
            interval: |_| 5 * 60,
            run: |s| Box::pin(async move {
                let private = crate::debrid::sweep_private(&s).await;
                let streams = crate::debrid::sweep_streams(&s).await;
                crate::torrent_stream::sweep(&s).await.map(|m| m + &private + &streams)
            }),
            log_success: false,
        },
        TaskDef {
            name: "acquire_compare",
            label: "Compare with Sonarr and Radarr",
            help: "Reads what Sonarr, Radarr and Sportarr downloaded and sets it next to Matinee's picks (shadow mode).",
            interval: |_| 30 * 60,
            run: |s| Box::pin(async move { crate::acquire::sync::compare(&s).await }),
            log_success: false,
        },
        TaskDef {
            name: "housekeeping",
            label: "Housekeeping",
            help: "Removes old history and expired sign-ins, and tidies the database.",
            interval: |_| 24 * 3600,
            run: |s| Box::pin(async move { housekeeping(&s).await }),
            log_success: false,
        },
    ]
}

fn def(name: &str) -> Option<&'static TaskDef> {
    defs().iter().find(|d| d.name == name)
}

#[derive(Default)]
struct Runtime {
    running: Option<(DateTime<Utc>, tokio::task::AbortHandle)>,
    queued: bool,
    next_run: Option<DateTime<Utc>>,
    last_started: Option<String>,
    last_finished: Option<String>,
    last_result: Option<String>,
    last_message: Option<String>,
    last_duration_ms: Option<i64>,
}

#[derive(Clone, Default)]
pub struct Scheduler {
    tasks: Arc<Mutex<HashMap<&'static str, Runtime>>>,
    wake: Arc<Notify>,
}

impl Scheduler {
    /// Load the last runs and start the loop.
    pub async fn start(state: AppState) -> anyhow::Result<()> {
        let rows: Vec<(String, Option<String>, Option<String>, Option<String>, Option<String>, Option<i64>)> =
            sqlx::query_as("SELECT name, last_started, last_finished, last_result, last_message, last_duration_ms FROM task_runs")
                .fetch_all(&state.db)
                .await?;
        let now = Utc::now();
        {
            let mut tasks = state.scheduler.tasks.lock().unwrap();
            for (i, d) in defs().iter().enumerate() {
                let mut rt = Runtime::default();
                if let Some(row) = rows.iter().find(|r| r.0 == d.name) {
                    rt.last_started = row.1.clone();
                    rt.last_finished = row.2.clone();
                    rt.last_result = row.3.clone();
                    rt.last_message = row.4.clone();
                    rt.last_duration_ms = row.5;
                }
                let interval = (d.interval)(&state);
                // Due ones start a few seconds apart rather than all at once
                // (the drive scan last, once the import has had its turn).
                let delay = if d.name == "library_scan" { 120 } else { 5 + 3 * i as i64 };
                let soon = now + TimeDelta::seconds(delay);
                rt.next_run = (interval > 0).then(|| {
                    let last = rt.last_finished.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok());
                    match last {
                        Some(t) => (t.with_timezone(&Utc) + TimeDelta::seconds(interval as i64)).max(soon),
                        None => soon,
                    }
                });
                tasks.insert(d.name, rt);
            }
        }
        // Scratch servers on a copy of the live database (client tests):
        // nothing scheduled, so no clean-up, grabs or imports touch the real
        // drive. Tasks still run when asked.
        if std::env::var_os("MATINEE_NO_TASKS").is_some() {
            tracing::warn!("MATINEE_NO_TASKS: the scheduler is off");
            return Ok(());
        }
        tokio::spawn(async move { state.scheduler.clone().run_loop(state).await });
        Ok(())
    }

    async fn run_loop(self, state: AppState) {
        loop {
            let now = Utc::now();
            let due: Vec<&'static TaskDef> = {
                let tasks = self.tasks.lock().unwrap();
                defs()
                    .iter()
                    .filter(|d| {
                        tasks.get(d.name).is_some_and(|rt| {
                            rt.running.is_none() && (rt.queued || rt.next_run.is_some_and(|t| t <= now))
                        })
                    })
                    .collect()
            };
            for d in due {
                self.spawn(d, state.clone());
            }
            let sleep = {
                let tasks = self.tasks.lock().unwrap();
                tasks
                    .values()
                    .filter(|rt| rt.running.is_none())
                    .filter_map(|rt| rt.next_run)
                    .min()
                    .map(|t| (t - Utc::now()).to_std().unwrap_or_default())
                    .unwrap_or(std::time::Duration::from_secs(60))
                    .min(std::time::Duration::from_secs(60))
            };
            tokio::select! {
                _ = tokio::time::sleep(sleep) => {}
                _ = self.wake.notified() => {}
            }
        }
    }

    fn spawn(&self, d: &'static TaskDef, state: AppState) {
        let started = Utc::now();
        let scheduler = self.clone();
        let fut = (d.run)(state.clone());
        let handle = tokio::spawn(async move {
            let result = fut.await;
            scheduler.finish(&state, d, started, match result {
                Ok(msg) => ("ok", msg),
                Err(e) => ("failed", format!("{e:#}")),
            })
            .await;
        });
        let mut tasks = self.tasks.lock().unwrap();
        let rt = tasks.entry(d.name).or_default();
        rt.queued = false;
        rt.last_started = Some(started.to_rfc3339());
        rt.running = Some((started, handle.abort_handle()));
    }

    async fn finish(&self, state: &AppState, d: &'static TaskDef, started: DateTime<Utc>, (result, message): (&str, String)) {
        let finished = Utc::now();
        let duration = (finished - started).num_milliseconds();
        let previous = {
            let mut tasks = self.tasks.lock().unwrap();
            let rt = tasks.entry(d.name).or_default();
            // A cancelled run was already recorded; its late finish changes nothing.
            if rt.running.as_ref().is_none_or(|(s, _)| *s != started) {
                return;
            }
            let previous = rt.last_result.clone();
            rt.running = None;
            rt.last_finished = Some(finished.to_rfc3339());
            rt.last_result = Some(result.into());
            rt.last_message = Some(message.clone());
            rt.last_duration_ms = Some(duration);
            let interval = (d.interval)(state);
            rt.next_run = (interval > 0).then(|| finished + TimeDelta::seconds(interval as i64));
            previous
        };
        self.save(state, d.name).await;
        let event = match (result, previous.as_deref()) {
            ("failed", _) => Some(EventInput::new("task.failed", Level::Warning, "tasks", format!("{} failed: {message}", d.label))),
            ("ok", Some("failed")) => Some(EventInput::new("task.recovered", Level::Info, "tasks", format!("{} works again", d.label))),
            ("ok", _) if d.log_success => Some(EventInput::new("task.finished", Level::Info, "tasks", format!("{}: {message}", d.label))),
            _ => None,
        };
        if let Some(e) = event {
            state.events.emit(e.data(json!({ "task": d.name, "duration_ms": duration }))).await;
        }
        self.wake.notify_one();
    }

    async fn save(&self, state: &AppState, name: &str) {
        let row = {
            let tasks = self.tasks.lock().unwrap();
            let Some(rt) = tasks.get(name) else { return };
            (rt.last_started.clone(), rt.last_finished.clone(), rt.last_result.clone(), rt.last_message.clone(), rt.last_duration_ms)
        };
        let saved = sqlx::query(
            "INSERT INTO task_runs (name, last_started, last_finished, last_result, last_message, last_duration_ms)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (name) DO UPDATE SET last_started = excluded.last_started, last_finished = excluded.last_finished,
               last_result = excluded.last_result, last_message = excluded.last_message, last_duration_ms = excluded.last_duration_ms",
        )
        .bind(name)
        .bind(row.0)
        .bind(row.1)
        .bind(row.2)
        .bind(row.3)
        .bind(row.4)
        .execute(&state.db)
        .await;
        if let Err(e) = saved {
            tracing::error!("couldn't save the {name} task's result: {e}");
        }
    }

    /// Run a task as soon as possible (no-op if it's already running).
    pub fn run_now(&self, name: &str) -> bool {
        let mut tasks = self.tasks.lock().unwrap();
        let Some(rt) = tasks.get_mut(name) else { return false };
        if rt.running.is_none() {
            rt.queued = true;
            self.wake.notify_one();
        }
        true
    }

    /// The schedule changed (e.g. the backup interval setting): recompute when each runs next.
    pub fn reschedule(&self, state: &AppState) {
        let mut tasks = self.tasks.lock().unwrap();
        for d in defs() {
            if let Some(rt) = tasks.get_mut(d.name) {
                let interval = (d.interval)(state);
                let base = rt.last_finished.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok());
                rt.next_run = (interval > 0).then(|| match base {
                    Some(t) => t.with_timezone(&Utc) + TimeDelta::seconds(interval as i64),
                    None => Utc::now(),
                });
            }
        }
        self.wake.notify_one();
    }

    async fn cancel(&self, state: &AppState, name: &str) -> bool {
        let cancelled = {
            let mut tasks = self.tasks.lock().unwrap();
            let Some(rt) = tasks.get_mut(name) else { return false };
            match rt.running.take() {
                Some((started, handle)) => {
                    handle.abort();
                    let now = Utc::now();
                    rt.last_finished = Some(now.to_rfc3339());
                    rt.last_result = Some("cancelled".into());
                    rt.last_message = Some("Cancelled".into());
                    rt.last_duration_ms = Some((now - started).num_milliseconds());
                    let interval = def(name).map(|d| (d.interval)(state)).unwrap_or(0);
                    rt.next_run = (interval > 0).then(|| now + TimeDelta::seconds(interval as i64));
                    true
                }
                None => false,
            }
        };
        if cancelled {
            self.save(state, name).await;
        }
        cancelled
    }

    pub fn list(&self, state: &AppState) -> Vec<TaskInfo> {
        let tasks = self.tasks.lock().unwrap();
        defs()
            .iter()
            .map(|d| {
                let rt = tasks.get(d.name);
                TaskInfo {
                    name: d.name.into(),
                    label: d.label.into(),
                    help: d.help.into(),
                    interval_secs: (d.interval)(state),
                    state: match rt {
                        Some(rt) if rt.running.is_some() => TaskState::Running,
                        Some(rt) if rt.queued => TaskState::Queued,
                        _ => TaskState::Idle,
                    },
                    started_at: rt.and_then(|rt| rt.running.as_ref().map(|(s, _)| s.to_rfc3339())),
                    last_finished_at: rt.and_then(|rt| rt.last_finished.clone()),
                    last_result: rt.and_then(|rt| rt.last_result.clone()),
                    last_message: rt.and_then(|rt| rt.last_message.clone()),
                    last_duration_ms: rt.and_then(|rt| rt.last_duration_ms),
                    next_run_at: rt.and_then(|rt| rt.next_run.map(|t| t.to_rfc3339())),
                }
            })
            .collect()
    }

    /// The last result of each task (for the health check).
    pub fn failures(&self) -> Vec<(&'static str, String)> {
        let tasks = self.tasks.lock().unwrap();
        defs()
            .iter()
            .filter_map(|d| {
                let rt = tasks.get(d.name)?;
                (rt.last_result.as_deref() == Some("failed"))
                    .then(|| (d.label, rt.last_message.clone().unwrap_or_default()))
            })
            .collect()
    }
}

async fn housekeeping(state: &AppState) -> anyhow::Result<String> {
    let events = state.events.prune(state.settings.number("history.keep_days")).await?;
    let sessions = sqlx::query("DELETE FROM sessions WHERE expires_at < ?")
        .bind(Utc::now().to_rfc3339())
        .execute(&state.db)
        .await?
        .rows_affected();
    // Subtitles pulled from streamed (debrid) files, unused for a week; and the indexer query log.
    let mut subs = 0;
    if let Ok(dir) = std::fs::read_dir(state.config.data_dir.join("subtitles")) {
        for e in dir.flatten() {
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > 7 * 86400);
            if old && e.file_name().to_string_lossy().starts_with("remote-") && std::fs::remove_dir_all(e.path()).is_ok() {
                subs += 1;
            }
        }
    }
    sqlx::query("DELETE FROM indexer_queries WHERE at < ?").bind((Utc::now() - chrono::TimeDelta::days(30)).to_rfc3339()).execute(&state.db).await?;
    sqlx::query("PRAGMA optimize").execute(&state.db).await?;
    Ok(format!("Removed {events} old history entries, {sessions} expired sign-ins and {subs} old stream subtitles"))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/tasks", get(list))
        .route("/api/tasks/{name}/run", post(run))
        .route("/api/tasks/{name}/cancel", post(cancel))
}

async fn list(State(state): State<AppState>, _owner: Owner) -> Json<Vec<TaskInfo>> {
    Json(state.scheduler.list(&state))
}

async fn run(State(state): State<AppState>, Owner(owner): Owner, Path(name): Path<String>) -> AppResult<StatusCode> {
    let d = def(&name).ok_or(AppError::NotFound)?;
    state.scheduler.run_now(d.name);
    tracing::info!(user = owner.id, "{} started by hand", d.label);
    Ok(StatusCode::ACCEPTED)
}

async fn cancel(State(state): State<AppState>, Owner(owner): Owner, Path(name): Path<String>) -> AppResult<StatusCode> {
    let d = def(&name).ok_or(AppError::NotFound)?;
    if state.scheduler.cancel(&state, d.name).await {
        state
            .events
            .emit(EventInput::new("task.cancelled", Level::Info, "tasks", format!("{} cancelled", d.label)).by(owner.id))
            .await;
    }
    Ok(StatusCode::NO_CONTENT)
}
