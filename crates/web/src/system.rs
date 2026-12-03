//! The owner's System section: status, people, tasks, history, logs, backups,
//! settings and tags, kept current by the server's live event feed.

use crate::api::{self, ApiError};
use crate::{Accounts, Ctx, Stage, ctx, when};
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;
use std::cell::Cell;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

thread_local! {
    static LIVE_OPEN: Cell<bool> = const { Cell::new(false) };
}

/// Open the live event feed (once), and reopen it if it drops while an owner
/// is signed in.
pub(crate) fn connect_live(ctx: Ctx) {
    if LIVE_OPEN.with(|o| o.replace(true)) {
        return;
    }
    let Some(window) = web_sys::window() else { return };
    let location = window.location();
    let scheme = if location.protocol().unwrap_or_default() == "https:" { "wss" } else { "ws" };
    let url = format!("{scheme}://{}/api/events", location.host().unwrap_or_default());
    let Ok(ws) = web_sys::WebSocket::new(&url) else {
        LIVE_OPEN.with(|o| o.set(false));
        return;
    };
    let on_message = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |e: web_sys::MessageEvent| {
        let Some(text) = e.data().as_string() else { return };
        if let Ok(event) = serde_json::from_str::<Event>(&text) {
            ctx.live.set(Some(event));
        } else if text.contains("lagged") {
            // Missed some: a made-up event that makes every page reload.
            ctx.live.set(Some(Event {
                id: 0,
                at: String::new(),
                kind: "lagged".into(),
                level: Level::Info,
                source: String::new(),
                message: String::new(),
                user_id: None,
                user_name: None,
                data: serde_json::Value::Null,
            }));
        }
    });
    ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    on_message.forget();
    let on_close = Closure::<dyn FnMut(web_sys::CloseEvent)>::new(move |_| {
        LIVE_OPEN.with(|o| o.set(false));
        set_timeout(
            move || {
                let owner = ctx.me.with_untracked(|m| m.as_ref().is_some_and(|m| m.role == Role::Owner));
                if ctx.stage.get_untracked() == Stage::SignedIn && owner {
                    connect_live(ctx);
                }
            },
            std::time::Duration::from_secs(3),
        );
    });
    ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    on_close.forget();
}

/// Whether the newest live event concerns this page (by kind prefix).
pub(crate) fn live_hit(ctx: Ctx, prefixes: &'static [&'static str]) -> Memo<u64> {
    let counter = RwSignal::new(0u64);
    Effect::new(move |_| {
        if let Some(e) = ctx.live.get()
            && (e.kind == "lagged" || prefixes.iter().any(|p| e.kind.starts_with(p)))
        {
            counter.update(|c| *c += 1);
        }
    });
    Memo::new(move |_| counter.get())
}

fn bytes(n: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1000.0 && i < units.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 { format!("{n} B") } else { format!("{v:.1} {}", units[i]) }
}

fn every(secs: u64) -> String {
    match secs {
        0 => "Only when started".into(),
        s if s % 86400 == 0 => plural(s / 86400, "day"),
        s if s % 3600 == 0 => plural(s / 3600, "hour"),
        s if s % 60 == 0 => plural(s / 60, "minute"),
        s => plural(s, "second"),
    }
}

fn plural(n: u64, unit: &str) -> String {
    if n == 1 { format!("Every {unit}") } else { format!("Every {n} {unit}s") }
}

fn duration(ms: i64) -> String {
    if ms < 1000 { format!("{ms} ms") } else if ms < 60_000 { format!("{:.1} s", ms as f64 / 1000.0) } else { format!("{} min {} s", ms / 60_000, (ms % 60_000) / 1000) }
}

fn level_class(level: Level) -> &'static str {
    match level {
        Level::Info => "dot ok",
        Level::Warning => "dot warn",
        Level::Error => "dot bad",
    }
}

fn confirm(message: &str) -> bool {
    web_sys::window().and_then(|w| w.confirm_with_message(message).ok()).unwrap_or(false)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Status,
    People,
    Indexers,
    Quality,
    Tasks,
    Cleanup,
    History,
    Logs,
    Backups,
    Settings,
    Tags,
}

impl Tab {
    const ALL: [Tab; 11] = [Tab::Status, Tab::People, Tab::Indexers, Tab::Quality, Tab::Tasks, Tab::Cleanup, Tab::History, Tab::Logs, Tab::Backups, Tab::Settings, Tab::Tags];

    fn label(self) -> &'static str {
        match self {
            Tab::Status => "Status",
            Tab::People => "People",
            Tab::Indexers => "Indexers",
            Tab::Quality => "Quality",
            Tab::Tasks => "Tasks",
            Tab::Cleanup => "Clean-up",
            Tab::History => "History",
            Tab::Logs => "Logs",
            Tab::Backups => "Backups",
            Tab::Settings => "Settings",
            Tab::Tags => "Tags",
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Tab::Status => "Is everything working: drives, VPN, containers, backups",
            Tab::People => "Family accounts, roles, passwords and PINs",
            Tab::Indexers => "The sites Matinee searches for releases",
            Tab::Quality => "Which releases are wanted and which win: profiles, custom formats, sizes, release rules",
            Tab::Tasks => "Jobs Matinee runs on a schedule; run or cancel them",
            Tab::Cleanup => "Which watched files get deleted, why others stay, free space and the recycle bin",
            Tab::History => "Everything that happened, newest first",
            Tab::Logs => "The server's own log, for tracking down problems",
            Tab::Backups => "Copies of Matinee's database; download, upload or restore",
            Tab::Settings => "Every option, with what it does",
            Tab::Tags => "Labels used across Matinee",
        }
    }
}

#[component]
pub(crate) fn System() -> impl IntoView {
    let tab = RwSignal::new(Tab::Status);
    view! {
        <h1>"System"</h1>
        <div class="tabs" role="tablist">
            {Tab::ALL.into_iter().map(|t| view! {
                <button role="tab" title=t.tip() class:active=move || tab.get() == t
                    aria-selected=move || (tab.get() == t).to_string()
                    on:click=move |_| tab.set(t)>{t.label()}</button>
            }).collect_view()}
        </div>
        {move || match tab.get() {
            Tab::Status => view! { <StatusTab/> }.into_any(),
            Tab::People => view! { <Accounts/> }.into_any(),
            Tab::Indexers => view! { <crate::indexers::IndexersTab/> }.into_any(),
            Tab::Quality => view! { <crate::quality::QualityTab/> }.into_any(),
            Tab::Tasks => view! { <TasksTab/> }.into_any(),
            Tab::Cleanup => view! { <crate::cleanup::CleanupTab/> }.into_any(),
            Tab::History => view! { <HistoryTab/> }.into_any(),
            Tab::Logs => view! { <LogsTab/> }.into_any(),
            Tab::Backups => view! { <BackupsTab/> }.into_any(),
            Tab::Settings => view! { <SettingsTab only=None/> }.into_any(),
            Tab::Tags => view! { <TagsTab/> }.into_any(),
        }}
    }
}

#[component]
fn StatusTab() -> impl IntoView {
    let ctx = ctx();
    let report = RwSignal::new(None::<HealthReport>);
    let load = move || {
        spawn_local(async move {
            match api::health().await {
                Ok(r) => report.set(Some(r)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    let hits = live_hit(ctx, &["health.", "task.", "backup."]);
    Effect::new(move |_| {
        hits.get();
        load();
    });
    // Disk space and container states change without a level change: refresh each minute.
    let timer = set_interval_with_handle(load, std::time::Duration::from_secs(60)).ok();
    on_cleanup(move || {
        if let Some(t) = timer {
            t.clear();
        }
    });
    let check_now = move |_| {
        spawn_local(async move {
            if let Err(e) = api::run_task("health").await {
                ctx.fail(e);
                return;
            }
            set_timeout(load, std::time::Duration::from_secs(3));
        })
    };
    view! {
        {move || report.get().map(|r| {
            let problems = r.checks.iter().filter(|c| c.level > Level::Info).count();
            let (cls, text) = match r.level {
                Level::Info => ("banner ok", "Everything is working".to_owned()),
                Level::Warning => ("banner warn", format!("{problems} thing{} to look at", if problems == 1 { "" } else { "s" })),
                Level::Error => ("banner bad", format!("{problems} problem{}", if problems == 1 { "" } else { "s" })),
            };
            view! {
                <div class=cls>
                    <span>{text}</span>
                    <button class="ghost" title="Run every check again now" on:click=check_now>"Check now"</button>
                </div>
                <div class="status-grid">
                    <div class="card">
                        <h3>"Checks"</h3>
                        <ul class="list checks">
                            {r.checks.iter().map(|c| view! {
                                <li title=format!("Since {}; checked {}", when(&c.since), when(&c.checked_at))>
                                    <span class=level_class(c.level)></span>
                                    <div class="grow">
                                        <div class="check-label">{c.label.clone()}</div>
                                        <div class="muted small">{c.message.clone()}</div>
                                    </div>
                                </li>
                            }).collect_view()}
                        </ul>
                    </div>
                    <div>
                        {r.vpn.clone().map(|v| view! {
                            <div class="card">
                                <h3>"VPN"</h3>
                                <dl class="facts">
                                    <dt>"State"</dt><dd>{v.state.clone()}</dd>
                                    <dt>"Region"</dt><dd>{v.region.clone().unwrap_or_default()}</dd>
                                    <dt>"Server"</dt><dd>{v.server.clone().unwrap_or_else(|| "—".into())}</dd>
                                    <dt>"Forwarded port"</dt><dd>{v.port.map(|p| p.to_string()).unwrap_or_else(|| "—".into())}</dd>
                                    <dt>"Internet sees"</dt><dd>{v.exit_ip.clone().unwrap_or_else(|| "—".into())}</dd>
                                    <dt>"Kill switch"</dt><dd>{v.kill_switch_verified_at.as_deref().map(|t| format!("Checked {}", when(t))).unwrap_or_else(|| "Not confirmed".into())}</dd>
                                </dl>
                            </div>
                        })}
                        <div class="card">
                            <h3>"Space"</h3>
                            {r.disks.iter().map(|d| {
                                let used = d.total_bytes.saturating_sub(d.free_bytes);
                                let pct = if d.total_bytes > 0 { used as f64 * 100.0 / d.total_bytes as f64 } else { 0.0 };
                                let fill_cls = if pct > 90.0 { "meter-fill high" } else { "meter-fill" };
                                view! {
                                    <div class="disk" title=d.path.clone()>
                                        <div class="disk-row"><span>{d.label.clone()}</span>
                                            <span class="muted small">{format!("{} free of {}", bytes(d.free_bytes), bytes(d.total_bytes))}</span></div>
                                        <div class="meter"><div class=fill_cls style=format!("width: {pct:.1}%")></div></div>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                        {(!r.containers.is_empty()).then(|| view! {
                            <div class="card">
                                <h3>"Containers"</h3>
                                <ul class="list">
                                    {r.containers.iter().map(|c| {
                                        let healthy = c.state == "running" && !c.status.contains("unhealthy");
                                        view! {
                                            <li><span class=if healthy { "dot ok" } else { "dot bad" }></span>
                                                <span class="grow">{c.name.clone()}</span>
                                                <span class="muted small">{c.status.clone()}</span></li>
                                        }
                                    }).collect_view()}
                                </ul>
                            </div>
                        })}
                    </div>
                </div>
            }
        })}
    }
}

#[component]
fn TasksTab() -> impl IntoView {
    let ctx = ctx();
    let tasks = RwSignal::new(None::<Vec<TaskInfo>>);
    let load = move || {
        spawn_local(async move {
            match api::tasks().await {
                Ok(t) => tasks.set(Some(t)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    let hits = live_hit(ctx, &["task.", "backup."]);
    Effect::new(move |_| {
        hits.get();
        load();
    });
    // While something runs, follow it (most tasks only report failures).
    let timer = set_interval_with_handle(
        move || {
            if tasks.with_untracked(|t| t.as_ref().is_some_and(|t| t.iter().any(|t| t.state != TaskState::Idle))) {
                load();
            }
        },
        std::time::Duration::from_secs(2),
    )
    .ok();
    on_cleanup(move || {
        if let Some(t) = timer {
            t.clear();
        }
    });
    let act = move |name: String, cancel: bool| {
        spawn_local(async move {
            let r = if cancel { api::cancel_task(&name).await } else { api::run_task(&name).await };
            match r {
                Ok(()) => set_timeout(load, std::time::Duration::from_millis(300)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    view! {
        <div class="card">
            <ul class="list tasks">
                {move || tasks.get().map(|list| list.into_iter().map(|t| {
                    let name = t.name.clone();
                    let running = t.state != TaskState::Idle;
                    let result_cls = match t.last_result.as_deref() {
                        Some("ok") => "dot ok",
                        Some("failed") => "dot bad",
                        Some(_) => "dot warn",
                        None => "dot",
                    };
                    view! {
                        <li>
                            <span class=result_cls></span>
                            <div class="grow">
                                <div class="check-label" title=t.help.clone()>{t.label.clone()}
                                    <span class="muted small">{format!(" · {}", every(t.interval_secs))}</span></div>
                                <div class="muted small">
                                    {if running {
                                        format!("Running since {}", t.started_at.as_deref().map(when).unwrap_or_default())
                                    } else {
                                        match (&t.last_finished_at, &t.last_message) {
                                            (Some(at), Some(msg)) => format!("{}: {msg}{}", when(at), t.last_duration_ms.map(|d| format!(" ({})", duration(d))).unwrap_or_default()),
                                            _ => "Hasn't run yet".into(),
                                        }
                                    }}
                                </div>
                                {(!running).then(|| t.next_run_at.as_deref().map(|n| view! { <div class="muted small">{format!("Next: {}", when(n))}</div> })).flatten()}
                            </div>
                            {if running {
                                view! { <button title="Stop it now" on:click=move |_| act(name.clone(), true)>"Cancel"</button> }.into_any()
                            } else {
                                view! { <button title="Run it now instead of waiting" on:click=move |_| act(name.clone(), false)>"Run now"</button> }.into_any()
                            }}
                        </li>
                    }
                }).collect_view())}
            </ul>
        </div>
    }
}

const KIND_FILTERS: [(&str, &str); 7] = [
    ("", "Everything"),
    ("user.", "Sign-ins and accounts"),
    ("health.", "Health"),
    ("task.", "Tasks"),
    ("backup.", "Backups"),
    ("settings.", "Settings"),
    ("tag.", "Tags"),
];

#[component]
fn HistoryTab() -> impl IntoView {
    let ctx = ctx();
    let events = RwSignal::new(Vec::<Event>::new());
    let more = RwSignal::new(false);
    let level = RwSignal::new("info".to_owned());
    let kind = RwSignal::new(String::new());
    let query = RwSignal::new(String::new());
    let load = move |append: bool| {
        let before = if append { events.with_untracked(|e| e.last().map(|e| e.id)) } else { None };
        spawn_local(async move {
            match api::history(before, &level.get_untracked(), &kind.get_untracked(), &query.get_untracked()).await {
                Ok(page) => {
                    more.set(page.more);
                    if append {
                        events.update(|e| e.extend(page.events));
                    } else {
                        events.set(page.events);
                    }
                }
                Err(e) => ctx.fail(e),
            }
        })
    };
    Effect::new(move |_| {
        level.track();
        kind.track();
        load(false);
    });
    // New events appear at the top as they happen, if they match the filters.
    Effect::new(move |_| {
        let Some(e) = ctx.live.get() else { return };
        if e.kind == "lagged" {
            load(false);
            return;
        }
        let min = Level::parse(&level.get_untracked()).unwrap_or(Level::Info);
        let q = query.get_untracked().to_lowercase();
        if e.id > 0 && e.level >= min && e.kind.starts_with(&kind.get_untracked()) && (q.is_empty() || e.message.to_lowercase().contains(&q)) {
            events.update(|list| {
                if !list.iter().any(|x| x.id == e.id) {
                    list.insert(0, e);
                }
            });
        }
    });
    view! {
        <div class="filters">
            <select aria-label="What" on:change=move |ev| kind.set(event_target_value(&ev))>
                {KIND_FILTERS.iter().map(|(k, label)| view! { <option value=*k>{*label}</option> }).collect_view()}
            </select>
            <select aria-label="Level" on:change=move |ev| level.set(event_target_value(&ev))>
                <option value="info">"All levels"</option>
                <option value="warning">"Warnings and errors"</option>
                <option value="error">"Errors only"</option>
            </select>
            <form class="grow" on:submit=move |ev| { ev.prevent_default(); load(false); }>
                <input type="search" placeholder="Search…" aria-label="Search history"
                    prop:value=move || query.get() on:input=move |ev| query.set(event_target_value(&ev))/>
            </form>
        </div>
        <div class="card">
            <ul class="list history">
                {move || {
                    let list = events.get();
                    if list.is_empty() {
                        return view! { <li class="muted">"Nothing yet."</li> }.into_any();
                    }
                    list.into_iter().map(|e| view! {
                        <li>
                            <span class=level_class(e.level)></span>
                            <div class="grow">
                                <div>{e.message.clone()}</div>
                                <div class="muted small">
                                    {when(&e.at)}
                                    {e.user_name.clone().map(|n| format!(" · {n}"))}
                                    {format!(" · {}", e.source)}
                                </div>
                            </div>
                        </li>
                    }).collect_view().into_any()
                }}
            </ul>
            {move || more.get().then(|| view! {
                <div class="row center-row"><button on:click=move |_| load(true)>"Show older"</button></div>
            })}
        </div>
    }
}

#[component]
fn LogsTab() -> impl IntoView {
    let ctx = ctx();
    let lines = RwSignal::new(Vec::<LogLine>::new());
    let level = RwSignal::new("info".to_owned());
    let query = RwSignal::new(String::new());
    let load = move || {
        spawn_local(async move {
            match api::logs(&level.get_untracked(), &query.get_untracked()).await {
                Ok(l) => lines.set(l),
                Err(e) => ctx.fail(e),
            }
        })
    };
    Effect::new(move |_| {
        level.track();
        load();
    });
    view! {
        <div class="filters">
            <select aria-label="Level" on:change=move |ev| level.set(event_target_value(&ev))>
                <option value="info">"Normal and up"</option>
                <option value="warn">"Problems only"</option>
                <option value="error">"Errors only"</option>
                <option value="debug">"Detailed"</option>
            </select>
            <form class="grow" on:submit=move |ev| { ev.prevent_default(); load(); }>
                <input type="search" placeholder="Search…" aria-label="Search the log"
                    prop:value=move || query.get() on:input=move |ev| query.set(event_target_value(&ev))/>
            </form>
            <button title="Load the newest lines" on:click=move |_| load()>"Refresh"</button>
        </div>
        <p class="hint">"The newest 5,000 lines since the server started. Set how much it writes under Settings › Logs."</p>
        <div class="card log">
            {move || lines.get().into_iter().map(|l| {
                let cls = format!("log-line {}", l.level.to_lowercase());
                view! {
                    <div class=cls>
                        <span class="log-time">{when(&l.at)}</span>
                        <span class="log-level">{l.level.clone()}</span>
                        <span class="log-msg">{l.message.clone()}</span>
                    </div>
                }
            }).collect_view()}
        </div>
    }
}

#[component]
fn BackupsTab() -> impl IntoView {
    let ctx = ctx();
    let list = RwSignal::new(None::<Vec<BackupFile>>);
    let busy = RwSignal::new(false);
    let load = move || {
        spawn_local(async move {
            match api::backups().await {
                Ok(b) => list.set(Some(b)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    let hits = live_hit(ctx, &["backup.", "task.finished"]);
    Effect::new(move |_| {
        hits.get();
        load();
    });
    let backup_now = move |_| {
        busy.set(true);
        spawn_local(async move {
            match api::backup_now().await {
                Ok(b) => ctx.say(format!("Saved {}.", b.name), true),
                Err(e) => ctx.fail(e),
            }
            busy.set(false);
            load();
        })
    };
    let upload = move |ev: leptos::ev::Event| {
        let input: web_sys::HtmlInputElement = event_target(&ev);
        let Some(file) = input.files().and_then(|f| f.get(0)) else { return };
        input.set_value("");
        busy.set(true);
        spawn_local(async move {
            match api::upload_backup(file).await {
                Ok(b) => ctx.say(format!("Uploaded as {}.", b.name), true),
                Err(e) => ctx.fail(e),
            }
            busy.set(false);
            load();
        })
    };
    view! {
        <div class="row wrap">
            <button class="primary" disabled=move || busy.get() title="Copy the database now" on:click=backup_now>"Back up now"</button>
            <label class="button-like" title="Add a backup file made by this or another Matinee">
                "Upload a backup…"
                <input type="file" accept=".db" class="visually-hidden" on:change=upload/>
            </label>
        </div>
        <p class="hint">"Backups hold accounts, settings and history; never media files. They include password hashes, so keep downloaded copies private."</p>
        <div class="card">
            <ul class="list">
                {move || list.get().map(|items| {
                    if items.is_empty() {
                        return view! { <li class="muted">"No backups yet."</li> }.into_any();
                    }
                    items.into_iter().map(|b| {
                        let name = b.name.clone();
                        let name2 = b.name.clone();
                        view! {
                            <li>
                                <div class="grow">
                                    <div>{when(&b.created_at)} <span class="pill">{b.kind.clone()}</span></div>
                                    <div class="muted small">{format!("{} · {}", b.name, bytes(b.size_bytes))}</div>
                                </div>
                                <a class="button-like ghost" href=format!("/api/backups/{}", b.name) download=b.name.clone() title="Save a copy">"Download"</a>
                                <button class="ghost" title="Go back to this backup; Matinee restarts" on:click=move |_| {
                                    let name = name.clone();
                                    if confirm(&format!("Restore {name}?\n\nEverything changed since then (accounts, settings, history) goes back to how it was. The current database is kept as a before-restore backup. Matinee restarts.")) {
                                        spawn_local(async move {
                                            match api::restore_backup(&name).await {
                                                Ok(()) => {
                                                    ctx.say("Restoring; Matinee restarts and this page reloads.", true);
                                                    set_timeout(|| { if let Some(w) = web_sys::window() { let _ = w.location().reload(); } }, std::time::Duration::from_secs(6));
                                                }
                                                Err(e) => ctx.fail(e),
                                            }
                                        });
                                    }
                                }>"Restore"</button>
                                <button class="ghost danger" title="Delete this backup" on:click=move |_| {
                                    let name = name2.clone();
                                    if confirm(&format!("Delete {name}? This can't be undone.")) {
                                        spawn_local(async move {
                                            match api::delete_backup(&name).await {
                                                Ok(()) => load(),
                                                Err(e) => ctx.fail(e),
                                            }
                                        });
                                    }
                                }>"Delete"</button>
                            </li>
                        }
                    }).collect_view().into_any()
                })}
            </ul>
        </div>
    }
}

/// Settings grouped in plain words: (id, title, what it covers, server sections).
const GROUPS: &[(&str, &str, &str, &[&str])] = &[
    ("general", "General", "The server's name and address, and notifications on your phone", &["General", "Notifications"]),
    ("getting", "Getting new things", "How Matinee looks for and grabs what you add: how often, which sites, where details come from", &["Acquisition", "Indexers", "Metadata"]),
    ("downloads", "Downloads", "Premiumize, qBittorrent, when downloads run and how fast", &["Downloads", "Premiumize", "qBittorrent"]),
    ("streams", "Streaming", "How big and how sharp the streams you're offered are, on a phone and on a computer", &["Streams"]),
    ("naming", "File names", "Where things go on the drive and how files and folders are named", &["Naming"]),
    ("subtitles", "Subtitles", "Which languages, finding them, and syncing them to the speech", &["Subtitles"]),
    ("cleanup", "Clean-up", "When watched files are deleted, and what happens when the drive fills up", &["Clean-up"]),
    ("requests", "Requests & Discover", "What family members can ask for, and what Discover shows", &["Requests", "Discover"]),
    ("library", "Library", "Where the library is and what Matinee reads into it", &["Library", "Library import"]),
    ("maintenance", "Maintenance", "Backups, history, logs, health checks and the VPN", &["Backups", "History", "Logs", "Health", "VPN"]),
];

/// Settings for apps that are switched off now (kept for switching back).
fn retired_setting(key: &str) -> bool {
    key.starts_with("library.sonarr_") || key.starts_with("library.radarr_") || key.starts_with("library.sportarr_")
        || matches!(key, "library.jellyfin_url" | "library.jellyfin_username" | "library.jellyfin_password" | "requests.seerr_dir")
        || key.starts_with("requests.radarr_") || key.starts_with("requests.sonarr_")
        || key.ends_with("_mode") && key.starts_with("acquire.")
}

/// Plumbing most people never touch: addresses, folders, logins, tuning.
fn advanced_setting(key: &str) -> bool {
    retired_setting(key)
        || key.starts_with("vpn.") || key.starts_with("metadata.") || key.starts_with("indexers.")
        || matches!(
            key,
            "health.docker_url" | "health.containers" | "health.media_path" | "qbit.url" | "qbit.username" | "qbit.password"
                | "notify.ntfy_reply_url" | "cleanup.legacy_dir" | "cleanup.categories_movies" | "cleanup.categories_shows"
                | "cleanup.categories_sports" | "downloads.debrid_dir" | "downloads.debrid_retries" | "downloads.debrid_lifetime_hours"
                | "downloads.debrid_cleanup_minutes" | "downloads.debrid_parallel" | "subtitles.whisper_model" | "subtitles.addons"
                | "subtitles.searches_per_pass" | "logs.level" | "library.path_map" | "library.stremio_storage" | "library.jellyfin_db" | "library.jellyfin_metadata"
                | "acquire.searches_per_hour"
        )
}

#[component]
pub(crate) fn SettingsTab(
    /// Only this section (the Clean-up tab shows its own settings).
    only: Option<&'static str>,
) -> impl IntoView {
    let ctx = ctx();
    let settings = RwSignal::new(None::<Vec<Setting>>);
    // Edits not yet saved: key → new value.
    let edits = RwSignal::new(SettingsUpdate::new());
    let group = RwSignal::new("general");
    let query = RwSignal::new(String::new());
    let advanced = RwSignal::new(false);
    spawn_local(async move {
        match api::settings().await {
            Ok(s) => settings.set(Some(s)),
            Err(e) => ctx.fail(e),
        }
    });
    let save = move |_| {
        let update = edits.get_untracked();
        spawn_local(async move {
            match api::update_settings(&update).await {
                Ok(s) => {
                    settings.set(Some(s));
                    edits.set(SettingsUpdate::new());
                    ctx.say("Saved.", true);
                }
                Err(e) => ctx.fail(e),
            }
        })
    };
    let group_of = |section: &str| GROUPS.iter().find(|g| g.3.contains(&section)).map(|g| g.0).unwrap_or("general");
    // The settings cards for these settings, by section.
    let cards = move |items: Vec<Setting>| {
        let mut sections: Vec<String> = Vec::new();
        for s in &items {
            if !sections.contains(&s.section) {
                sections.push(s.section.clone());
            }
        }
        sections
            .into_iter()
            .map(|section| {
                let these: Vec<Setting> = items.iter().filter(|s| s.section == section).cloned().collect();
                view! {
                    <div class="card settings-card">
                        <h3>{section}</h3>
                        {these.into_iter().map(|s| view! { <SettingRow setting=s edits=edits settings=settings/> }).collect_view()}
                    </div>
                }
            })
            .collect_view()
    };
    view! {
        {move || settings.get().map(|list| {
            if let Some(o) = only {
                return cards(list.into_iter().filter(|s| s.section == o).collect()).into_any();
            }
            let adv = advanced.get();
            let q = query.get().trim().to_lowercase();
            let visible: Vec<Setting> = list.iter().filter(|s| adv || !advanced_setting(&s.key)).cloned().collect();
            let hidden = list.len() - visible.len();
            let shown: Vec<Setting> = if q.is_empty() {
                let g = group.get();
                visible.into_iter().filter(|s| group_of(&s.section) == g).collect()
            } else {
                visible.into_iter().filter(|s| format!("{} {} {} {}", s.label, s.help, s.section, s.key).to_lowercase().contains(&q)).collect()
            };
            let changed = |g: &str| list.iter().filter(|s| group_of(&s.section) == g && s.value != s.default).count();
            let (title, about) = GROUPS.iter().find(|g| g.0 == group.get()).map(|g| (g.1, g.2)).unwrap_or(("", ""));
            view! {
                <div class="settings-layout">
                    <nav class="settings-nav" aria-label="Setting groups">
                        <input type="search" placeholder="Find a setting" prop:value=move || query.get() on:input=move |ev| query.set(event_target_value(&ev))/>
                        {GROUPS.iter().map(|(id, title, about, _)| {
                            let id = *id;
                            let n = changed(id);
                            view! {
                                <button class="settings-group" class:active=move || group.get() == id && query.get().trim().is_empty() title=*about
                                    on:click=move |_| { group.set(id); query.set(String::new()); }>
                                    <span class="grow">{*title}</span>
                                    {(n > 0).then(|| view! { <span class="badge" title="Settings changed from the default">{n}</span> })}
                                </button>
                            }
                        }).collect_view()}
                        <label class="settings-advanced" title="Addresses, folders, logins, tuning and settings for apps that are switched off">
                            <input type="checkbox" prop:checked=move || advanced.get() on:change=move |ev| advanced.set(event_target_checked(&ev))/>
                            <span>{if adv { "Showing advanced settings".to_owned() } else { format!("Show advanced settings ({hidden})") }}</span>
                        </label>
                    </nav>
                    <div class="settings-body">
                        {if q.is_empty() {
                            view! { <div class="settings-intro"><h2>{title}</h2><p class="muted">{about}</p></div> }.into_any()
                        } else {
                            view! { <div class="settings-intro"><h2>{format!("Settings matching “{}”", query.get().trim())}</h2>
                                {(!adv).then(|| view! { <p class="muted">"Advanced settings aren't searched while they're hidden."</p> })}</div> }.into_any()
                        }}
                        {if shown.is_empty() {
                            view! { <p class="muted">"Nothing here."</p> }.into_any()
                        } else {
                            cards(shown).into_any()
                        }}
                    </div>
                </div>
            }.into_any()
        })}
        <div class="save-bar" class:shown=move || !edits.with(|e| e.is_empty())>
            <span>{move || { let n = edits.with(|e| e.len()); format!("{n} unsaved change{}", if n == 1 { "" } else { "s" }) }}</span>
            <button class="ghost" on:click=move |_| { edits.set(SettingsUpdate::new()); settings.update(|_| {}); }>"Discard"</button>
            <button class="primary" on:click=save>"Save"</button>
        </div>
    }
}

#[component]
fn SettingRow(setting: Setting, edits: RwSignal<SettingsUpdate>, settings: RwSignal<Option<Vec<Setting>>>) -> impl IntoView {
    let guide_open = RwSignal::new(false);
    let guide = key_guide_for(&setting.key);
    let key = setting.key.clone();
    let id = format!("set-{}", key.replace('.', "-"));
    let current = move |key: &str, original: &serde_json::Value| edits.with(|e| e.get(key).cloned()).unwrap_or_else(|| original.clone());
    let set = {
        let key = key.clone();
        let original = setting.value.clone();
        move |v: serde_json::Value| {
            edits.update(|e| {
                if v == original {
                    e.remove(&key);
                } else {
                    e.insert(key.clone(), v);
                }
            })
        }
    };
    let is_default = setting.value == setting.default;
    let default = setting.default.clone();
    let value = setting.value.clone();
    let input = match setting.kind.clone() {
        SettingKind::Text => {
            let (k, v, set) = (key.clone(), value.clone(), set.clone());
            view! { <input id=id.clone() prop:value=move || current(&k, &v).as_str().unwrap_or_default().to_owned()
                on:input=move |ev| set(serde_json::Value::String(event_target_value(&ev)))/> }.into_any()
        }
        SettingKind::Number { min, max, unit } => {
            let (k, v, set) = (key.clone(), value.clone(), set.clone());
            view! {
                <div class="number-input">
                    <input id=id.clone() type="number" min=min.to_string() max=max.to_string()
                        prop:value=move || current(&k, &v).to_string()
                        on:input=move |ev| { if let Ok(n) = event_target_value(&ev).parse::<i64>() { set(serde_json::json!(n)) } }/>
                    <span class="muted">{unit}</span>
                </div>
            }.into_any()
        }
        SettingKind::Toggle => {
            let (k, v, set) = (key.clone(), value.clone(), set.clone());
            view! { <input id=id.clone() type="checkbox" prop:checked=move || current(&k, &v).as_bool().unwrap_or(false)
                on:change=move |ev| set(serde_json::Value::Bool(event_target_checked(&ev)))/> }.into_any()
        }
        SettingKind::Choice { options } => {
            let (k, v, set) = (key.clone(), value.clone(), set.clone());
            view! {
                <select id=id.clone() on:change=move |ev| set(serde_json::Value::String(event_target_value(&ev)))>
                    {options.into_iter().map(|(val, label)| {
                        let (k, v, val2) = (k.clone(), v.clone(), val.clone());
                        view! { <option value=val prop:selected=move || current(&k, &v).as_str() == Some(val2.as_str())>{label}</option> }
                    }).collect_view()}
                </select>
            }.into_any()
        }
        SettingKind::Secret => {
            let (k, set) = (key.clone(), set.clone());
            let saved = value.as_str() == Some("set");
            view! { <input id=id.clone() type="password" autocomplete="off"
                placeholder=if saved { "Saved; type to replace" } else { "Not set" }
                prop:value=move || edits.with(|e| e.get(&k).and_then(|v| v.as_str().map(str::to_owned))).unwrap_or_default()
                on:input=move |ev| set(serde_json::Value::String(event_target_value(&ev)))/> }.into_any()
        }
        SettingKind::List => {
            let (k, v, set) = (key.clone(), value.clone(), set.clone());
            view! { <textarea id=id.clone() rows="4"
                prop:value=move || current(&k, &v).as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
                on:input=move |ev| set(serde_json::Value::String(event_target_value(&ev)))></textarea> }.into_any()
        }
    };
    let reset = {
        let set = set.clone();
        move |_| set(serde_json::Value::Null)
    };
    let retired = retired_setting(&setting.key);
    let shown_default = match &default {
        serde_json::Value::String(t) if t.is_empty() => "empty".to_owned(),
        serde_json::Value::String(t) => t.clone(),
        serde_json::Value::Bool(b) => (if *b { "on" } else { "off" }).to_owned(),
        serde_json::Value::Array(a) if a.is_empty() => "empty".to_owned(),
        serde_json::Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", "),
        v => v.to_string(),
    };
    view! {
        <div class="setting" class:changed=!is_default>
            <div class="setting-text">
                <label for=id>
                    {setting.label.clone()}
                    {(!is_default).then(|| view! { <span class="pill">"Changed"</span> })}
                    {retired.then(|| view! { <span class="pill muted-pill" title="For an app that's switched off now; kept in case you switch back">"Retired app"</span> })}
                </label>
                <p class="hint">{setting.help.clone()}</p>
            </div>
            <div class="setting-control">
                {input}
                {guide.map(|g| view! {
                    <button class="ghost mini-guide" title=format!("Step by step: get a free {} key and check it works", g.name) on:click=move |_| guide_open.set(true)>
                        {if setting.value.as_str() == Some("set") { "Change key…" } else { "Get a key…" }}
                    </button>
                    {move || guide_open.get().then(|| view! { <KeyGuide guide=g settings=settings on_close=Callback::new(move |_| guide_open.set(false))/> })}
                })}
                {(!is_default).then(|| view! {
                    <button class="link" title=format!("Back to the default ({shown_default})") on:click=reset>"Reset"</button>
                })}
            </div>
        </div>
    }
}

#[component]
fn TagsTab() -> impl IntoView {
    let ctx = ctx();
    let tags = RwSignal::new(None::<Vec<Tag>>);
    let name = RwSignal::new(String::new());
    let color = RwSignal::new("#f2a93b".to_owned());
    let load = move || {
        spawn_local(async move {
            match api::tags().await {
                Ok(t) => tags.set(Some(t)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    load();
    let add = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let input = TagInput { name: name.get_untracked(), color: color.get_untracked() };
        spawn_local(async move {
            match api::create_tag(&input).await {
                Ok(_) => {
                    name.set(String::new());
                    load();
                }
                Err(e) => ctx.fail(e),
            }
        })
    };
    view! {
        <p class="hint">"Tags label titles, indexers, download routes and rules. The janitor's keep tag becomes the Keep mode later."</p>
        <form class="card row" on:submit=add>
            <input type="color" aria-label="Color" prop:value=move || color.get() on:input=move |ev| color.set(event_target_value(&ev))/>
            <input class="grow" required placeholder="New tag" aria-label="Tag name" prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/>
            <button class="primary">"Add"</button>
        </form>
        <div class="card">
            <ul class="list">
                {move || tags.get().map(|list| {
                    if list.is_empty() {
                        return view! { <li class="muted">"No tags yet."</li> }.into_any();
                    }
                    list.into_iter().map(|t| {
                        let (id, label, tag_color) = (t.id, t.name.clone(), t.color.clone());
                        view! {
                            <li>
                                <span class="swatch" style=format!("background: {}", if t.color.is_empty() { "var(--surface-2)".to_owned() } else { t.color.clone() })></span>
                                <span class="grow">{t.name.clone()}</span>
                                <button class="ghost" title="Rename" on:click=move |_| {
                                    let new = web_sys::window().and_then(|w| w.prompt_with_message_and_default("Rename tag", &label).ok().flatten());
                                    if let Some(new) = new.filter(|n| !n.trim().is_empty()) {
                                        let input = TagInput { name: new, color: tag_color.clone() };
                                        spawn_local(async move {
                                            match api::update_tag(id, &input).await { Ok(_) => load(), Err(e) => ctx.fail(e) }
                                        });
                                    }
                                }>"Rename"</button>
                                <button class="ghost danger" title="Delete this tag" on:click=move |_| {
                                    if confirm("Delete this tag?") {
                                        spawn_local(async move {
                                            match api::delete_tag(id).await { Ok(()) => load(), Err(e) => ctx.fail(e) }
                                        });
                                    }
                                }>"Delete"</button>
                            </li>
                        }
                    }).collect_view().into_any()
                })}
            </ul>
        </div>
    }
}

/// Access tokens for scripts and widgets, on the Profile page.
#[component]
pub(crate) fn TokensCard() -> impl IntoView {
    let ctx = ctx();
    let tokens = RwSignal::new(None::<Vec<AccessToken>>);
    let name = RwSignal::new(String::new());
    let fresh = RwSignal::new(None::<String>);
    let load = move || {
        spawn_local(async move {
            match api::tokens().await {
                Ok(t) => tokens.set(Some(t)),
                Err(ApiError::Unauthorized) => ctx.fail(ApiError::Unauthorized),
                Err(e) => ctx.fail(e),
            }
        })
    };
    load();
    let create = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let n = name.get_untracked();
        spawn_local(async move {
            match api::create_token(&n).await {
                Ok(made) => {
                    fresh.set(Some(made.secret));
                    name.set(String::new());
                    load();
                }
                Err(e) => ctx.fail(e),
            }
        })
    };
    view! {
        <div class="card">
            <h3>"Access tokens"</h3>
            <p class="muted">"For things that talk to Matinee for you, like the Hearth menu bar widget. A token can do whatever your account can, so revoke any you don't use."</p>
            {move || fresh.get().map(|secret| view! {
                <div class="secret">
                    <p>"Copy it now; it won't be shown again:"</p>
                    <code class="selectable">{secret}</code>
                    <button class="ghost" on:click=move |_| fresh.set(None)>"Done"</button>
                </div>
            })}
            <form class="row" on:submit=create>
                <input class="grow" required placeholder="What it's for, e.g. Hearth" aria-label="Token name"
                    prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/>
                <button class="primary">"Make token"</button>
            </form>
            <ul class="list">
                {move || tokens.get().map(|list| list.into_iter().map(|t| {
                    let id = t.id;
                    view! {
                        <li>
                            <div class="grow">
                                <div>{t.name.clone()}</div>
                                <div class="muted small">{format!("Made {}", when(&t.created_at))}
                                    {t.last_used.as_deref().map(|u| format!(" · last used {}", when(u))).unwrap_or_else(|| " · never used".into())}</div>
                            </div>
                            <button class="ghost danger" title="Stop this token working" on:click=move |_| {
                                if confirm("Revoke this token? Whatever uses it stops working.") {
                                    spawn_local(async move { match api::revoke_token(id).await { Ok(()) => load(), Err(e) => ctx.fail(e) } });
                                }
                            }>"Revoke"</button>
                        </li>
                    }
                }).collect_view())}
            </ul>
        </div>
    }
}

/// A step-by-step guide to a free API key Matinee can use.
#[derive(Clone, Copy)]
pub(crate) struct Guide {
    pub service: &'static str,
    pub key: &'static str,
    pub name: &'static str,
    pub gives: &'static str,
    pub url: &'static str,
    pub url_label: &'static str,
    pub steps: &'static [&'static str],
}

pub(crate) const GUIDES: &[Guide] = &[
    Guide {
        service: "tmdb",
        key: "tmdb.api_key",
        name: "TMDB",
        gives: "The full cast with photos, who made it, where it streams (Netflix, Prime Video…) and a richer Discover page.",
        url: "https://www.themoviedb.org/settings/api",
        url_label: "Open TMDB's API page",
        steps: &[
            "Sign up at themoviedb.org (free) and confirm the email it sends you.",
            "Open your API settings (the button below) and click “Create” or “Request an API key”. Pick “Developer”.",
            "Accept the terms and fill in the short form: type of use “Personal”, application name “Matinee”, URL “{url}” (this Matinee’s address), and a sentence such as “Personal media server”.",
            "Copy the “API Key” (32 letters and numbers). Not the much longer “API Read Access Token”.",
            "Paste it below and click Check and Save.",
        ],
    },
    Guide {
        service: "omdb",
        key: "omdb.api_key",
        name: "OMDb",
        gives: "Rotten Tomatoes and Metacritic scores beside IMDb's on title pages.",
        url: "https://www.omdbapi.com/apikey.aspx",
        url_label: "Open OMDb's key page",
        steps: &[
            "Open OMDb's key page (the button below), choose “FREE! (1,000 daily limit)”, and fill in your email, name and “Personal media server” as the use.",
            "OMDb emails you the key with an activation link. Click the link first: the key doesn't work until you do.",
            "Copy the key (8 letters and numbers) from the email.",
            "Paste it below and click Check and Save.",
        ],
    },
];

pub(crate) fn key_guide_for(key: &str) -> Option<Guide> {
    GUIDES.iter().copied().find(|g| g.key == key)
}

#[component]
pub(crate) fn KeyGuide(guide: Guide, settings: RwSignal<Option<Vec<Setting>>>, on_close: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let key = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let result = RwSignal::new(None::<(bool, String)>);
    let check = move |_| {
        let k = key.get_untracked().trim().to_owned();
        busy.set(true);
        result.set(None);
        spawn_local(async move {
            match api::check_key(guide.service, &k).await {
                Ok(msg) => {
                    let mut update = SettingsUpdate::new();
                    update.insert(guide.key.to_owned(), serde_json::Value::String(k));
                    match api::update_settings(&update).await {
                        Ok(s) => {
                            settings.set(Some(s));
                            ctx.say(format!("{msg} Saved."), true);
                            on_close.run(());
                        }
                        Err(e) => result.set(Some((false, e.to_string()))),
                    }
                }
                Err(e) => result.set(Some((false, e.to_string()))),
            }
            busy.set(false);
        });
    };
    view! {
        <div class="overlay dialog-overlay" on:click=move |_| on_close.run(())>
            <div class="dialog card key-guide" on:click=|ev| ev.stop_propagation()>
                <h2>{format!("Get a free {} key", guide.name)}</h2>
                <p class="muted">{guide.gives}</p>
                <ol class="guide-steps">
                    {guide.steps.iter().map(|st| {
                        let origin = web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default();
                        view! { <li>{st.replace("{url}", &origin)}</li> }
                    }).collect_view()}
                </ol>
                <p><a class="button-like" href=guide.url target="_blank" rel="noopener">{guide.url_label}" ↗"</a></p>
                <label>{format!("Your {} key", guide.name)}
                    <input autocomplete="off" spellcheck="false" placeholder="Paste it here" prop:value=move || key.get() on:input=move |ev| key.set(event_target_value(&ev))/>
                </label>
                {move || result.get().map(|(ok, m)| view! { <p class=if ok { "small" } else { "small error" }>{m}</p> })}
                <div class="row dialog-buttons">
                    <button class="ghost" on:click=move |_| on_close.run(())>"Cancel"</button>
                    <button class="primary" disabled=move || busy.get() || key.with(|k| k.trim().is_empty()) on:click=check>
                        {move || if busy.get() { "Checking…" } else { "Check and Save" }}
                    </button>
                </div>
            </div>
        </div>
    }
}
