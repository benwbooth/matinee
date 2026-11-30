//! The rest of qBittorrent: statistics, the log, search (with plugins),
//! RSS (feeds, articles, auto-download rules), the torrent creator and cookies.

use super::format::*;
use super::store::sleep;
use super::{confirm, open_url, qapi};
use crate::ctx;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Map, Value, json};

/// Asks the Torrents tab to open its Add dialog with this link.
#[derive(Clone, Copy)]
pub struct AddRequest(pub RwSignal<Option<String>>);

fn request_add(link: String) {
    if let Some(AddRequest(sig)) = use_context::<AddRequest>() {
        sig.set(Some(link));
    }
}

fn alive() -> StoredValue<bool> {
    let alive = StoredValue::new(true);
    on_cleanup(move || alive.set_value(false));
    alive
}

#[component]
pub fn Statistics() -> impl IntoView {
    let ss = RwSignal::new(Map::new());
    let build = RwSignal::new(Map::new());
    let version = RwSignal::new(String::new());
    let alive = alive();
    spawn_local(async move {
        if let Ok(Value::Object(b)) = qapi::get("app/buildInfo").await { build.set(b); }
        if let Ok(v) = qapi::get_text("app/version").await { version.set(v); }
        while alive.get_value() {
            if let Ok(d) = qapi::get("sync/maindata?rid=0").await
                && let Some(s) = d.get("server_state").and_then(Value::as_object)
            {
                ss.set(s.clone());
            }
            sleep(2000).await;
        }
    });
    let row = |label: &'static str, v: String| view! { <dt>{label}</dt><dd>{v}</dd> };
    view! {
        <div class="detail-grid padded">
            {move || { let s = ss.get(); view! {
                <dl class="facts card">
                    <h4>"All time"</h4><span></span>
                    {row("Downloaded", bytes(f(&s, "alltime_dl")))}
                    {row("Uploaded", bytes(f(&s, "alltime_ul")))}
                    {row("Share ratio", ratio(f(&s, "global_ratio").max(0.0)))}
                    {row("Wasted this session", bytes(f(&s, "total_wasted_session")))}
                    {row("Connected peers", i(&s, "total_peer_connections").to_string())}
                    {row("Downloaded this session", bytes(f(&s, "dl_info_data")))}
                    {row("Uploaded this session", bytes(f(&s, "up_info_data")))}
                </dl>
                <dl class="facts card">
                    <h4>"Cache and disk"</h4><span></span>
                    {row("Read cache hits", format!("{}%", s.get("read_cache_hits").map(|v| v.to_string().trim_matches('"').to_owned()).unwrap_or_default()))}
                    {row("Total buffer size", bytes(f(&s, "total_buffers_size")))}
                    {row("Write cache overload", format!("{}%", s.get("write_cache_overload").map(|v| v.to_string().trim_matches('"').to_owned()).unwrap_or_default()))}
                    {row("Read cache overload", format!("{}%", s.get("read_cache_overload").map(|v| v.to_string().trim_matches('"').to_owned()).unwrap_or_default()))}
                    {row("Queued I/O jobs", i(&s, "queued_io_jobs").to_string())}
                    {row("Average time in queue", format!("{} ms", i(&s, "average_time_queue")))}
                    {row("Total queued size", bytes(f(&s, "total_queued_size")))}
                </dl>
            }}}
            {move || { let b = build.get(); view! {
                <dl class="facts card">
                    <h4>"About"</h4><span></span>
                    {row("qBittorrent", version.get())}
                    {row("libtorrent", s(&b, "libtorrent"))}
                    {row("Qt", s(&b, "qt"))}
                    {row("Boost", s(&b, "boost"))}
                    {row("OpenSSL", s(&b, "openssl"))}
                    {row("zlib", s(&b, "zlib"))}
                    {row("Platform", format!("{} {}-bit", s(&b, "platform"), i(&b, "bitness")))}
                </dl>
            }}}
        </div>
    }
}

#[component]
pub fn Log() -> impl IntoView {
    let ctx = ctx();
    let lines = RwSignal::new(Vec::<Map<String, Value>>::new());
    let peers = RwSignal::new(false);
    let levels = RwSignal::new([true, true, true, true]);
    let q = RwSignal::new(String::new());
    let alive = alive();
    let load = move || async move {
        let [n, i_, w, c] = levels.get_untracked();
        let path = if peers.get_untracked() { "log/peers".to_owned() } else { format!("log/main?normal={n}&info={i_}&warning={w}&critical={c}") };
        match qapi::get(&path).await {
            Ok(Value::Array(a)) => lines.set(a.into_iter().rev().filter_map(|v| v.as_object().cloned()).collect()),
            Ok(_) => {}
            Err(e) => ctx.fail(e),
        }
    };
    spawn_local(async move {
        while alive.get_value() {
            load().await;
            sleep(3000).await;
        }
    });
    let level_name = |t: i64| match t { 1 => ("Normal", ""), 2 => ("Info", "info"), 4 => ("Warning", "warn"), 8 => ("Critical", "error"), _ => ("", "") };
    view! {
        <div class="padded">
            <div class="filters">
                <div class="segmented">
                    <button class:selected=move || !peers.get() on:click=move |_| { peers.set(false); spawn_local(load()); }>"Messages"</button>
                    <button class:selected=move || peers.get() on:click=move |_| { peers.set(true); spawn_local(load()); }>"Blocked addresses"</button>
                </div>
                {move || (!peers.get()).then(|| ["Normal", "Info", "Warning", "Critical"].into_iter().enumerate().map(|(i, l)| view! {
                    <label class="check"><input type="checkbox" prop:checked=move || levels.get()[i] on:change=move |ev| { let on = event_target_checked(&ev); levels.update(|x| x[i] = on); spawn_local(load()); }/>{l}</label>
                }).collect_view())}
                <input class="grow" type="search" placeholder="Search…" prop:value=move || q.get() on:input=move |ev| q.set(event_target_value(&ev))/>
            </div>
            <div class="card log">
                {move || {
                    let query = q.get().to_lowercase();
                    lines.get().into_iter().filter(|l| query.is_empty() || l.values().any(|v| v.to_string().to_lowercase().contains(&query))).map(|l| {
                        let when = date(i(&l, "timestamp"));
                        if peers.get() {
                            let what = if b(&l, "blocked") { "Blocked" } else { "Banned" };
                            view! { <div class="log-line"><span class="log-time">{when}</span><span class="log-level">{what}</span><span class="log-msg">{format!("{} {}", s(&l, "ip"), s(&l, "reason"))}</span></div> }.into_any()
                        } else {
                            let (name, cls) = level_name(i(&l, "type"));
                            view! { <div class=format!("log-line {cls}")><span class="log-time">{when}</span><span class="log-level">{name}</span><span class="log-msg">{s(&l, "message")}</span></div> }.into_any()
                        }
                    }).collect_view()
                }}
            </div>
        </div>
    }
}

#[component]
pub fn Search() -> impl IntoView {
    let ctx = ctx();
    let plugins = RwSignal::new(Vec::<Map<String, Value>>::new());
    let pattern = RwSignal::new(String::new());
    let category = RwSignal::new("all".to_owned());
    let plugin = RwSignal::new("enabled".to_owned());
    let job = RwSignal::new(None::<i64>);
    let status = RwSignal::new(String::new());
    let results = RwSignal::new(Vec::<Map<String, Value>>::new());
    let total = RwSignal::new(0i64);
    let min_seeds = RwSignal::new(0i64);
    let names_only = RwSignal::new(true);
    let filter = RwSignal::new(String::new());
    let sort = RwSignal::new(("nbSeeders".to_owned(), false));
    let managing = RwSignal::new(false);
    let load_plugins = move || spawn_local(async move {
        if let Ok(Value::Array(a)) = qapi::get("search/plugins").await { plugins.set(a.into_iter().filter_map(|v| v.as_object().cloned()).collect()); }
    });
    load_plugins();
    let alive = alive();
    // Follow the running search.
    Effect::new(move |_| {
        let Some(id) = job.get() else { return };
        spawn_local(async move {
            loop {
                if !alive.get_value() || job.get_untracked() != Some(id) { break; }
                if let Ok(r) = qapi::get(&format!("search/results?id={id}&limit=500&offset=0")).await {
                    total.set(r.get("total").and_then(Value::as_i64).unwrap_or(0));
                    let st = r.get("status").and_then(Value::as_str).unwrap_or_default().to_owned();
                    results.set(r.get("results").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_object().cloned()).collect()).unwrap_or_default());
                    status.set(st.clone());
                    if st == "Stopped" { break; }
                }
                sleep(1500).await;
            }
        });
    });
    let start = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (p, c, pl) = (pattern.get_untracked(), category.get_untracked(), plugin.get_untracked());
        spawn_local(async move {
            if let Some(old) = job.get_untracked() { let _ = qapi::post("search/delete", &[("id", &old.to_string())]).await; }
            match qapi::post("search/start", &[("pattern", &p), ("category", &c), ("plugins", &pl)]).await {
                Ok(text) => { results.set(Vec::new()); job.set(serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("id").and_then(Value::as_i64))); }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let stop = move |_| if let Some(id) = job.get_untracked() { spawn_local(async move { let _ = qapi::post("search/stop", &[("id", &id.to_string())]).await; }); };
    let categories = move || {
        let mut cats = vec![("all".to_owned(), "All categories".to_owned())];
        for p in plugins.get().iter().filter(|p| b(p, "enabled")) {
            for c in p.get("supportedCategories").and_then(Value::as_array).into_iter().flatten() {
                let id = c.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
                if !cats.iter().any(|(x, _)| *x == id) { cats.push((id, c.get("name").and_then(Value::as_str).unwrap_or_default().to_owned())); }
            }
        }
        cats
    };
    let shown = move || {
        let q = filter.get().to_lowercase();
        let (key, asc) = sort.get();
        let mut rows: Vec<Map<String, Value>> = results.get().into_iter()
            .filter(|r| i(r, "nbSeeders") >= min_seeds.get())
            .filter(|r| q.is_empty() || (if names_only.get() { s(r, "fileName") } else { format!("{} {}", s(r, "fileName"), s(r, "engineName")) }).to_lowercase().contains(&q))
            .collect();
        rows.sort_by(|a, b| {
            let o = match key.as_str() { "fileName" | "engineName" => s(a, &key).to_lowercase().cmp(&s(b, &key).to_lowercase()), _ => f(a, &key).partial_cmp(&f(b, &key)).unwrap_or(std::cmp::Ordering::Equal) };
            if asc { o } else { o.reverse() }
        });
        rows
    };
    let th = move |key: &'static str, label: &'static str| view! {
        <th class="sortable" on:click=move |_| sort.update(|(k, a)| if *k == key { *a = !*a } else { *k = key.into(); *a = false })>{label}{move || (sort.get().0 == key).then(|| if sort.get().1 { " ▲" } else { " ▼" })}</th>
    };
    view! {
        <div class="padded">
            <form class="row wrap" on:submit=start>
                <input class="grow" type="search" placeholder="Search torrent sites…" prop:value=move || pattern.get() on:input=move |ev| pattern.set(event_target_value(&ev))/>
                <select on:change=move |ev| category.set(event_target_value(&ev))>
                    {move || categories().into_iter().map(|(v, l)| view! { <option value=v>{l}</option> }).collect_view()}
                </select>
                <select on:change=move |ev| plugin.set(event_target_value(&ev))>
                    <option value="enabled">"Enabled plugins"</option>
                    <option value="all">"All plugins"</option>
                    {move || plugins.get().into_iter().map(|p| view! { <option value=s(&p, "name")>{s(&p, "fullName")}</option> }).collect_view()}
                </select>
                <button class="primary">"Search"</button>
                {move || (status.get() == "Running").then(|| view! { <button type="button" on:click=stop>"Stop"</button> })}
                <button type="button" class="ghost" on:click=move |_| managing.update(|m| *m = !*m)>"Plugins…"</button>
            </form>
            {move || managing.get().then(|| view! { <Plugins plugins=plugins reload=Callback::new(move |_| load_plugins())/> })}
            <div class="filters">
                <input type="search" placeholder="Filter results…" prop:value=move || filter.get() on:input=move |ev| filter.set(event_target_value(&ev))/>
                <label class="check"><input type="checkbox" prop:checked=move || names_only.get() on:change=move |ev| names_only.set(event_target_checked(&ev))/>"Names only"</label>
                <label>"Min seeds"<input type="number" min="0" class="narrow-num" prop:value=move || min_seeds.get().to_string() on:input=move |ev| min_seeds.set(event_target_value(&ev).parse().unwrap_or(0))/></label>
                <span class="muted small">{move || if job.get().is_some() { format!("{} results · {}", total.get(), status.get()) } else { String::new() }}</span>
            </div>
            <table class="mini-table">
                <thead><tr>{th("fileName", "Name")}{th("fileSize", "Size")}{th("nbSeeders", "Seeds")}{th("nbLeechers", "Peers")}{th("engineName", "Site")}{th("pubDate", "Published")}<th></th></tr></thead>
                <tbody>
                    {move || shown().into_iter().map(|r| {
                        let link = s(&r, "fileUrl");
                        let page = s(&r, "descrLink");
                        view! { <tr>
                            <td class="ellipsis wide" title=s(&r, "fileName")>{s(&r, "fileName")}</td>
                            <td>{bytes(f(&r, "fileSize"))}</td><td>{i(&r, "nbSeeders")}</td><td>{i(&r, "nbLeechers")}</td>
                            <td>{s(&r, "engineName")}</td><td>{date(i(&r, "pubDate"))}</td>
                            <td class="nowrap">
                                <button class="ghost mini" title="Add this torrent" on:click=move |_| request_add(link.clone())>"Add"</button>
                                {(!page.is_empty()).then(|| { let p = page.clone(); view! { <button class="ghost mini" title="Open its page" on:click=move |_| open_url(&p)>"↗"</button> } })}
                            </td>
                        </tr> }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }
}

#[component]
fn Plugins(plugins: RwSignal<Vec<Map<String, Value>>>, reload: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let url = RwSignal::new(String::new());
    let run = move |path: &'static str, form: Vec<(&'static str, String)>| spawn_local(async move {
        let f: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        match qapi::post(path, &f).await { Ok(_) => reload.run(()), Err(e) => ctx.fail(e) }
    });
    view! {
        <div class="card">
            <h3>"Search plugins"</h3>
            <p class="hint">"Plugins need Python in qBittorrent's container. Matinee's own indexers (phase 6) replace them."</p>
            <ul class="list">
                {move || plugins.get().into_iter().map(|p| {
                    let (n1, n2) = (s(&p, "name"), s(&p, "name"));
                    let on = b(&p, "enabled");
                    view! { <li>
                        <div class="grow"><div>{s(&p, "fullName")}</div><div class="muted small">{format!("{} · v{} · {}", s(&p, "name"), s(&p, "version"), s(&p, "url"))}</div></div>
                        <label class="check"><input type="checkbox" prop:checked=on on:change=move |ev| run("search/enablePlugin", vec![("names", n1.clone()), ("enable", event_target_checked(&ev).to_string())])/>"On"</label>
                        <button class="ghost danger" on:click=move |_| { if confirm("Uninstall this plugin?") { run("search/uninstallPlugin", vec![("names", n2.clone())]) } }>"Uninstall"</button>
                    </li> }
                }).collect_view()}
            </ul>
            <div class="row">
                <input class="grow" placeholder="Plugin URL (.py)" prop:value=move || url.get() on:input=move |ev| url.set(event_target_value(&ev))/>
                <button on:click=move |_| run("search/installPlugin", vec![("sources", url.get_untracked())])>"Install"</button>
                <button on:click=move |_| run("search/updatePlugins", vec![])>"Update all"</button>
            </div>
        </div>
    }
}

/// One RSS feed with its place in the folder tree.
#[derive(Clone, PartialEq)]
struct Feed {
    path: String,
    uid: String,
    url: String,
    title: String,
    loading: bool,
    error: bool,
    articles: Vec<Map<String, Value>>,
}

fn flatten(prefix: &str, items: &Map<String, Value>, feeds: &mut Vec<Feed>, folders: &mut Vec<String>) {
    for (name, v) in items {
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}\\{name}") };
        let Some(o) = v.as_object() else { continue };
        if o.contains_key("url") {
            feeds.push(Feed {
                path,
                uid: s(o, "uid"),
                url: s(o, "url"),
                title: s(o, "title"),
                loading: b(o, "isLoading"),
                error: b(o, "hasError"),
                articles: o.get("articles").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_object().cloned()).collect()).unwrap_or_default(),
            });
        } else {
            folders.push(path.clone());
            flatten(&path, o, feeds, folders);
        }
    }
}

#[component]
pub fn Rss() -> impl IntoView {
    let ctx = ctx();
    let feeds = RwSignal::new(Vec::<Feed>::new());
    let folders = RwSignal::new(Vec::<String>::new());
    let selected = RwSignal::new(None::<String>);
    let article = RwSignal::new(None::<Map<String, Value>>);
    let rules_open = RwSignal::new(false);
    let alive = alive();
    let load = move || async move {
        if let Ok(Value::Object(items)) = qapi::get("rss/items?withData=true").await {
            let (mut fs, mut ds) = (Vec::new(), Vec::new());
            flatten("", &items, &mut fs, &mut ds);
            feeds.set(fs);
            folders.set(ds);
        }
    };
    spawn_local(async move { while alive.get_value() { load().await; sleep(10_000).await; } });
    let act = move |path: &'static str, form: Vec<(&'static str, String)>| spawn_local(async move {
        let f: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        match qapi::post(path, &f).await { Ok(_) => load().await, Err(e) => ctx.fail(e) }
    });
    let prompt = |msg: &str, def: &str| web_sys::window().and_then(|w| w.prompt_with_message_and_default(msg, def).ok().flatten()).filter(|s| !s.trim().is_empty());
    let unread = |f: &Feed| f.articles.iter().filter(|a| !b(a, "isRead")).count();
    let articles = move || {
        let sel = selected.get();
        let mut list: Vec<(String, Map<String, Value>)> = feeds.get().into_iter()
            .filter(|f| sel.as_ref().is_none_or(|p| f.path == *p || f.path.starts_with(&format!("{p}\\"))))
            .flat_map(|f| { let p = f.path.clone(); f.articles.into_iter().map(move |a| (p.clone(), a)) })
            .collect();
        list.sort_by(|a, b| s(&b.1, "date").cmp(&s(&a.1, "date")));
        list
    };
    view! {
        <div class="padded">
            <div class="row wrap">
                <button class="primary" on:click=move |_| { if let Some(url) = prompt("Feed URL", "") {
                    let path = selected.get_untracked().filter(|p| folders.with_untracked(|f| f.contains(p))).map(|p| format!("{p}\\")).unwrap_or_default();
                    act("rss/addFeed", vec![("url", url), ("path", path)]);
                } }>"Add feed"</button>
                <button on:click=move |_| { if let Some(name) = prompt("Folder name", "") { act("rss/addFolder", vec![("path", name)]) } }>"New folder"</button>
                <button on:click=move |_| act("rss/refreshItem", vec![("itemPath", selected.get_untracked().unwrap_or_default())])>"Refresh"</button>
                <button on:click=move |_| act("rss/markAsRead", vec![("itemPath", selected.get_untracked().unwrap_or_default())])>"Mark all read"</button>
                {move || selected.get().map(|p| { let (p1, p2, p3) = (p.clone(), p.clone(), p.clone()); view! {
                    <button on:click=move |_| { if let Some(dest) = prompt("Rename or move to (folder\\name)", &p1) { act("rss/moveItem", vec![("itemPath", p1.clone()), ("destPath", dest)]); selected.set(None); } }>"Rename / move"</button>
                    <button on:click=move |_| { if let Some(url) = prompt("Feed URL", &feeds.with_untracked(|f| f.iter().find(|x| x.path == p2).map(|x| x.url.clone()).unwrap_or_default())) { act("rss/setFeedURL", vec![("path", p2.clone()), ("url", url)]) } }>"Change URL"</button>
                    <button class="danger" on:click=move |_| { if confirm(&format!("Remove {p3}?")) { act("rss/removeItem", vec![("path", p3.clone())]); selected.set(None); } }>"Remove"</button>
                } })}
                <span class="grow"></span>
                <button on:click=move |_| rules_open.update(|r| *r = !*r)>{move || if rules_open.get() { "Back to feeds" } else { "Download rules…" }}</button>
            </div>
            {move || if rules_open.get() { view! { <Rules feeds=feeds/> }.into_any() } else { view! {
                <div class="rss-layout">
                    <aside class="rss-tree">
                        <button class="filter-item" class:active=move || selected.get().is_none() on:click=move |_| selected.set(None)>
                            <span class="grow">"Unread"</span><span class="badge">{move || feeds.with(|fs| fs.iter().map(unread).sum::<usize>())}</span>
                        </button>
                        {move || folders.get().into_iter().map(|d| { let (d1, d2) = (d.clone(), d.clone()); view! {
                            <button class="filter-item" class:active=move || selected.get().as_deref() == Some(d1.as_str()) on:click=move |_| selected.set(Some(d2.clone()))>{format!("📁 {}", d.replace('\\', " / "))}</button>
                        } }).collect_view()}
                        {move || feeds.get().into_iter().map(|f| { let (p1, p2) = (f.path.clone(), f.path.clone()); let n = unread(&f); view! {
                            <button class="filter-item" class:active=move || selected.get().as_deref() == Some(p1.as_str()) on:click=move |_| selected.set(Some(p2.clone())) title=f.url.clone()>
                                <span class="grow ellipsis">{if f.loading { "⟳ " } else if f.error { "⚠ " } else { "" }}{if f.title.is_empty() { f.path.clone() } else { f.path.clone() }}</span><span class="badge">{n}</span>
                            </button>
                        } }).collect_view()}
                    </aside>
                    <div class="rss-articles">
                        {move || articles().into_iter().map(|(path, a)| {
                            let a2 = a.clone();
                            let (path2, id) = (path.clone(), s(&a, "id"));
                            view! { <button class="article" class:unread=!b(&a, "isRead") on:click=move |_| {
                                article.set(Some(a2.clone()));
                                act("rss/markAsRead", vec![("itemPath", path2.clone()), ("articleId", id.clone())]);
                            }>
                                <span class="ellipsis">{s(&a, "title")}</span><span class="muted small">{s(&a, "date")}</span>
                            </button> }
                        }).collect_view()}
                    </div>
                    <div class="rss-article">
                        {move || article.get().map(|a| {
                            let torrent = s(&a, "torrentURL");
                            let link = s(&a, "link");
                            view! {
                                <h3>{s(&a, "title")}</h3>
                                <p class="muted small">{s(&a, "date")}</p>
                                <div class="row">
                                    {(!torrent.is_empty()).then(|| { let t = torrent.clone(); view! { <button class="primary" on:click=move |_| request_add(t.clone())>"Download"</button> } })}
                                    {(!link.is_empty()).then(|| { let l = link.clone(); view! { <button on:click=move |_| open_url(&l)>"Open link"</button> } })}
                                </div>
                                <p class="article-text">{strip_html(&s(&a, "description"))}</p>
                            }
                        })}
                    </div>
                </div>
            }.into_any() }}
        </div>
    }
}

fn strip_html(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c { '<' => in_tag = true, '>' => { in_tag = false; out.push(' '); } c if !in_tag => out.push(c), _ => {} }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[component]
fn Rules(feeds: RwSignal<Vec<Feed>>) -> impl IntoView {
    let ctx = ctx();
    let rules = RwSignal::new(Map::<String, Value>::new());
    let current = RwSignal::new(None::<String>);
    let def = RwSignal::new(Map::<String, Value>::new());
    let matches = RwSignal::new(Map::<String, Value>::new());
    let load = move || spawn_local(async move { if let Ok(Value::Object(r)) = qapi::get("rss/rules").await { rules.set(r); } });
    load();
    let pick = move |name: String| {
        def.set(rules.with_untracked(|r| r.get(&name).and_then(Value::as_object).cloned()).unwrap_or_default());
        current.set(Some(name.clone()));
        spawn_local(async move { if let Ok(Value::Object(m)) = qapi::get(&format!("rss/matchingArticles?ruleName={}", qapi::enc(&name))).await { matches.set(m); } });
    };
    let save = move |_| {
        let Some(name) = current.get_untracked() else { return };
        let d = Value::Object(def.get_untracked());
        spawn_local(async move {
            match qapi::post("rss/setRule", &[("ruleName", &name), ("ruleDef", &d.to_string())]).await {
                Ok(_) => { ctx.say("Rule saved.", true); load(); if let Ok(Value::Object(m)) = qapi::get(&format!("rss/matchingArticles?ruleName={}", qapi::enc(&name))).await { matches.set(m); } }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let text = move |k: &'static str| view! { <input prop:value=move || def.with(|d| s(d, k)) on:input=move |ev| def.update(|d| { d.insert(k.into(), json!(event_target_value(&ev))); })/> };
    let check = move |k: &'static str, label: &'static str| view! { <label class="check"><input type="checkbox" prop:checked=move || def.with(|d| b(d, k)) on:change=move |ev| def.update(|d| { d.insert(k.into(), json!(event_target_checked(&ev))); })/>{label}</label> };
    let param = move |k: &'static str| def.with(|d| d.get("torrentParams").and_then(|p| p.get(k)).and_then(Value::as_str).unwrap_or_default().to_owned());
    let set_param = move |k: &'static str, v: Value| def.update(|d| {
        let p = d.entry("torrentParams").or_insert_with(|| json!({}));
        if let Some(o) = p.as_object_mut() { o.insert(k.into(), v); }
    });
    view! {
        <div class="rules-layout">
            <aside class="rss-tree">
                <button class="primary" on:click=move |_| { if let Some(n) = web_sys::window().and_then(|w| w.prompt_with_message("Rule name").ok().flatten()).filter(|n| !n.trim().is_empty()) {
                    spawn_local(async move { let _ = qapi::post("rss/setRule", &[("ruleName", &n), ("ruleDef", "{\"enabled\":true}")]).await; load(); pick(n); });
                } }>"New rule"</button>
                {move || rules.get().into_iter().map(|(name, r)| { let (n1, n2) = (name.clone(), name.clone()); view! {
                    <button class="filter-item" class:active=move || current.get().as_deref() == Some(n1.as_str()) on:click=move |_| pick(n2.clone())>
                        <span class="grow">{name.clone()}</span>{(!r.get("enabled").and_then(Value::as_bool).unwrap_or(false)).then_some(" (off)")}
                    </button>
                } }).collect_view()}
            </aside>
            {move || current.get().map(|name| { let (n1, n2) = (name.clone(), name.clone()); view! {
                <div class="rule-form">
                    <div class="row"><h3 class="grow">{name.clone()}</h3>
                        <button class="ghost" on:click=move |_| { if let Some(new) = web_sys::window().and_then(|w| w.prompt_with_message_and_default("New name", &n1).ok().flatten()) {
                            let old = n1.clone(); spawn_local(async move { let _ = qapi::post("rss/renameRule", &[("ruleName", &old), ("newRuleName", &new)]).await; load(); current.set(Some(new)); });
                        } }>"Rename"</button>
                        <button class="ghost danger" on:click=move |_| { if confirm("Delete this rule?") { let n = n2.clone(); spawn_local(async move { let _ = qapi::post("rss/removeRule", &[("ruleName", &n)]).await; current.set(None); load(); }); } }>"Delete"</button>
                    </div>
                    {check("enabled", "Use this rule")}
                    {check("useRegex", "Use regular expressions")}
                    <label>"Must contain"{text("mustContain")}</label>
                    <label>"Must not contain"{text("mustNotContain")}</label>
                    <label>"Episode filter"{text("episodeFilter")}</label>
                    <p class="hint">"e.g. 1x2;8-15;5;30-; (seasons and episodes)"</p>
                    {check("smartFilter", "Smart episode filter (skip episodes already downloaded)")}
                    <label>"Ignore matches for (days, 0 = never)"<input type="number" min="0" prop:value=move || def.with(|d| i(d, "ignoreDays")).to_string() on:input=move |ev| def.update(|d| { d.insert("ignoreDays".into(), json!(event_target_value(&ev).parse::<i64>().unwrap_or(0))); })/></label>
                    <div class="grid2">
                        <label>"Category"<input prop:value=move || param("category") on:input=move |ev| set_param("category", json!(event_target_value(&ev)))/></label>
                        <label>"Save to"<input prop:value=move || param("save_path") on:input=move |ev| set_param("save_path", json!(event_target_value(&ev)))/></label>
                    </div>
                    <label>"Add torrents"
                        <select on:change=move |ev| def.update(|d| { d.insert("addPaused".into(), match event_target_value(&ev).as_str() { "stopped" => json!(true), "started" => json!(false), _ => Value::Null }); })>
                            <option value="default" selected=move || def.with(|d| d.get("addPaused").is_none_or(Value::is_null))>"As the global setting says"</option>
                            <option value="started" selected=move || def.with(|d| d.get("addPaused") == Some(&json!(false)))>"Started"</option>
                            <option value="stopped" selected=move || def.with(|d| d.get("addPaused") == Some(&json!(true)))>"Stopped"</option>
                        </select>
                    </label>
                    <h4>"Apply to feeds"</h4>
                    {move || feeds.get().into_iter().map(|f| { let (u1, u2) = (f.url.clone(), f.url.clone()); view! {
                        <label class="check"><input type="checkbox" prop:checked=move || def.with(|d| d.get("affectedFeeds").and_then(Value::as_array).is_some_and(|a| a.iter().any(|x| x.as_str() == Some(u1.as_str()))))
                            on:change=move |ev| { let on = event_target_checked(&ev); let u = u2.clone(); def.update(|d| {
                                let list = d.entry("affectedFeeds").or_insert_with(|| json!([]));
                                if let Some(a) = list.as_array_mut() { a.retain(|x| x.as_str() != Some(u.as_str())); if on { a.push(json!(u)); } }
                            }); }/>{f.path.clone()}</label>
                    } }).collect_view()}
                    <p class="muted small">{move || def.with(|d| { let m = s(d, "lastMatch"); if m.is_empty() { "Never matched yet".to_owned() } else { format!("Last match: {m}") } })}</p>
                    <div class="row"><button class="primary" on:click=save>"Save rule"</button></div>
                    <h4>"Matching articles"</h4>
                    {move || matches.get().into_iter().map(|(feed, list)| view! {
                        <div class="small"><b>{feed}</b>
                            {list.as_array().cloned().unwrap_or_default().into_iter().map(|t| view! { <div class="muted">{t.as_str().unwrap_or_default().to_owned()}</div> }).collect_view()}
                        </div>
                    }).collect_view()}
                </div>
            } })}
        </div>
    }
}

#[component]
pub fn Creator() -> impl IntoView {
    let ctx = ctx();
    let source = RwSignal::new(String::new());
    let format = RwSignal::new("hybrid".to_owned());
    let piece = RwSignal::new(0i64);
    let private = RwSignal::new(false);
    let seed = RwSignal::new(false);
    let trackers = RwSignal::new(String::new());
    let seeds = RwSignal::new(String::new());
    let comment = RwSignal::new(String::new());
    let src_tag = RwSignal::new(String::new());
    let tasks = RwSignal::new(Vec::<Map<String, Value>>::new());
    let alive = alive();
    spawn_local(async move { while alive.get_value() {
        if let Ok(Value::Array(a)) = qapi::get("torrentcreator/status").await { tasks.set(a.into_iter().filter_map(|v| v.as_object().cloned()).collect()); }
        sleep(2000).await;
    } });
    let create = move |_| spawn_local(async move {
        let (src, fmt, pc, pr, sd, tr, ws, cm, st) = (source.get_untracked(), format.get_untracked(), piece.get_untracked().to_string(), private.get_untracked().to_string(), seed.get_untracked().to_string(), trackers.get_untracked(), seeds.get_untracked().replace('\n', "|"), comment.get_untracked(), src_tag.get_untracked());
        match qapi::post("torrentcreator/addTask", &[("sourcePath", &src), ("format", &fmt), ("pieceSize", &pc), ("private", &pr), ("startSeeding", &sd), ("trackers", &tr.replace('\n', "|")), ("urlSeeds", &ws), ("comment", &cm), ("source", &st)]).await {
            Ok(_) => ctx.say("Creating the torrent…", true),
            Err(e) => ctx.fail(e),
        }
    });
    view! {
        <div class="padded creator">
            <div class="card">
                <h3>"Make a torrent"</h3>
                <label>"File or folder (inside qBittorrent's container)"</label>
                <super::dialogs::PathInput value=source/>
                <div class="grid2">
                    <label>"Format"<select on:change=move |ev| format.set(event_target_value(&ev))>
                        <option value="hybrid">"Hybrid (v1 + v2)"</option><option value="v1">"v1"</option><option value="v2">"v2"</option></select></label>
                    <label>"Piece size"<select on:change=move |ev| piece.set(event_target_value(&ev).parse().unwrap_or(0))>
                        <option value="0">"Automatic"</option>
                        {(14..=27).map(|p| view! { <option value=(1i64 << p).to_string()>{bytes((1i64 << p) as f64)}</option> }).collect_view()}
                    </select></label>
                </div>
                <label class="check"><input type="checkbox" prop:checked=move || private.get() on:change=move |ev| private.set(event_target_checked(&ev))/>"Private (no DHT or peer exchange)"</label>
                <label class="check"><input type="checkbox" prop:checked=move || seed.get() on:change=move |ev| seed.set(event_target_checked(&ev))/>"Start seeding it"</label>
                <label>"Trackers (one per line, blank line for a new tier)"<textarea rows="3" prop:value=move || trackers.get() on:input=move |ev| trackers.set(event_target_value(&ev))></textarea></label>
                <label>"Web seeds (one per line)"<textarea rows="2" prop:value=move || seeds.get() on:input=move |ev| seeds.set(event_target_value(&ev))></textarea></label>
                <div class="grid2">
                    <label>"Comment"<input prop:value=move || comment.get() on:input=move |ev| comment.set(event_target_value(&ev))/></label>
                    <label>"Source"<input prop:value=move || src_tag.get() on:input=move |ev| src_tag.set(event_target_value(&ev))/></label>
                </div>
                <div class="row"><button class="primary" on:click=create>"Create"</button></div>
            </div>
            <div class="card">
                <h3>"Made here"</h3>
                <ul class="list">
                    {move || tasks.get().into_iter().map(|t| {
                        let id = s(&t, "taskID");
                        let (id1, id2) = (id.clone(), id.clone());
                        let done = s(&t, "status") == "Finished";
                        view! { <li>
                            <div class="grow"><div class="ellipsis">{s(&t, "sourcePath")}</div>
                                <div class="muted small">{format!("{} · {} · {}", s(&t, "status"), s(&t, "format"), s(&t, "timeAdded"))}{let e = s(&t, "errorMessage"); (!e.is_empty()).then(|| format!(" · {e}"))}</div></div>
                            {done.then(|| view! { <button class="ghost" on:click=move |_| open_url(&format!("/api/qbit/torrentcreator/torrentFile?taskID={id1}"))>"Download .torrent"</button> })}
                            <button class="ghost danger" on:click=move |_| { let id = id2.clone(); spawn_local(async move { let _ = qapi::post("torrentcreator/deleteTask", &[("taskID", &id)]).await; }); }>"Remove"</button>
                        </li> }
                    }).collect_view()}
                </ul>
            </div>
        </div>
    }
}

#[component]
pub fn Cookies() -> impl IntoView {
    let ctx = ctx();
    let cookies = RwSignal::new(Vec::<Map<String, Value>>::new());
    spawn_local(async move { if let Ok(Value::Array(a)) = qapi::get("app/cookies").await { cookies.set(a.into_iter().filter_map(|v| v.as_object().cloned()).collect()); } });
    let field = move |idx: usize, k: &'static str| view! {
        <input prop:value=move || cookies.with(|c| c.get(idx).map(|x| x.get(k).map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string())).unwrap_or_default()).unwrap_or_default())
            on:input=move |ev| { let v = event_target_value(&ev); cookies.update(|c| if let Some(x) = c.get_mut(idx) { x.insert(k.into(), if k == "expirationDate" { json!(v.parse::<i64>().unwrap_or(0)) } else { json!(v) }); }); }/>
    };
    let save = move |_| spawn_local(async move {
        let list = Value::Array(cookies.get_untracked().into_iter().map(Value::Object).collect());
        match qapi::post("app/setCookies", &[("cookies", &list.to_string())]).await { Ok(_) => ctx.say("Saved.", true), Err(e) => ctx.fail(e) }
    });
    view! {
        <div class="padded">
            <p class="hint">"Cookies qBittorrent sends when it downloads .torrent files or RSS feeds (for private trackers)."</p>
            <table class="mini-table">
                <thead><tr><th>"Domain"</th><th>"Path"</th><th>"Name"</th><th>"Value"</th><th>"Expires (Unix time)"</th><th></th></tr></thead>
                <tbody>
                    {move || (0..cookies.with(|c| c.len())).map(|idx| view! { <tr>
                        <td>{field(idx, "domain")}</td><td>{field(idx, "path")}</td><td>{field(idx, "name")}</td><td>{field(idx, "value")}</td><td>{field(idx, "expirationDate")}</td>
                        <td><button class="ghost mini danger" on:click=move |_| cookies.update(|c| { c.remove(idx); })>"×"</button></td>
                    </tr> }).collect_view()}
                </tbody>
            </table>
            <div class="row">
                <button on:click=move |_| cookies.update(|c| c.push(Map::from_iter([("domain".into(), json!("")), ("path".into(), json!("/")), ("name".into(), json!("")), ("value".into(), json!("")), ("expirationDate".into(), json!(0))])))>"Add cookie"</button>
                <button class="primary" on:click=save>"Save"</button>
            </div>
        </div>
    }
}
