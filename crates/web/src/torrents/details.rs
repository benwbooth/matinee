//! The detail panel for one torrent: General (with the piece map), Trackers,
//! Peers, Web seeds and Content.

use super::format::*;
use super::store::sleep;
use super::{Dialog, copy_text, qapi, ui};
use crate::ctx;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Map, Value};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Trackers,
    Peers,
    WebSeeds,
    Content,
}

/// Re-fetch `load` every couple of seconds while `alive`.
fn poll(load: impl Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()>>> + 'static) {
    let alive = StoredValue::new(true);
    on_cleanup(move || alive.set_value(false));
    spawn_local(async move {
        while alive.get_value() {
            load().await;
            sleep(2000).await;
        }
    });
}

#[component]
pub fn Details(hash: String) -> impl IntoView {
    let ui = ui();
    let tab = RwSignal::new(Tab::General);
    let name = {
        let h = hash.clone();
        move || ui.store.torrents.with(|m| m.get(&h).map(|s| s.with(|t| s0(t, "name")))).unwrap_or_default()
    };
    let tabs = [(Tab::General, "General"), (Tab::Trackers, "Trackers"), (Tab::Peers, "Peers"), (Tab::WebSeeds, "Web seeds"), (Tab::Content, "Content")];
    view! {
        <section class="details" class:sheet=move || ctx().mobile() on:click=|ev| ev.stop_propagation()>
            <header class="details-head">
                <div class="tabs">
                    {tabs.into_iter().map(|(t, l)| view! {
                        <button class:active=move || tab.get() == t on:click=move |_| tab.set(t)>{l}</button>
                    }).collect_view()}
                </div>
                <span class="grow ellipsis muted small">{name}</span>
                <button class="ghost" title="Close" on:click=move |_| ui.focus.set(None)>"✕"</button>
            </header>
            <div class="details-body">
                {move || {
                    let h = hash.clone();
                    match tab.get() {
                        Tab::General => view! { <General hash=h/> }.into_any(),
                        Tab::Trackers => view! { <Trackers hash=h/> }.into_any(),
                        Tab::Peers => view! { <Peers hash=h/> }.into_any(),
                        Tab::WebSeeds => view! { <WebSeeds hash=h/> }.into_any(),
                        Tab::Content => view! { <Content hash=h/> }.into_any(),
                    }
                }}
            </div>
        </section>
    }
}

fn s0(t: &T, k: &str) -> String {
    s(t, k)
}

#[component]
fn General(hash: String) -> impl IntoView {
    let props = RwSignal::new(Map::new());
    let pieces = RwSignal::new(Vec::<u8>::new());
    let h = hash.clone();
    poll(move || {
        let h = h.clone();
        Box::pin(async move {
            if let Ok(Value::Object(p)) = qapi::get(&format!("torrents/properties?hash={h}")).await {
                props.set(p);
            }
            if let Ok(Value::Array(a)) = qapi::get(&format!("torrents/pieceStates?hash={h}")).await {
                pieces.set(a.iter().map(|v| v.as_u64().unwrap_or(0) as u8).collect());
            }
        })
    });
    let ui = ui();
    let t = {
        let h = hash.clone();
        move || ui.store.get(&h).unwrap_or_default()
    };
    let row = |label: &'static str, value: String| view! { <dt>{label}</dt><dd>{value}</dd> };
    view! {
        <PieceMap pieces=pieces/>
        {move || {
            let p = props.get();
            let t = t();
            let have = pieces.with(|ps| ps.iter().filter(|x| **x == 2).count());
            view! {
                <div class="detail-grid">
                    <dl class="facts">
                        <h4>"Transfer"</h4><span></span>
                        {row("Progress", percent(f(&t, "progress")))}
                        {row("Time active", format!("{} (seeding {})", duration(i(&p, "time_elapsed")), duration(i(&p, "seeding_time"))))}
                        {row("ETA", if is_completed(&t) { "—".into() } else { duration(i(&p, "eta")) })}
                        {row("Connections", format!("{} (limit {})", i(&p, "nb_connections"), i(&p, "nb_connections_limit")))}
                        {row("Downloaded", format!("{} (this session {})", bytes(f(&p, "total_downloaded")), bytes(f(&p, "total_downloaded_session"))))}
                        {row("Uploaded", format!("{} (this session {})", bytes(f(&p, "total_uploaded")), bytes(f(&p, "total_uploaded_session"))))}
                        {row("Seeds", format!("{} of {}", i(&p, "seeds"), i(&p, "seeds_total")))}
                        {row("Peers", format!("{} of {}", i(&p, "peers"), i(&p, "peers_total")))}
                        {row("Download speed", format!("{} (average {})", speed(f(&p, "dl_speed")), speed(f(&p, "dl_speed_avg"))))}
                        {row("Upload speed", format!("{} (average {})", speed(f(&p, "up_speed")), speed(f(&p, "up_speed_avg"))))}
                        {row("Download limit", limit(f(&p, "dl_limit")))}
                        {row("Upload limit", limit(f(&p, "up_limit")))}
                        {row("Wasted", bytes(f(&p, "total_wasted")))}
                        {row("Share ratio", ratio(f(&p, "share_ratio")))}
                        {row("Popularity", ratio(f(&p, "popularity")))}
                        {row("Availability", match f(&t, "availability") { a if a < 0.0 => "—".into(), a => format!("{a:.3}") })}
                        {row("Reannounce in", duration(i(&p, "reannounce")))}
                        {row("Last seen complete", date(i(&p, "last_seen")))}
                    </dl>
                    <dl class="facts">
                        <h4>"Information"</h4><span></span>
                        {row("Total size", bytes(f(&p, "total_size")))}
                        {row("Pieces", format!("{} × {} (have {have})", i(&p, "pieces_num"), bytes(f(&p, "piece_size"))))}
                        {row("Created by", s(&p, "created_by"))}
                        {row("Created on", date(i(&p, "creation_date")))}
                        {row("Added on", date(i(&p, "addition_date")))}
                        {row("Completed on", date(i(&p, "completion_date")))}
                        {row("Private", if b(&p, "is_private") || b(&t, "private") { "Yes".into() } else { "No".into() })}
                        <dt>"Info hash v1"</dt><dd class="selectable mono">{s(&p, "infohash_v1")}</dd>
                        <dt>"Info hash v2"</dt><dd class="selectable mono">{let v = s(&p, "infohash_v2"); if v.is_empty() { "—".into() } else { v }}</dd>
                        <dt>"Save path"</dt><dd class="selectable">{s(&p, "save_path")}</dd>
                        {(!s(&p, "download_path").is_empty()).then(|| view! { <dt>"Incomplete path"</dt><dd class="selectable">{s(&p, "download_path")}</dd> })}
                        <dt>"Comment"</dt><dd class="selectable">{linkify(&s(&p, "comment"))}</dd>
                    </dl>
                </div>
            }
        }}
    }
}

fn linkify(text: &str) -> AnyView {
    if text.starts_with("http://") || text.starts_with("https://") {
        let (href, label) = (text.to_owned(), text.to_owned());
        view! { <a href=href target="_blank" rel="noopener noreferrer">{label}</a> }.into_any()
    } else {
        text.to_owned().into_any()
    }
}

/// Downloaded / downloading / missing pieces, squeezed into a fixed number of
/// segments.
#[component]
pub fn PieceMap(pieces: RwSignal<Vec<u8>>) -> impl IntoView {
    const BINS: usize = 240;
    view! {
        <div class="piece-map" title="Pieces: bright = have, striped = downloading, dark = missing">
            {move || {
                let p = pieces.get();
                if p.is_empty() { return ().into_any(); }
                let bins = BINS.min(p.len());
                (0..bins).map(|b| {
                    let lo = b * p.len() / bins;
                    let hi = ((b + 1) * p.len() / bins).max(lo + 1);
                    let slice = &p[lo..hi];
                    let have = slice.iter().filter(|x| **x == 2).count() as f64 / slice.len() as f64;
                    let busy = slice.contains(&1);
                    let cls = if busy { "seg busy" } else { "seg" };
                    view! { <span class=cls style=format!("opacity: {:.2}", 0.15 + have * 0.85)></span> }
                }).collect_view().into_any()
            }}
        </div>
    }
}

fn tracker_status(code: i64) -> (&'static str, &'static str) {
    match code {
        0 => ("Disabled", "muted"),
        1 => ("Not contacted yet", "muted"),
        2 => ("Working", "ok"),
        3 => ("Updating", "muted"),
        _ => ("Not working", "bad"),
    }
}

#[component]
fn Trackers(hash: String) -> impl IntoView {
    let ui = ui();
    let list = RwSignal::new(Vec::<Map<String, Value>>::new());
    let h = hash.clone();
    poll(move || {
        let h = h.clone();
        Box::pin(async move {
            if let Ok(Value::Array(a)) = qapi::get(&format!("torrents/trackers?hash={h}")).await {
                list.set(a.into_iter().filter_map(|v| v.as_object().cloned()).collect());
            }
        })
    });
    let h_add = hash.clone();
    let h_re = hash.clone();
    view! {
        <div class="row">
            <button on:click=move |_| ui.dialog.set(Some(Dialog::AddTrackers(h_add.clone())))>"Add trackers…"</button>
            <button on:click=move |_| ui.act("torrents/reannounce", vec![h_re.clone()], vec![])>"Reannounce now"</button>
        </div>
        <table class="mini-table">
            <thead><tr><th>"URL"</th><th>"Tier"</th><th>"Status"</th><th>"Peers"</th><th>"Seeds"</th><th>"Leeches"</th><th>"Downloaded"</th><th>"Message"</th><th></th></tr></thead>
            <tbody>
                {move || list.get().into_iter().map(|t| {
                    let url = s(&t, "url");
                    let pseudo = url.starts_with("** [");
                    let (st, cls) = tracker_status(i(&t, "status"));
                    let n = |k: &str| match i(&t, k) { -1 => "—".to_owned(), v => v.to_string() };
                    let hash = hash.clone();
                    let (u1, u2, u3) = (url.clone(), url.clone(), url.clone());
                    view! {
                        <tr>
                            <td class="ellipsis wide" title=url.clone()>{url.clone()}</td>
                            <td>{if pseudo { String::new() } else { i(&t, "tier").to_string() }}</td>
                            <td class=cls>{st}</td>
                            <td>{n("num_peers")}</td><td>{n("num_seeds")}</td><td>{n("num_leeches")}</td><td>{n("num_downloaded")}</td>
                            <td class="ellipsis" title=s(&t, "msg")>{s(&t, "msg")}</td>
                            <td class="nowrap">{(!pseudo).then(|| {
                                let (h1, h2) = (hash.clone(), hash.clone());
                                view! {
                                    <button class="ghost mini" title="Copy URL" on:click=move |_| copy_text(&u1)>"⧉"</button>
                                    <button class="ghost mini" title="Edit URL" on:click=move |_| {
                                        let new = web_sys::window().and_then(|w| w.prompt_with_message_and_default("Tracker URL", &u2).ok().flatten());
                                        if let Some(new) = new.filter(|n| !n.trim().is_empty() && *n != u2) {
                                            let (h, old) = (h1.clone(), u2.clone());
                                            spawn_local(async move { if let Err(e) = qapi::post("torrents/editTracker", &[("hash", &h), ("origUrl", &old), ("newUrl", &new)]).await { ctx().fail(e); } });
                                        }
                                    }>"✎"</button>
                                    <button class="ghost mini danger" title="Remove tracker" on:click=move |_| {
                                        let (h, u) = (h2.clone(), u3.clone());
                                        spawn_local(async move { if let Err(e) = qapi::post("torrents/removeTrackers", &[("hash", &h), ("urls", &u)]).await { ctx().fail(e); } });
                                    }>"×"</button>
                                }
                            })}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

fn flag(cc: &str) -> String {
    cc.to_uppercase().chars().filter(|c| c.is_ascii_uppercase()).map(|c| char::from_u32(0x1F1E6 + (c as u32 - 'A' as u32)).unwrap_or(c)).collect()
}

#[component]
fn Peers(hash: String) -> impl IntoView {
    let ui = ui();
    let peers = RwSignal::new(Vec::<(String, Map<String, Value>)>::new());
    let h = hash.clone();
    poll(move || {
        let h = h.clone();
        Box::pin(async move {
            if let Ok(data) = qapi::get(&format!("sync/torrentPeers?hash={h}&rid=0")).await {
                let mut list: Vec<(String, Map<String, Value>)> = data
                    .get("peers")
                    .and_then(Value::as_object)
                    .map(|m| m.iter().filter_map(|(k, v)| v.as_object().map(|o| (k.clone(), o.clone()))).collect())
                    .unwrap_or_default();
                list.sort_by(|a, b| f(&b.1, "dl_speed").partial_cmp(&f(&a.1, "dl_speed")).unwrap_or(std::cmp::Ordering::Equal));
                peers.set(list);
            }
        })
    });
    let h_add = hash.clone();
    view! {
        <div class="row">
            <button on:click=move |_| ui.dialog.set(Some(Dialog::AddPeers(h_add.clone())))>"Add peers…"</button>
            <span class="muted small">{move || format!("{} connected", peers.with(|p| p.len()))}</span>
        </div>
        <table class="mini-table">
            <thead><tr><th></th><th>"Address"</th><th>"Connection"</th><th>"Flags"</th><th>"Client"</th><th>"Progress"</th><th>"Down"</th><th>"Up"</th><th>"Downloaded"</th><th>"Uploaded"</th><th>"Relevance"</th><th></th></tr></thead>
            <tbody>
                {move || peers.get().into_iter().map(|(addr, p)| {
                    let (a1, a2) = (addr.clone(), addr.clone());
                    view! {
                        <tr>
                            <td title=s(&p, "country")>{flag(&s(&p, "country_code"))}</td>
                            <td class="mono">{addr.clone()}</td>
                            <td>{s(&p, "connection")}</td>
                            <td title=s(&p, "flags_desc")>{s(&p, "flags")}</td>
                            <td class="ellipsis">{s(&p, "client")}</td>
                            <td>{percent(f(&p, "progress"))}</td>
                            <td>{speed(f(&p, "dl_speed"))}</td>
                            <td>{speed(f(&p, "up_speed"))}</td>
                            <td>{bytes(f(&p, "downloaded"))}</td>
                            <td>{bytes(f(&p, "uploaded"))}</td>
                            <td>{percent(f(&p, "relevance"))}</td>
                            <td class="nowrap">
                                <button class="ghost mini" title="Copy address" on:click=move |_| copy_text(&a1)>"⧉"</button>
                                <button class="ghost mini danger" title="Ban this peer for good" on:click=move |_| {
                                    if super::confirm(&format!("Ban {a2} permanently?")) {
                                        let a = a2.clone();
                                        spawn_local(async move { if let Err(e) = qapi::post("transfer/banPeers", &[("peers", &a)]).await { ctx().fail(e); } });
                                    }
                                }>"⛔"</button>
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[component]
fn WebSeeds(hash: String) -> impl IntoView {
    let seeds = RwSignal::new(Vec::<String>::new());
    let h = hash.clone();
    let load = move |h: String| async move {
        if let Ok(Value::Array(a)) = qapi::get(&format!("torrents/webseeds?hash={h}")).await {
            seeds.set(a.iter().filter_map(|v| v.get("url").and_then(Value::as_str).map(str::to_owned)).collect());
        }
    };
    poll(move || Box::pin(load(h.clone())));
    let h_add = hash.clone();
    view! {
        <div class="row">
            <button on:click=move |_| {
                let url = web_sys::window().and_then(|w| w.prompt_with_message("Web seed URL").ok().flatten());
                if let Some(url) = url.filter(|u| !u.trim().is_empty()) {
                    let h = h_add.clone();
                    spawn_local(async move { if let Err(e) = qapi::post("torrents/addWebSeeds", &[("hash", &h), ("urls", &url)]).await { ctx().fail(e); } });
                }
            }>"Add web seed…"</button>
        </div>
        <ul class="list">
            {move || {
                let list = seeds.get();
                if list.is_empty() { return view! { <li class="muted">"No web seeds (HTTP sources)."</li> }.into_any(); }
                list.into_iter().map(|u| {
                    let (u1, u2, u3) = (u.clone(), u.clone(), u.clone());
                    let (h1, h2) = (hash.clone(), hash.clone());
                    view! { <li><span class="grow ellipsis">{u.clone()}</span>
                        <button class="ghost mini" title="Copy" on:click=move |_| copy_text(&u1)>"⧉"</button>
                        <button class="ghost mini" title="Edit" on:click=move |_| {
                            let new = web_sys::window().and_then(|w| w.prompt_with_message_and_default("Web seed URL", &u2).ok().flatten());
                            if let Some(new) = new.filter(|n| !n.trim().is_empty()) {
                                let (h, old) = (h1.clone(), u2.clone());
                                spawn_local(async move { if let Err(e) = qapi::post("torrents/editWebSeed", &[("hash", &h), ("origUrl", &old), ("newUrl", &new)]).await { ctx().fail(e); } });
                            }
                        }>"✎"</button>
                        <button class="ghost mini danger" title="Remove" on:click=move |_| {
                            let (h, u) = (h2.clone(), u3.clone());
                            spawn_local(async move { if let Err(e) = qapi::post("torrents/removeWebSeeds", &[("hash", &h), ("urls", &u)]).await { ctx().fail(e); } });
                        }>"×"</button></li> }
                }).collect_view().into_any()
            }}
        </ul>
    }
}

/// qBittorrent's file priorities.
pub const PRIORITIES: [(i64, &str); 4] = [(0, "Don't download"), (1, "Normal"), (6, "High"), (7, "Maximum")];

#[derive(Clone)]
struct FileRow {
    index: i64,
    name: String,
    size: f64,
    progress: f64,
    priority: i64,
    availability: f64,
}

#[component]
fn Content(hash: String) -> impl IntoView {
    let files = RwSignal::new(Vec::<FileRow>::new());
    let filter = RwSignal::new(String::new());
    let collapsed = RwSignal::new(std::collections::HashSet::<String>::new());
    let h = hash.clone();
    poll(move || {
        let h = h.clone();
        Box::pin(async move {
            if let Ok(Value::Array(a)) = qapi::get(&format!("torrents/files?hash={h}")).await {
                files.set(
                    a.iter()
                        .filter_map(Value::as_object)
                        .map(|o| FileRow {
                            index: i(o, "index"),
                            name: s(o, "name"),
                            size: f(o, "size"),
                            progress: f(o, "progress"),
                            priority: i(o, "priority"),
                            availability: f(o, "availability"),
                        })
                        .collect(),
                );
            }
        })
    });
    let set_prio = {
        let hash = hash.clone();
        move |ids: Vec<i64>, prio: i64| {
            let h = hash.clone();
            files.update(|fs| for f in fs.iter_mut() { if ids.contains(&f.index) { f.priority = prio; } });
            spawn_local(async move {
                let ids = ids.iter().map(i64::to_string).collect::<Vec<_>>().join("|");
                if let Err(e) = qapi::post("torrents/filePrio", &[("hash", &h), ("id", &ids), ("priority", &prio.to_string())]).await { ctx().fail(e); }
            });
        }
    };
    let rename = {
        let hash = hash.clone();
        move |path: String, folder: bool| {
            let leaf = path.rsplit('/').next().unwrap_or(&path).to_owned();
            let Some(new_leaf) = web_sys::window().and_then(|w| w.prompt_with_message_and_default(if folder { "Folder name" } else { "File name" }, &leaf).ok().flatten()) else { return };
            if new_leaf.trim().is_empty() || new_leaf == leaf { return; }
            let new_path = match path.rsplit_once('/') { Some((dir, _)) => format!("{dir}/{new_leaf}"), None => new_leaf };
            let h = hash.clone();
            spawn_local(async move {
                let r = qapi::post(if folder { "torrents/renameFolder" } else { "torrents/renameFile" }, &[("hash", &h), ("oldPath", &path), ("newPath", &new_path)]).await;
                if let Err(e) = r { ctx().fail(e); }
            });
        }
    };
    view! {
        <div class="row">
            <input type="search" placeholder="Filter files…" aria-label="Filter files" prop:value=move || filter.get() on:input=move |ev| filter.set(event_target_value(&ev))/>
            <button title="Download every file" on:click={ let sp = set_prio.clone(); move |_| sp(files.with_untracked(|f| f.iter().map(|x| x.index).collect()), 1) }>"All"</button>
            <button title="Skip every file" on:click={ let sp = set_prio.clone(); move |_| sp(files.with_untracked(|f| f.iter().map(|x| x.index).collect()), 0) }>"None"</button>
        </div>
        <table class="mini-table files">
            <thead><tr><th>"Name"</th><th>"Size"</th><th>"Progress"</th><th>"Priority"</th><th>"Remaining"</th><th>"Availability"</th></tr></thead>
            <tbody>
                {move || {
                    let q = filter.get().to_lowercase();
                    let all = files.get();
                    let shown: Vec<&FileRow> = all.iter().filter(|f| q.is_empty() || f.name.to_lowercase().contains(&q)).collect();
                    // Folders first time they appear, then their files, indented.
                    let mut seen = std::collections::HashSet::new();
                    let mut rows = Vec::new();
                    for file in shown {
                        let parts: Vec<&str> = file.name.split('/').collect();
                        let mut hidden = false;
                        for d in 1..parts.len() {
                            let folder = parts[..d].join("/");
                            if hidden { break; }
                            if seen.insert(folder.clone()) {
                                let inside: Vec<&FileRow> = all.iter().filter(|f| f.name.starts_with(&format!("{folder}/"))).collect();
                                let ids: Vec<i64> = inside.iter().map(|f| f.index).collect();
                                let size: f64 = inside.iter().map(|f| f.size).sum();
                                let done: f64 = inside.iter().map(|f| f.size * f.progress).sum();
                                let prio = if inside.iter().all(|f| f.priority == inside[0].priority) { inside[0].priority } else { -1 };
                                let is_collapsed = collapsed.with(|c| c.contains(&folder));
                                let (fd1, fd2) = (folder.clone(), folder.clone());
                                let sp = set_prio.clone();
                                let rn = rename.clone();
                                rows.push(view! {
                                    <tr class="folder">
                                        <td style=format!("padding-left: {}px", (d - 1) * 16 + 6)>
                                            <button class="ghost mini" on:click=move |_| collapsed.update(|c| if !c.remove(&fd1) { c.insert(fd1.clone()); })>{if is_collapsed { "▸" } else { "▾" }}</button>
                                            <span on:dblclick=move |_| rn(fd2.clone(), true) title="Double-click to rename">{format!("📁 {}", parts[d - 1])}</span>
                                        </td>
                                        <td>{bytes(size)}</td>
                                        <td>{percent(if size > 0.0 { done / size } else { 0.0 })}</td>
                                        <td><PrioritySelect value=prio on_change=Callback::new(move |p| sp(ids.clone(), p))/></td>
                                        <td>{bytes(size - done)}</td><td></td>
                                    </tr>
                                }.into_any());
                            }
                            if collapsed.with(|c| c.contains(&parts[..d].join("/"))) { hidden = true; }
                        }
                        if hidden { continue; }
                        let depth = parts.len() - 1;
                        let idx = file.index;
                        let sp = set_prio.clone();
                        let rn = rename.clone();
                        let path = file.name.clone();
                        rows.push(view! {
                            <tr class:skipped=file.priority == 0>
                                <td style=format!("padding-left: {}px", depth * 16 + 30) on:dblclick=move |_| rn(path.clone(), false) title="Double-click to rename">{parts.last().copied().unwrap_or_default().to_owned()}</td>
                                <td>{bytes(file.size)}</td>
                                <td><div class="bar small"><div class="fill" style=format!("width: {:.1}%", file.progress * 100.0)></div><span>{percent(file.progress)}</span></div></td>
                                <td><PrioritySelect value=file.priority on_change=Callback::new(move |p| sp(vec![idx], p))/></td>
                                <td>{bytes(file.size * (1.0 - file.progress))}</td>
                                <td>{if file.availability < 0.0 { "—".into() } else { format!("{:.2}", file.availability) }}</td>
                            </tr>
                        }.into_any());
                    }
                    rows.collect_view()
                }}
            </tbody>
        </table>
    }
}

#[component]
pub fn PrioritySelect(value: i64, on_change: Callback<i64>) -> impl IntoView {
    view! {
        <select class="prio" on:change=move |ev| { if let Ok(p) = event_target_value(&ev).parse() { on_change.run(p) } }>
            {(value == -1).then(|| view! { <option selected=true value="-1" disabled=true>"Mixed"</option> })}
            {PRIORITIES.iter().map(|(v, l)| view! { <option value=v.to_string() selected=*v == value>{*l}</option> }).collect_view()}
        </select>
    }
}
