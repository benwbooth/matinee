//! The torrents page: everything qBittorrent's own web UI does, through
//! Matinee's pass-through, laid out for desktop and phone.

pub mod add;
pub mod columns;
pub mod details;
pub mod dialogs;
pub mod extra;
pub mod format;
pub mod options;
pub mod qapi;
pub mod store;

use crate::{Icon, ctx};
use columns::{COLUMNS, Key};
use format::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::Value;
use std::collections::HashSet;
use store::Store;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    All,
    Downloading,
    Seeding,
    Completed,
    Running,
    Stopped,
    Active,
    Inactive,
    Stalled,
    StalledUp,
    StalledDown,
    Checking,
    Moving,
    Errored,
}

impl Status {
    pub const ALL: [Status; 14] = [
        Status::All,
        Status::Downloading,
        Status::Seeding,
        Status::Completed,
        Status::Running,
        Status::Stopped,
        Status::Active,
        Status::Inactive,
        Status::Stalled,
        Status::StalledUp,
        Status::StalledDown,
        Status::Checking,
        Status::Moving,
        Status::Errored,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Status::All => "All",
            Status::Downloading => "Downloading",
            Status::Seeding => "Seeding",
            Status::Completed => "Completed",
            Status::Running => "Running",
            Status::Stopped => "Stopped",
            Status::Active => "Active",
            Status::Inactive => "Inactive",
            Status::Stalled => "Stalled",
            Status::StalledUp => "Stalled uploading",
            Status::StalledDown => "Stalled downloading",
            Status::Checking => "Checking",
            Status::Moving => "Moving",
            Status::Errored => "Errored",
        }
    }

    pub fn matches(self, t: &T) -> bool {
        let st = s(t, "state");
        let st = st.as_str();
        match self {
            Status::All => true,
            Status::Downloading => is_downloading(st) && !is_stopped(st),
            Status::Seeding => matches!(st, "uploading" | "forcedUP" | "stalledUP" | "queuedUP" | "checkingUP"),
            Status::Completed => is_completed(t),
            Status::Running => !is_stopped(st),
            Status::Stopped => is_stopped(st),
            Status::Active => is_active(t),
            Status::Inactive => !is_active(t),
            Status::Stalled => matches!(st, "stalledUP" | "stalledDL"),
            Status::StalledUp => st == "stalledUP",
            Status::StalledDown => st == "stalledDL",
            Status::Checking => matches!(st, "checkingUP" | "checkingDL" | "checkingResumeData"),
            Status::Moving => st == "moving",
            Status::Errored => matches!(st, "error" | "missingFiles"),
        }
    }
}

/// What a dialog is about.
#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    Add(String),
    Delete(Vec<String>),
    Location(Vec<String>),
    Rename(String),
    RenameFiles(String),
    Comment(Vec<String>),
    Category { edit: Option<String>, parent: Option<String>, assign: Vec<String> },
    NewTag(Vec<String>),
    Limit { hashes: Vec<String>, upload: bool },
    ShareLimits(Vec<String>),
    GlobalLimits,
    Columns,
    AddTrackers(String),
    AddPeers(String),
}

#[derive(Clone, Copy)]
pub struct Ui {
    pub store: Store,
    pub selected: RwSignal<HashSet<String>>,
    anchor: RwSignal<Option<String>>,
    /// The torrent the detail panel shows.
    pub focus: RwSignal<Option<String>>,
    pub status: RwSignal<Status>,
    /// None = all; Some("") = uncategorized.
    pub category: RwSignal<Option<String>>,
    pub tag: RwSignal<Option<String>>,
    /// None = all; Some("") = trackerless; otherwise a host.
    pub tracker: RwSignal<Option<String>>,
    pub search: RwSignal<String>,
    pub search_field: RwSignal<String>,
    pub regex: RwSignal<bool>,
    pub sort: RwSignal<(String, bool)>,
    /// Shown columns in order, with widths.
    pub columns: RwSignal<Vec<(String, u32)>>,
    pub dialog: RwSignal<Option<Dialog>>,
    pub menu: RwSignal<Option<(f64, f64)>>,
    pub prefs: RwSignal<Option<Value>>,
    pub sidebar_open: RwSignal<bool>,
    /// Show only Matinee's own torrents (its categories and grabs); the
    /// rest of qBittorrent is one switch away.
    pub mine_only: RwSignal<bool>,
    /// Matinee's categories and hashes (GET /api/downloads/mine).
    pub mine: RwSignal<Option<(Vec<String>, HashSet<String>)>>,
}

const MINE_KEY: &str = "matinee.torrents.mine_only";

const COLUMNS_KEY: &str = "matinee.torrents.columns";
const SORT_KEY: &str = "matinee.torrents.sort";

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// The "Matinee's torrents only" switch, saved per browser (on by default).
pub fn mine_only_saved() -> bool {
    storage().and_then(|s| s.get_item(MINE_KEY).ok().flatten()).as_deref() != Some("false")
}

pub fn save_mine_only(on: bool) {
    if let Some(s) = storage() {
        let _ = s.set_item(MINE_KEY, if on { "true" } else { "false" });
    }
}

/// Matinee's categories and torrent hashes (lowercase).
pub async fn fetch_mine() -> Option<(Vec<String>, HashSet<String>)> {
    let v = crate::api::get::<Value>("/api/downloads/mine").await.ok()?;
    let cats = v.get("categories").and_then(Value::as_array).map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_owned)).collect()).unwrap_or_default();
    let hashes = v.get("hashes").and_then(Value::as_array).map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_lowercase)).collect()).unwrap_or_default();
    Some((cats, hashes))
}

/// Is this torrent Matinee's?
pub fn is_mine(mine: &(Vec<String>, HashSet<String>), hash: &str, category: &str) -> bool {
    let (cats, hashes) = mine;
    hashes.contains(&hash.to_lowercase()) || cats.iter().any(|c| category == *c || category.starts_with(&format!("{c}/")))
}

impl Ui {
    fn new() -> Ui {
        let columns = storage()
            .and_then(|s| s.get_item(COLUMNS_KEY).ok().flatten())
            .and_then(|v| serde_json::from_str::<Vec<(String, u32)>>(&v).ok())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| COLUMNS.iter().filter(|c| c.shown).map(|c| (c.id.to_owned(), c.width)).collect());
        let sort = storage()
            .and_then(|s| s.get_item(SORT_KEY).ok().flatten())
            .and_then(|v| serde_json::from_str::<(String, bool)>(&v).ok())
            .unwrap_or(("added_on".into(), false));
        Ui {
            store: Store::new(),
            selected: RwSignal::new(HashSet::new()),
            anchor: RwSignal::new(None),
            focus: RwSignal::new(None),
            status: RwSignal::new(Status::All),
            category: RwSignal::new(None),
            tag: RwSignal::new(None),
            tracker: RwSignal::new(None),
            search: RwSignal::new(String::new()),
            search_field: RwSignal::new("name".into()),
            regex: RwSignal::new(false),
            sort: RwSignal::new(sort),
            columns: RwSignal::new(columns),
            dialog: RwSignal::new(None),
            menu: RwSignal::new(None),
            prefs: RwSignal::new(None),
            sidebar_open: RwSignal::new(false),
            mine_only: RwSignal::new(mine_only_saved()),
            mine: RwSignal::new(None),
        }
    }

    /// Which torrents are Matinee's (asked again now and then: new grabs).
    pub fn load_mine(self) {
        spawn_local(async move {
            if let Some(m) = fetch_mine().await {
                self.mine.set(Some(m));
            }
        });
    }

    pub fn set_mine_only(self, on: bool) {
        self.mine_only.set(on);
        save_mine_only(on);
    }

    pub fn save_columns(self) {
        if let Some(s) = storage() {
            let _ = s.set_item(COLUMNS_KEY, &serde_json::to_string(&self.columns.get_untracked()).unwrap_or_default());
        }
    }

    fn save_sort(self) {
        if let Some(s) = storage() {
            let _ = s.set_item(SORT_KEY, &serde_json::to_string(&self.sort.get_untracked()).unwrap_or_default());
        }
    }

    pub fn selection(self) -> Vec<String> {
        self.selected.get_untracked().into_iter().collect()
    }

    pub fn load_prefs(self) {
        spawn_local(async move {
            if let Ok(p) = qapi::get("app/preferences").await {
                self.prefs.set(Some(p));
            }
        });
    }

    pub fn pref_bool(self, key: &str) -> bool {
        self.prefs.with_untracked(|p| p.as_ref().and_then(|p| p.get(key)).and_then(Value::as_bool).unwrap_or(false))
    }

    /// Run a torrent action and report errors.
    pub fn act(self, path: &'static str, hashes: Vec<String>, extra: Vec<(&'static str, String)>) {
        let ctx = ctx();
        spawn_local(async move {
            let extra: Vec<(&str, &str)> = extra.iter().map(|(k, v)| (*k, v.as_str())).collect();
            if let Err(e) = qapi::act(path, &hashes, &extra).await {
                ctx.fail(e);
            }
        });
    }

    fn matches_filters(self, hash: &str, t: &T) -> bool {
        if !self.status.with(|st| st.matches(t)) {
            return false;
        }
        if self.mine_only.get() {
            let ours = self.mine.with(|m| match m {
                Some(m) => is_mine(m, hash, &s(t, "category")),
                // Not known yet: show everything rather than an empty list.
                None => true,
            });
            if !ours {
                return false;
            }
        }
        if let Some(c) = self.category.get() {
            let tc = s(t, "category");
            if c.is_empty() {
                if !tc.is_empty() {
                    return false;
                }
            } else if tc != c && !tc.starts_with(&format!("{c}/")) {
                return false;
            }
        }
        if let Some(tag) = self.tag.get() {
            let tt = tags(t);
            if tag.is_empty() { if !tt.is_empty() { return false; } } else if !tt.contains(&tag) { return false; }
        }
        if let Some(tr) = self.tracker.get() {
            let hosts: Vec<String> = self.store.trackers.with(|m| {
                m.iter().filter(|(_, hs)| hs.iter().any(|h| h == hash)).map(|(u, _)| host(u)).collect()
            });
            if tr.is_empty() { if !hosts.is_empty() { return false; } } else if !hosts.contains(&tr) { return false; }
        }
        let q = self.search.get();
        if !q.is_empty() {
            let field = self.search_field.get();
            let hay = match field.as_str() {
                "save_path" => s(t, "save_path"),
                "hash" => format!("{} {} {}", hash, s(t, "infohash_v1"), s(t, "infohash_v2")),
                _ => s(t, "name"),
            };
            if self.regex.get() {
                let re = js_sys::RegExp::new(&q, "i");
                if !re.test(&hay) {
                    return false;
                }
            } else {
                let hay = hay.to_lowercase();
                if !q.to_lowercase().split_whitespace().all(|w| hay.contains(w)) {
                    return false;
                }
            }
        }
        true
    }

    /// The hashes shown, filtered and sorted.
    fn visible(self) -> Memo<Vec<String>> {
        Memo::new(move |_| {
            self.store.tick.track();
            let (sort, asc) = self.sort.get();
            let map = self.store.torrents.get();
            let mut rows: Vec<(String, Key)> = map
                .iter()
                .filter_map(|(h, sig)| {
                    let t = sig.get_untracked();
                    self.matches_filters(h, &t).then(|| (h.clone(), columns::key(&sort, &t)))
                })
                .collect();
            rows.sort_by(|a, b| {
                let o = a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal);
                if asc { o } else { o.reverse() }
            });
            rows.into_iter().map(|(h, _)| h).collect()
        })
    }
}

pub fn ui() -> Ui {
    expect_context()
}

#[component]
pub fn TorrentsPage() -> impl IntoView {
    let ui = Ui::new();
    provide_context(ui);
    ui.store.run();
    ui.load_prefs();
    ui.load_mine();
    // New grabs become Matinee's: ask again every minute.
    let tick = set_interval_with_handle(move || ui.load_mine(), std::time::Duration::from_secs(60)).ok();
    on_cleanup(move || if let Some(t) = tick { t.clear() });
    // Search and RSS hand links over to the Add dialog.
    if let Some(extra::AddRequest(req)) = use_context::<extra::AddRequest>() {
        Effect::new(move |_| {
            if let Some(link) = req.get() {
                ui.dialog.set(Some(Dialog::Add(link)));
                req.set(None);
            }
        });
    }
    let visible = ui.visible();
    // Speeds in the browser tab's title, like qBittorrent.
    Effect::new(move |_| {
        let (dl, ul) = ui.store.server.with(|s| (f(s, "dl_info_speed"), f(s, "up_info_speed")));
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            doc.set_title(&format!("[D: {}, U: {}] Matinee", speed(dl), speed(ul)));
        }
    });
    on_cleanup(|| {
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            doc.set_title("Matinee");
        }
    });
    // Drop selections of torrents that went away.
    Effect::new(move |_| {
        let map = ui.store.torrents.get();
        if ui.selected.with_untracked(|s| s.iter().any(|h| !map.contains_key(h))) {
            ui.selected.update(|s| s.retain(|h| map.contains_key(h)));
        }
        if ui.focus.with_untracked(|f| f.as_ref().is_some_and(|h| !map.contains_key(h))) {
            ui.focus.set(None);
        }
    });
    let mobile = move || ctx().mobile();
    view! {
        <div class="torrents" class:mobile=mobile on:click=move |_| ui.menu.set(None)
            on:keydown=move |ev| keyboard(ui, visible, ev)>
            <Toolbar visible=visible/>
            <div class="torrents-body">
                <Sidebar/>
                <div class="torrents-main">
                    {move || ui.store.error.get().map(|e| view! { <div class="banner bad">{format!("qBittorrent: {e}")}</div> })}
                    <Table visible=visible/>
                    {move || ui.focus.get().map(|h| view! { <details::Details hash=h/> })}
                </div>
            </div>
            <StatusBar/>
            {move || ui.menu.get().map(|(x, y)| view! { <ContextMenu x=x y=y/> })}
            {move || ui.dialog.get().map(|d| view! { <dialogs::DialogHost dialog=d/> })}
        </div>
    }
}

fn keyboard(ui: Ui, visible: Memo<Vec<String>>, ev: leptos::ev::KeyboardEvent) {
    let target_is_input = ev
        .target()
        .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
        .is_some_and(|e| matches!(e.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT"));
    if target_is_input || ui.dialog.get_untracked().is_some() {
        return;
    }
    match ev.key().as_str() {
        "a" if ev.ctrl_key() || ev.meta_key() => {
            ev.prevent_default();
            ui.selected.set(visible.get_untracked().into_iter().collect());
        }
        "Delete" => {
            let sel = ui.selection();
            if !sel.is_empty() {
                ui.dialog.set(Some(Dialog::Delete(sel)));
            }
        }
        "Escape" => {
            ui.menu.set(None);
            ui.selected.set(HashSet::new());
        }
        _ => {}
    }
}

#[component]
fn Toolbar(visible: Memo<Vec<String>>) -> impl IntoView {
    let ui = ui();
    let none = move || ui.selected.with(|s| s.is_empty());
    let queueing = move || ui.store.server.with(|s| b(s, "queueing"));
    let tool = move |icon: &'static str, label: &'static str, tip: &'static str, run: Box<dyn Fn() + Send + Sync>, needs_sel: bool| {
        view! {
            <button class="tool" title=tip disabled=move || needs_sel && none() on:click=move |ev| { ev.stop_propagation(); run(); }>
                <Icon path=icon/><span class="tool-label">{label}</span>
            </button>
        }
    };
    view! {
        <div class="torrent-toolbar">
            <button class="ghost sidebar-toggle" title="Filters" on:click=move |ev| { ev.stop_propagation(); ui.sidebar_open.update(|o| *o = !*o); }>
                <Icon path="M4 6h16M7 12h10M10 18h4"/>
            </button>
            <button class="primary" title="Add torrent files or magnet links" on:click=move |_| ui.dialog.set(Some(Dialog::Add(String::new())))>
                <Icon path="M12 5v14M5 12h14"/><span class="tool-label">"Add"</span>
            </button>
            {tool("M7 5v14l11-7z", "Start", "Start the selected torrents", Box::new(move || ui.act("torrents/start", ui.selection(), vec![])), true)}
            {tool("M7 5h3v14H7zM14 5h3v14h-3z", "Stop", "Stop the selected torrents", Box::new(move || ui.act("torrents/stop", ui.selection(), vec![])), true)}
            {tool("M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3", "Remove", "Remove the selected torrents", Box::new(move || ui.dialog.set(Some(Dialog::Delete(ui.selection())))), true)}
            {move || queueing().then(|| view! {
                <span class="tool-group">
                    {tool("M12 19V5M5 12l7-7 7 7M5 3h14", "", "Move to the top of the queue", Box::new(move || ui.act("torrents/topPrio", ui.selection(), vec![])), true)}
                    {tool("M12 19V5M5 12l7-7 7 7", "", "Move up the queue", Box::new(move || ui.act("torrents/increasePrio", ui.selection(), vec![])), true)}
                    {tool("M12 5v14M5 12l7 7 7-7", "", "Move down the queue", Box::new(move || ui.act("torrents/decreasePrio", ui.selection(), vec![])), true)}
                    {tool("M12 5v14M5 12l7 7 7-7M5 21h14", "", "Move to the bottom of the queue", Box::new(move || ui.act("torrents/bottomPrio", ui.selection(), vec![])), true)}
                </span>
            })}
            <div class="search-box">
                <Icon path="M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM21 21l-5-5"/>
                <input type="search" placeholder="Filter torrents…" aria-label="Filter torrents"
                    prop:value=move || ui.search.get() on:input=move |ev| ui.search.set(event_target_value(&ev))/>
                <select aria-label="Filter by" title="What to search in" on:change=move |ev| ui.search_field.set(event_target_value(&ev))>
                    <option value="name">"Name"</option>
                    <option value="save_path">"Save path"</option>
                    <option value="hash">"Info hash"</option>
                </select>
                <button class="ghost regex" class:on=move || ui.regex.get() title="Use a regular expression" on:click=move |_| ui.regex.update(|r| *r = !*r)>".*"</button>
            </div>
            <span class="count muted small">{move || {
                let n = visible.with(|v| v.len());
                let sel = ui.selected.with(|s| s.len());
                if sel > 0 { format!("{sel} of {n} selected") } else { format!("{n} torrents") }
            }}</span>
            <button class="ghost" title="Choose, order and size columns" on:click=move |_| ui.dialog.set(Some(Dialog::Columns))>
                <Icon path="M4 5h4v14H4zM10 5h4v14h-4zM16 5h4v14h-4z"/>
            </button>
        </div>
    }
}

#[component]
fn Sidebar() -> impl IntoView {
    let ui = ui();
    let counts = Memo::new(move |_| {
        ui.store.tick.track();
        let map = ui.store.torrents.get();
        let all: Vec<T> = map.values().map(|s| s.get_untracked()).collect();
        Status::ALL.iter().map(|st| all.iter().filter(|t| st.matches(t)).count()).collect::<Vec<_>>()
    });
    let cat_counts = Memo::new(move |_| {
        ui.store.tick.track();
        let mut counts = std::collections::HashMap::<String, usize>::new();
        for sig in ui.store.torrents.get().values() {
            let c = sig.with_untracked(|t| s(t, "category"));
            *counts.entry(c).or_default() += 1;
        }
        counts
    });
    let tag_counts = Memo::new(move |_| {
        ui.store.tick.track();
        let mut counts = std::collections::HashMap::<String, usize>::new();
        let mut untagged = 0;
        for sig in ui.store.torrents.get().values() {
            let tt = sig.with_untracked(tags);
            if tt.is_empty() {
                untagged += 1;
            }
            for t in tt {
                *counts.entry(t).or_default() += 1;
            }
        }
        (counts, untagged)
    });
    let tracker_counts = Memo::new(move |_| {
        let total = ui.store.torrents.with(|m| m.len());
        let mut hosts = std::collections::BTreeMap::<String, HashSet<String>>::new();
        let mut with = HashSet::new();
        for (url, hashes) in ui.store.trackers.get() {
            let h = host(&url);
            for hash in hashes {
                with.insert(hash.clone());
                hosts.entry(h.clone()).or_default().insert(hash);
            }
        }
        (hosts.into_iter().map(|(h, s)| (h, s.len())).collect::<Vec<_>>(), total.saturating_sub(with.len()))
    });
    let item = move |label: String, count: usize, active: Signal<bool>, pick: Box<dyn Fn() + Send + Sync>| {
        view! {
            <button class="filter-item" class:active=move || active.get() on:click=move |ev| { ev.stop_propagation(); pick(); ui.sidebar_open.set(false); }>
                <span class="grow">{label}</span><span class="badge">{count}</span>
            </button>
        }
    };
    let total = move || ui.store.torrents.with(|m| m.len());
    view! {
        <aside class="torrent-sidebar" class:open=move || ui.sidebar_open.get() on:click=|ev| ev.stop_propagation()>
            <label class="mine-switch" title="On: only the torrents Matinee grabbed, streams and its media categories. Off: everything in qBittorrent.">
                <input type="checkbox" prop:checked=move || ui.mine_only.get() on:change=move |ev| ui.set_mine_only(event_target_checked(&ev))/>
                <span>"Matinee's torrents only"</span>
            </label>
            <h4>"Status"</h4>
            {move || Status::ALL.iter().enumerate()
                .filter(|(i, st)| **st == Status::All || counts.with(|c| c[*i]) > 0 || matches!(st, Status::Downloading | Status::Seeding | Status::Completed | Status::Stopped))
                .map(|(i, st)| {
                    let st = *st;
                    item(st.label().into(), counts.with(|c| c[i]), Signal::derive(move || ui.status.get() == st), Box::new(move || ui.status.set(st)))
                }).collect_view()}
            <div class="sidebar-head">
                <h4>"Categories"</h4>
                <button class="ghost mini" title="New category" on:click=move |ev| { ev.stop_propagation(); ui.dialog.set(Some(Dialog::Category { edit: None, parent: None, assign: vec![] })); }>"+"</button>
            </div>
            {move || item("All".into(), total(), Signal::derive(move || ui.category.get().is_none()), Box::new(move || ui.category.set(None)))}
            {move || item("Uncategorized".into(), cat_counts.with(|c| c.get("").copied().unwrap_or(0)), Signal::derive(move || ui.category.get().as_deref() == Some("")), Box::new(move || ui.category.set(Some(String::new()))))}
            {move || {
                let mut cats: Vec<String> = ui.store.categories.with(|c| c.keys().cloned().collect());
                cats.sort_by_key(|c| c.to_lowercase());
                cats.into_iter().map(|c| {
                    let depth = c.matches('/').count();
                    let short = c.rsplit('/').next().unwrap_or(&c).to_owned();
                    let n = cat_counts.with(|m| m.iter().filter(|(k, _)| *k == &c || k.starts_with(&format!("{c}/"))).map(|(_, v)| v).sum::<usize>());
                    let (c1, c2, c3, c4) = (c.clone(), c.clone(), c.clone(), c.clone());
                    view! {
                        <div class="filter-row" style=format!("padding-left: {}px", depth * 14)>
                            {item(short, n, Signal::derive(move || ui.category.get().as_deref() == Some(c1.as_str())), Box::new(move || ui.category.set(Some(c2.clone()))))}
                            <span class="row-actions">
                                <button class="ghost mini" title="Add subcategory" on:click=move |ev| { ev.stop_propagation(); ui.dialog.set(Some(Dialog::Category { edit: None, parent: Some(c3.clone()), assign: vec![] })); }>"+"</button>
                                <button class="ghost mini" title="Edit category" on:click=move |ev| { ev.stop_propagation(); ui.dialog.set(Some(Dialog::Category { edit: Some(c4.clone()), parent: None, assign: vec![] })); }>"✎"</button>
                                <button class="ghost mini danger" title="Remove category (torrents keep their files)" on:click={ let c = c.clone(); move |ev: leptos::ev::MouseEvent| {
                                    ev.stop_propagation();
                                    let c = c.clone();
                                    spawn_local(async move { if let Err(e) = qapi::post("torrents/removeCategories", &[("categories", &c)]).await { ctx().fail(e); } });
                                }}>"×"</button>
                            </span>
                        </div>
                    }
                }).collect_view()
            }}
            <button class="link small" title="Remove categories no torrent uses" on:click=move |_| {
                let unused: Vec<String> = ui.store.categories.with_untracked(|c| c.keys().cloned().collect::<Vec<_>>())
                    .into_iter().filter(|c| cat_counts.with_untracked(|m| !m.keys().any(|k| k == c || k.starts_with(&format!("{c}/"))))).collect();
                if !unused.is_empty() {
                    spawn_local(async move { let _ = qapi::post("torrents/removeCategories", &[("categories", &unused.join("\n"))]).await; });
                }
            }>"Remove unused categories"</button>
            <div class="sidebar-head">
                <h4>"Tags"</h4>
                <button class="ghost mini" title="New tag" on:click=move |ev| { ev.stop_propagation(); ui.dialog.set(Some(Dialog::NewTag(vec![]))); }>"+"</button>
            </div>
            {move || item("All".into(), total(), Signal::derive(move || ui.tag.get().is_none()), Box::new(move || ui.tag.set(None)))}
            {move || item("Untagged".into(), tag_counts.with(|c| c.1), Signal::derive(move || ui.tag.get().as_deref() == Some("")), Box::new(move || ui.tag.set(Some(String::new()))))}
            {move || ui.store.tags.get().into_iter().map(|t| {
                let n = tag_counts.with(|c| c.0.get(&t).copied().unwrap_or(0));
                let (t1, t2, t3) = (t.clone(), t.clone(), t.clone());
                view! {
                    <div class="filter-row">
                        {item(t.clone(), n, Signal::derive(move || ui.tag.get().as_deref() == Some(t1.as_str())), Box::new(move || ui.tag.set(Some(t2.clone()))))}
                        <span class="row-actions">
                            <button class="ghost mini danger" title="Delete tag" on:click=move |ev| {
                                ev.stop_propagation();
                                let t = t3.clone();
                                spawn_local(async move { if let Err(e) = qapi::post("torrents/deleteTags", &[("tags", &t)]).await { ctx().fail(e); } });
                            }>"×"</button>
                        </span>
                    </div>
                }
            }).collect_view()}
            <button class="link small" title="Delete tags no torrent uses" on:click=move |_| {
                let unused: Vec<String> = ui.store.tags.get_untracked().into_iter().filter(|t| tag_counts.with_untracked(|c| !c.0.contains_key(t))).collect();
                if !unused.is_empty() {
                    spawn_local(async move { let _ = qapi::post("torrents/deleteTags", &[("tags", &unused.join(","))]).await; });
                }
            }>"Remove unused tags"</button>
            <h4>"Trackers"</h4>
            {move || item("All".into(), total(), Signal::derive(move || ui.tracker.get().is_none()), Box::new(move || ui.tracker.set(None)))}
            {move || item("Trackerless".into(), tracker_counts.with(|c| c.1), Signal::derive(move || ui.tracker.get().as_deref() == Some("")), Box::new(move || ui.tracker.set(Some(String::new()))))}
            {move || tracker_counts.get().0.into_iter().map(|(h, n)| {
                let (h1, h2) = (h.clone(), h.clone());
                item(h, n, Signal::derive(move || ui.tracker.get().as_deref() == Some(h1.as_str())), Box::new(move || ui.tracker.set(Some(h2.clone()))))
            }).collect_view()}
        </aside>
    }
}

#[component]
fn Table(visible: Memo<Vec<String>>) -> impl IntoView {
    let ui = ui();
    let header = move || {
        ui.columns.get().into_iter().map(|(id, width)| {
            let Some(c) = columns::column(&id) else { return ().into_any() };
            let id2 = id.clone();
            let id3 = id.clone();
            let right = c.align == columns::Align::Right;
            view! {
                <div class="th" class:right=right style=format!("width: {width}px") title=c.tip
                    on:click=move |_| {
                        ui.sort.update(|(col, asc)| if *col == id2 { *asc = !*asc } else { *col = id2.clone(); *asc = !matches!(id2.as_str(), "dlspeed" | "upspeed" | "size" | "added_on" | "progress" | "ratio"); });
                        ui.save_sort();
                    }>
                    <span>{c.label}</span>
                    {move || {
                        let (col, asc) = ui.sort.get();
                        (col == id3).then(|| if asc { " ▲" } else { " ▼" })
                    }}
                    <span class="resize" title="Drag to resize" on:click=|ev| ev.stop_propagation() on:mousedown={ let id = id.clone(); move |ev: leptos::ev::MouseEvent| start_resize(ui, id.clone(), ev) }></span>
                </div>
            }.into_any()
        }).collect_view()
    };
    let total_width = move || ui.columns.with(|c| c.iter().map(|(_, w)| *w as u32 + 0).sum::<u32>() + 36);
    let all_checked = move || {
        let v = visible.get();
        !v.is_empty() && ui.selected.with(|s| v.iter().all(|h| s.contains(h)))
    };
    view! {
        <div class="torrent-table" role="grid" aria-label="Torrents">
            <div class="tr thead" style=move || format!("min-width: {}px", total_width())>
                <div class="th check">
                    <input type="checkbox" title="Select all shown" prop:checked=all_checked on:change=move |ev| {
                        if event_target_checked(&ev) { ui.selected.set(visible.get_untracked().into_iter().collect()); } else { ui.selected.set(HashSet::new()); }
                    }/>
                </div>
                {header}
            </div>
            <div class="tbody">
                <For each=move || visible.get() key=|h| h.clone() let:hash>
                    <Row hash=hash visible=visible/>
                </For>
                {move || (ui.store.loaded.get() && visible.with(|v| v.is_empty())).then(|| view! {
                    <div class="empty-rows muted">{move || if ui.store.torrents.with(|m| m.is_empty()) { "No torrents yet. Add one with the Add button or paste a magnet link." } else { "No torrents match these filters." }}</div>
                })}
            </div>
        </div>
    }
}

fn start_resize(ui: Ui, id: String, ev: leptos::ev::MouseEvent) {
    ev.prevent_default();
    ev.stop_propagation();
    let start_x = ev.client_x();
    let start_w = ui.columns.with_untracked(|c| c.iter().find(|(i, _)| *i == id).map(|(_, w)| *w).unwrap_or(100));
    let id2 = id.clone();
    let mv = window_event_listener(leptos::ev::mousemove, move |e| {
        let w = (start_w as i32 + e.client_x() - start_x).max(40) as u32;
        ui.columns.update(|c| if let Some(col) = c.iter_mut().find(|(i, _)| *i == id2) { col.1 = w; });
    });
    let mv = std::rc::Rc::new(std::cell::RefCell::new(Some(mv)));
    let up_handle: std::rc::Rc<std::cell::RefCell<Option<WindowListenerHandle>>> = std::rc::Rc::new(std::cell::RefCell::new(None));
    let up_handle2 = up_handle.clone();
    let up = window_event_listener(leptos::ev::mouseup, move |_| {
        if let Some(h) = mv.borrow_mut().take() { h.remove(); }
        if let Some(h) = up_handle2.borrow_mut().take() { h.remove(); }
        ui.save_columns();
    });
    *up_handle.borrow_mut() = Some(up);
}

#[component]
fn Row(hash: String, visible: Memo<Vec<String>>) -> impl IntoView {
    let ui = ui();
    let Some(sig) = ui.store.torrents.with_untracked(|m| m.get(&hash).copied()) else { return ().into_any() };
    let h = hash.clone();
    let selected = Memo::new(move |_| ui.selected.with(|s| s.contains(&h)));
    let h_click = hash.clone();
    let click = move |ev: leptos::ev::MouseEvent| {
        ev.stop_propagation();
        let h = h_click.clone();
        if ev.shift_key() {
            if let Some(anchor) = ui.anchor.get_untracked() {
                let v = visible.get_untracked();
                if let (Some(a), Some(b)) = (v.iter().position(|x| *x == anchor), v.iter().position(|x| *x == h)) {
                    let (lo, hi) = (a.min(b), a.max(b));
                    ui.selected.set(v[lo..=hi].iter().cloned().collect());
                    return;
                }
            }
        }
        if ev.ctrl_key() || ev.meta_key() {
            ui.selected.update(|s| if !s.remove(&h) { s.insert(h.clone()); });
        } else {
            ui.selected.set([h.clone()].into_iter().collect());
            ui.focus.set(Some(h.clone()));
        }
        ui.anchor.set(Some(h));
    };
    let h_menu = hash.clone();
    let menu = move |ev: leptos::ev::MouseEvent| {
        ev.prevent_default();
        ev.stop_propagation();
        if !ui.selected.with_untracked(|s| s.contains(&h_menu)) {
            ui.selected.set([h_menu.clone()].into_iter().collect());
        }
        ui.menu.set(Some((ev.client_x() as f64, ev.client_y() as f64)));
    };
    let h_check = hash.clone();
    let h_dbl = hash.clone();
    let h_more = hash.clone();
    let cells = move || {
        let t = sig.get();
        ui.columns.get().into_iter().map(|(id, width)| {
            let right = columns::column(&id).is_some_and(|c| c.align == columns::Align::Right);
            let style = format!("width: {width}px");
            match id.as_str() {
                "progress" => {
                    let p = f(&t, "progress");
                    let (_, cls) = state(&s(&t, "state"));
                    view! {
                        <div class="td" style=style>
                            <div class=format!("bar {cls}")><div class="fill" style=format!("width: {:.1}%", p * 100.0)></div><span>{percent(p)}</span></div>
                        </div>
                    }.into_any()
                }
                "state" => {
                    let (label, cls) = state(&s(&t, "state"));
                    let forced = s(&t, "state").starts_with("forced");
                    view! { <div class="td" style=style><span class=format!("pill state {cls}")>{label}</span>{forced.then_some(" ⚡")}</div> }.into_any()
                }
                "name" => {
                    let name = s(&t, "name");
                    let (_, cls) = state(&s(&t, "state"));
                    let title = name.clone();
                    view! { <div class="td name" style=style title=title><span class=format!("state-dot {cls}")></span><span class="ellipsis">{name}</span></div> }.into_any()
                }
                "category" => view! { <div class="td" style=style>{let c = s(&t, "category"); (!c.is_empty()).then(|| view! { <span class="chip">{c}</span> })}</div> }.into_any(),
                "tags" => view! { <div class="td" style=style>{tags(&t).into_iter().map(|x| view! { <span class="chip tag">{x}</span> }).collect_view()}</div> }.into_any(),
                _ => view! { <div class="td" class:right=right style=style>{columns::text(&id, &t)}</div> }.into_any(),
            }
        }).collect_view()
    };
    let card = move || {
        let t = sig.get();
        let (label, cls) = state(&s(&t, "state"));
        let p = f(&t, "progress");
        view! {
            <div class="card-row">
                <div class="card-top"><span class="ellipsis name">{s(&t, "name")}</span></div>
                <div class=format!("bar {cls}")><div class="fill" style=format!("width: {:.1}%", p * 100.0)></div></div>
                <div class="card-meta muted small">
                    <span class=format!("pill state {cls}")>{label}</span>
                    <span>{format!("{} of {}", percent(p), bytes(f(&t, "size")))}</span>
                    {(f(&t, "dlspeed") > 0.0).then(|| view! { <span>{format!("↓ {}", speed(f(&t, "dlspeed")))}</span> })}
                    {(f(&t, "upspeed") > 0.0).then(|| view! { <span>{format!("↑ {}", speed(f(&t, "upspeed")))}</span> })}
                    {(!is_completed(&t) && i(&t, "eta") < 8_640_000).then(|| view! { <span>{duration(i(&t, "eta"))}</span> })}
                </div>
            </div>
        }
    };
    view! {
        <div class="tr" class:selected=move || selected.get() on:click=click on:contextmenu=menu
            on:dblclick=move |_| ui.focus.set(Some(h_dbl.clone()))>
            <div class="td check" on:click=|ev| ev.stop_propagation()>
                <input type="checkbox" aria-label="Select" prop:checked=move || selected.get() on:change=move |ev| {
                    let h = h_check.clone();
                    if event_target_checked(&ev) { ui.selected.update(|s| { s.insert(h); }); } else { ui.selected.update(|s| { s.remove(&h); }); }
                }/>
            </div>
            {move || if ctx().mobile() { card().into_any() } else { cells().into_any() }}
            <button class="ghost more" title="Actions" on:click=move |ev| {
                ev.stop_propagation();
                if !ui.selected.with_untracked(|s| s.contains(&h_more)) { ui.selected.set([h_more.clone()].into_iter().collect()); }
                ui.menu.set(Some((ev.client_x() as f64, ev.client_y() as f64)));
            }>"⋯"</button>
        </div>
    }.into_any()
}

#[component]
fn StatusBar() -> impl IntoView {
    let ui = ui();
    let ss = move |k: &'static str| ui.store.server.with(|s| s.get(k).cloned().unwrap_or(Value::Null));
    let alt = move || ss("use_alt_speed_limits").as_bool().unwrap_or(false);
    let toggle_alt = move |_| {
        spawn_local(async move {
            if let Err(e) = qapi::post("transfer/toggleSpeedLimitsMode", &[]).await { ctx().fail(e); }
        });
    };
    let graph = move || {
        let samples = ui.store.speeds.get();
        let max = samples.iter().map(|(d, u)| d.max(*u)).fold(1.0f64, f64::max);
        let n = store::HISTORY as f64;
        let pts = |pick: fn(&(f64, f64)) -> f64| {
            samples.iter().enumerate().map(|(i, s)| format!("{:.1},{:.1}", (i as f64 + n - samples.len() as f64) / (n - 1.0) * 100.0, 24.0 - pick(s) / max * 22.0)).collect::<Vec<_>>().join(" ")
        };
        view! {
            <svg class="speed-graph" viewBox="0 0 100 24" preserveAspectRatio="none" aria-hidden="true">
                <polyline class="dl" points=pts(|s| s.0)/>
                <polyline class="ul" points=pts(|s| s.1)/>
            </svg>
        }
    };
    view! {
        <footer class="torrent-status">
            <span class="conn" title=move || format!("{} DHT nodes", ss("dht_nodes"))>
                {move || {
                    let c = ss("connection_status").as_str().unwrap_or("disconnected").to_owned();
                    let (cls, label) = match c.as_str() { "connected" => ("dot ok", "Connected"), "firewalled" => ("dot warn", "Firewalled"), _ => ("dot bad", "Disconnected") };
                    view! { <span class=cls></span><span>{label}</span> }
                }}
            </span>
            <span class="muted small hide-narrow">{move || format!("DHT {}", ss("dht_nodes"))}</span>
            <span class="muted small hide-narrow" title="Free space where torrents are saved">{move || format!("Free {}", bytes(ss("free_space_on_disk").as_f64().unwrap_or(0.0)))}</span>
            <span class="muted small hide-narrow" title="The address peers see (should be the VPN's)">{move || {
                let ip = ss("last_external_address_v4").as_str().unwrap_or_default().to_owned();
                if ip.is_empty() { String::new() } else { format!("IP {ip}") }
            }}</span>
            <span class="grow"></span>
            {graph}
            <button class="ghost speed dl" title=move || format!("Downloaded this session: {}. Click to set limits.", bytes(ss("dl_info_data").as_f64().unwrap_or(0.0)))
                on:click=move |ev| { ev.stop_propagation(); ui.dialog.set(Some(Dialog::GlobalLimits)); }>
                {move || format!("↓ {}", speed(ss("dl_info_speed").as_f64().unwrap_or(0.0)))}
                {move || { let l = ss("dl_rate_limit").as_f64().unwrap_or(0.0); (l > 0.0).then(|| format!(" [{}]", limit(l))) }}
            </button>
            <button class="ghost speed ul" title=move || format!("Uploaded this session: {}. Click to set limits.", bytes(ss("up_info_data").as_f64().unwrap_or(0.0)))
                on:click=move |ev| { ev.stop_propagation(); ui.dialog.set(Some(Dialog::GlobalLimits)); }>
                {move || format!("↑ {}", speed(ss("up_info_speed").as_f64().unwrap_or(0.0)))}
                {move || { let l = ss("up_rate_limit").as_f64().unwrap_or(0.0); (l > 0.0).then(|| format!(" [{}]", limit(l))) }}
            </button>
            <button class="ghost alt" class:on=alt title=move || if alt() { "Alternative (slow) speed limits are on. Click for normal limits." } else { "Click for the alternative (slow) speed limits" } on:click=toggle_alt>
                <Icon path="M3 13c3-6 15-6 18 0M7 13v3M17 13v3M5 16h14"/>
            </button>
        </footer>
    }
}

/// Right-click (or ⋯) menu for the selected torrents.
#[component]
fn ContextMenu(x: f64, y: f64) -> impl IntoView {
    let ui = ui();
    let sel = ui.selection();
    let n = sel.len();
    let first = sel.first().cloned().unwrap_or_default();
    let t = ui.store.get(&first).unwrap_or_default();
    let all_seq = sel.iter().all(|h| ui.store.get(h).is_some_and(|t| b(&t, "seq_dl")));
    let all_fl = sel.iter().all(|h| ui.store.get(h).is_some_and(|t| b(&t, "f_l_piece_prio")));
    let all_auto = sel.iter().all(|h| ui.store.get(h).is_some_and(|t| b(&t, "auto_tmm")));
    let all_super = sel.iter().all(|h| ui.store.get(h).is_some_and(|t| b(&t, "super_seeding")));
    let queueing = ui.store.server.with_untracked(|s| b(s, "queueing"));
    let cats: Vec<String> = {
        let mut c: Vec<String> = ui.store.categories.with_untracked(|c| c.keys().cloned().collect());
        c.sort_by_key(|x| x.to_lowercase());
        c
    };
    let tags_all = ui.store.tags.get_untracked();
    let item = move |label: &'static str, run: Box<dyn Fn() + Send + Sync>| {
        view! { <button class="menu-item" on:click=move |ev| { ev.stop_propagation(); ui.menu.set(None); run(); }>{label}</button> }
    };
    let s1 = sel.clone();
    let act = move |path: &'static str| { let s = s1.clone(); Box::new(move || ui.act(path, s.clone(), vec![])) as Box<dyn Fn() + Send + Sync> };
    let dlg = move |d: Dialog| Box::new(move || ui.dialog.set(Some(d.clone()))) as Box<dyn Fn() + Send + Sync>;
    let copy = move |text: String| Box::new(move || copy_text(&text)) as Box<dyn Fn() + Send + Sync>;
    let join = |f: &dyn Fn(&T, &str) -> String| sel.iter().filter_map(|h| ui.store.get(h).map(|t| f(&t, h))).collect::<Vec<_>>().join("\n");
    let names = join(&|t, _| s(t, "name"));
    let hashes_v1 = join(&|t, h| { let v = s(t, "infohash_v1"); if v.is_empty() { h.to_owned() } else { v } });
    let hashes_v2 = join(&|t, _| s(t, "infohash_v2"));
    let magnets = join(&|t, _| s(t, "magnet_uri"));
    let ids = join(&|_, h| h.to_owned());
    let comments = join(&|t, _| s(t, "comment"));
    let paths = join(&|t, _| s(t, "content_path"));
    // Keep the menu on screen.
    let (w, h) = web_sys::window().map(|w| (w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1000.0), w.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(800.0))).unwrap_or((1000.0, 800.0));
    let style = if ctx().mobile() { String::new() } else { format!("left: {}px; top: {}px", x.min(w - 260.0).max(4.0), y.min(h - 520.0).max(4.0)) };
    let sel2 = sel.clone();
    let sel3 = sel.clone();
    let sel4 = sel.clone();
    let sel_cat_new = sel.clone();
    let sel_cat_reset = sel.clone();
    let sel_tag_add = sel.clone();
    let sel_tag_clear = sel.clone();
    let sel_queue = sel.clone();
    view! {
        <div class="menu-backdrop" class:sheet=move || ctx().mobile() on:click=move |_| ui.menu.set(None) on:contextmenu=move |ev| { ev.prevent_default(); ui.menu.set(None); }>
            <div class="context-menu" style=style on:click=|ev| ev.stop_propagation()>
                <div class="menu-title ellipsis">{if n == 1 { s(&t, "name") } else { format!("{n} torrents") }}</div>
                {item("Start", act("torrents/start"))}
                {item("Stop", act("torrents/stop"))}
                {item("Force start", { let s = sel.clone(); Box::new(move || ui.act("torrents/setForceStart", s.clone(), vec![("value", "true".into())])) })}
                <div class="menu-sep"></div>
                {item("Remove…", dlg(Dialog::Delete(sel.clone())))}
                <div class="menu-sep"></div>
                {item("Set location…", dlg(Dialog::Location(sel.clone())))}
                {(n == 1).then(|| item("Rename…", dlg(Dialog::Rename(first.clone()))))}
                {(n == 1).then(|| item("Rename files…", dlg(Dialog::RenameFiles(first.clone()))))}
                {item("Edit comment…", dlg(Dialog::Comment(sel.clone())))}
                <Submenu label="Category">
                    {item("New…", dlg(Dialog::Category { edit: None, parent: None, assign: sel_cat_new.clone() }))}
                    {item("Reset", { let s = sel_cat_reset.clone(); Box::new(move || ui.act("torrents/setCategory", s.clone(), vec![("category", String::new())])) })}
                    <div class="menu-sep"></div>
                    {cats.clone().into_iter().map(|c| {
                        let s = sel2.clone();
                        let label = c.clone();
                        view! { <button class="menu-item" on:click=move |ev| { ev.stop_propagation(); ui.menu.set(None); ui.act("torrents/setCategory", s.clone(), vec![("category", c.clone())]); }>{label}</button> }
                    }).collect_view()}
                </Submenu>
                <Submenu label="Tags">
                    {item("Add…", dlg(Dialog::NewTag(sel_tag_add.clone())))}
                    {item("Remove all", { let s = sel_tag_clear.clone(); Box::new(move || ui.act("torrents/removeTags", s.clone(), vec![])) })}
                    <div class="menu-sep"></div>
                    {tags_all.clone().into_iter().map(|tag| {
                        let s = sel3.clone();
                        let has = s.iter().all(|h| ui.store.get(h).is_some_and(|t| tags(&t).contains(&tag)));
                        let label = format!("{} {tag}", if has { "✓" } else { "  " });
                        view! { <button class="menu-item" on:click=move |ev| {
                            ev.stop_propagation(); ui.menu.set(None);
                            ui.act(if has { "torrents/removeTags" } else { "torrents/addTags" }, s.clone(), vec![("tags", tag.clone())]);
                        }>{label}</button> }
                    }).collect_view()}
                </Submenu>
                {item(if all_auto { "✓ Automatic torrent management" } else { "Automatic torrent management" }, { let s = sel.clone(); Box::new(move || ui.act("torrents/setAutoManagement", s.clone(), vec![("enable", (!all_auto).to_string())])) })}
                <div class="menu-sep"></div>
                {item("Limit download rate…", dlg(Dialog::Limit { hashes: sel.clone(), upload: false }))}
                {item("Limit upload rate…", dlg(Dialog::Limit { hashes: sel.clone(), upload: true }))}
                {item("Limit share ratio…", dlg(Dialog::ShareLimits(sel.clone())))}
                {item(if all_super { "✓ Super seeding mode" } else { "Super seeding mode" }, { let s = sel.clone(); Box::new(move || ui.act("torrents/setSuperSeeding", s.clone(), vec![("value", (!all_super).to_string())])) })}
                <div class="menu-sep"></div>
                {item(if all_seq { "✓ Download in sequential order" } else { "Download in sequential order" }, act("torrents/toggleSequentialDownload"))}
                {item(if all_fl { "✓ Download first and last pieces first" } else { "Download first and last pieces first" }, act("torrents/toggleFirstLastPiecePrio"))}
                <div class="menu-sep"></div>
                {item("Force recheck", { let s = sel.clone(); Box::new(move || {
                    if !ui.pref_bool("confirm_torrent_recheck") || confirm("Check these torrents' files again? It can take a while.") { ui.act("torrents/recheck", s.clone(), vec![]); }
                }) })}
                {item("Force reannounce", act("torrents/reannounce"))}
                {queueing.then(|| view! {
                    <Submenu label="Queue">
                        {["torrents/topPrio", "torrents/increasePrio", "torrents/decreasePrio", "torrents/bottomPrio"].into_iter()
                            .zip(["Move to top", "Move up", "Move down", "Move to bottom"])
                            .map(|(path, label)| { let s = sel_queue.clone(); item(label, Box::new(move || ui.act(path, s.clone(), vec![]))) }).collect_view()}
                    </Submenu>
                })}
                <Submenu label="Copy">
                    {item("Name", copy(names.clone()))}
                    {item("Info hash v1", copy(hashes_v1.clone()))}
                    {item("Info hash v2", copy(hashes_v2.clone()))}
                    {item("Magnet link", copy(magnets.clone()))}
                    {item("Torrent ID", copy(ids.clone()))}
                    {item("Comment", copy(comments.clone()))}
                    {item("Content path", copy(paths.clone()))}
                </Submenu>
                {item("Export .torrent", Box::new(move || for h in sel4.clone() { open_url(&format!("/api/qbit/torrents/export?hash={h}")); }))}
            </div>
        </div>
    }
}

#[component]
fn Submenu(label: &'static str, children: ChildrenFn) -> impl IntoView {
    let open = RwSignal::new(false);
    view! {
        <div class="submenu" on:mouseenter=move |_| open.set(true) on:mouseleave=move |_| open.set(false)>
            <button class="menu-item has-sub" on:click=move |ev| { ev.stop_propagation(); open.update(|o| *o = !*o); }>{label}<span class="arrow">"›"</span></button>
            {move || open.get().then(|| view! { <div class="context-menu sub">{children()}</div> })}
        </div>
    }
}

pub fn confirm(message: &str) -> bool {
    web_sys::window().and_then(|w| w.confirm_with_message(message).ok()).unwrap_or(false)
}

pub fn copy_text(text: &str) {
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().clipboard().write_text(text);
        crate::ctx().say("Copied.", true);
    }
}

pub fn open_url(url: &str) {
    if let Some(w) = web_sys::window() {
        let _ = w.open_with_url(url);
    }
}
