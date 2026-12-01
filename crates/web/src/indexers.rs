//! System › Indexers: the sites Matinee searches (Prowlarr's definitions,
//! run by Matinee itself), Prowlarr's search page, per-indexer stats and the
//! query history, plus switching Sonarr / Radarr / Sportarr over to Matinee.

use crate::api;
use crate::ctx;
use crate::sources::size_text;
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Sites,
    Search,
    Stats,
    History,
}

impl View {
    const ALL: [View; 4] = [View::Sites, View::Search, View::Stats, View::History];
    fn label(self) -> &'static str {
        match self {
            View::Sites => "Sites",
            View::Search => "Search",
            View::Stats => "Stats",
            View::History => "History",
        }
    }
    fn tip(self) -> &'static str {
        match self {
            View::Sites => "Add, edit, test and switch sites on or off",
            View::Search => "Search every site by hand and send a release to Premiumize or qBittorrent",
            View::Stats => "How often each site is asked, how fast it answers, how often it fails",
            View::History => "Every search, download, test and sign-in, with what was sent",
        }
    }
}

fn cat_label(c: u32) -> &'static str {
    match c {
        1000 => "Console",
        2000 => "Movies",
        3000 => "Audio",
        4000 => "PC",
        5000 => "TV",
        6000 => "XXX",
        7000 => "Books",
        _ => "Other",
    }
}

fn kind_label(k: &str) -> &'static str {
    match k {
        "public" => "Public",
        "semi-private" => "Semi-private",
        "private" => "Private",
        _ => "",
    }
}

#[component]
pub fn IndexersTab() -> impl IntoView {
    let view = RwSignal::new(View::Sites);
    let list = RwSignal::new(None::<Vec<IndexerInfo>>);
    let ctx = ctx();
    let load = move || {
        spawn_local(async move {
            match api::indexers().await {
                Ok(l) => list.set(Some(l)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    load();
    view! {
        <div class="chips scroll sub-tabs" role="tablist">
            {View::ALL.into_iter().map(|v| view! {
                <button class="chip" role="tab" class:active=move || view.get() == v title=v.tip() aria-selected=move || (view.get() == v).to_string()
                    on:click=move |_| view.set(v)>{v.label()}</button>
            }).collect_view()}
        </div>
        {move || match view.get() {
            View::Sites => view! { <Sites list=list reload=Callback::new(move |_| load())/> }.into_any(),
            View::Search => view! { <SearchPage list=list/> }.into_any(),
            View::Stats => view! { <Stats/> }.into_any(),
            View::History => view! { <History list=list/> }.into_any(),
        }}
    }
}

#[component]
fn Sites(list: RwSignal<Option<Vec<IndexerInfo>>>, reload: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let catalog = RwSignal::new(None::<Vec<DefinitionInfo>>);
    let editing = RwSignal::new(None::<(Option<i64>, DefinitionInfo, IndexerSave, Option<IndexerInfo>)>);
    let adding = RwSignal::new(false);
    let testing = RwSignal::new(None::<i64>);
    let testing_all = RwSignal::new(false);
    let results = RwSignal::new(Vec::<(i64, bool, String)>::new());
    let load = move || reload.run(());
    let need_catalog = move || {
        if catalog.get_untracked().is_none() {
            spawn_local(async move {
                match api::indexer_catalog().await {
                    Ok(c) => catalog.set(Some(c)),
                    Err(e) => ctx.fail(e),
                }
            });
        }
    };
    let say = move |r: api::ApiResult<String>| match r {
        Ok(m) => ctx.say(m, true),
        Err(e) => ctx.fail(e),
    };
    let toggle = move |i: IndexerInfo| {
        let save = IndexerSave { definition: i.definition.clone(), name: i.name.clone(), enabled: !i.enabled, priority: i.priority, settings: Vec::new(), options: None };
        spawn_local(async move {
            if let Err(e) = api::save_indexer(Some(i.id), &save).await {
                ctx.fail(e);
            }
            load();
        });
    };
    let edit = move |i: IndexerInfo| {
        need_catalog();
        spawn_local(async move {
            let cat = match catalog.get_untracked() {
                Some(c) => c,
                None => match api::indexer_catalog().await {
                    Ok(c) => {
                        catalog.set(Some(c.clone()));
                        c
                    }
                    Err(e) => return ctx.fail(e),
                },
            };
            if let Some(def) = cat.into_iter().find(|d| d.id == i.definition) {
                let save = IndexerSave { definition: i.definition.clone(), name: i.name.clone(), enabled: i.enabled, priority: i.priority, settings: i.settings.clone(), options: Some(i.options.clone()) };
                editing.set(Some((Some(i.id), def, save, Some(i))));
            } else {
                ctx.say("This indexer's definition is gone from Prowlarr's list.", false);
            }
        });
    };
    let test_all = move |_| {
        testing_all.set(true);
        spawn_local(async move {
            match api::test_all_indexers().await {
                Ok(r) => {
                    let bad = r.iter().filter(|x| !x.1).count();
                    ctx.say(if bad == 0 { format!("All {} work", r.len()) } else { format!("{bad} of {} failed", r.len()) }, bad == 0);
                    results.set(r);
                }
                Err(e) => ctx.fail(e),
            }
            testing_all.set(false);
            load();
        });
    };

    view! {
        <div class="section-head">
            <p class="muted grow">"The sites Matinee searches for releases. Matinee runs Prowlarr's definition files itself (updated daily), always through the VPN, and signs in to sites that need it."</p>
            <div class="row wrap">
                <button class="primary" on:click=move |_| { need_catalog(); adding.set(true); }>"Add indexer"</button>
                <button class="ghost" disabled=move || testing_all.get() title="Run a test search on every switched-on site" on:click=test_all>
                    {move || if testing_all.get() { "Testing\u{2026}" } else { "Test all" }}
                </button>
                <button class="ghost" title="Bring across the indexers set up in Jackett, with their settings"
                    on:click=move |_| spawn_local(async move { say(api::import_indexers("jackett").await); load(); })>"Import from Jackett"</button>
                <button class="ghost" title="Bring across the indexers set up in Prowlarr, with their settings"
                    on:click=move |_| spawn_local(async move { say(api::import_indexers("prowlarr").await); load(); })>"Import from Prowlarr"</button>
                <button class="ghost" title="Download the newest definition files now"
                    on:click=move |_| spawn_local(async move { say(api::sync_definitions().await); })>"Update definitions"</button>
            </div>
        </div>
        <ArrsCard/>
        {move || list.get().map(|l| if l.is_empty() {
            view! { <p class="muted">"No indexers yet. Add one, or import Jackett's."</p> }.into_any()
        } else {
            view! {
                <ul class="indexer-list">
                    {l.into_iter().map(|i| {
                        let (i1, i2, i3) = (i.clone(), i.clone(), i.clone());
                        let id = i.id;
                        let state = if i.missing { ("bad", "Definition gone") } else if !i.enabled { ("off", "Off") } else if i.disabled_until.is_some() { ("warn", "Resting after failures") } else if i.last_error.is_some() { ("warn", "Last search failed") } else if i.last_ok.is_some() { ("ok", "Working") } else { ("off", "Not used yet") };
                        let resting = i.disabled_until.is_some();
                        let o = i.options.clone();
                        let off_for: Vec<&str> = [(!o.rss, "RSS"), (!o.auto_search, "automatic"), (!o.interactive, "by hand")].into_iter().filter(|x| x.0).map(|x| x.1).collect();
                        let test_result = move || results.get().into_iter().find(|r| r.0 == id);
                        view! {
                            <li class="indexer card">
                                <span class=format!("dot {}", state.0) title=state.1></span>
                                <div class="grow min0">
                                    <div class="indexer-name">{i.name.clone()}<span class="muted small">{format!("  {}", state.1)}</span></div>
                                    <div class="row wrap tight">
                                        {(!kind_label(&i.kind).is_empty()).then(|| view! { <span class="chip">{kind_label(&i.kind)}</span> })}
                                        {i.categories.iter().map(|c| view! { <span class="chip">{cat_label(*c)}</span> }).collect_view()}
                                        {(i.priority != 25).then(|| view! { <span class="chip" title="Priority: lower is searched first and wins ties">{format!("Priority {}", i.priority)}</span> })}
                                        {(!off_for.is_empty()).then(|| view! { <span class="chip" title="Not used for these">{format!("Not for {}", off_for.join(", "))}</span> })}
                                        {i.options.tags.iter().map(|t| view! { <span class="chip tag">{t.clone()}</span> }).collect_view()}
                                        {i.has_login.then(|| view! { <span class="chip" title="Matinee signs in to this site itself">{if i.signed_in_at.is_some() { "Signed in" } else { "Signs in" }}</span> })}
                                    </div>
                                    <div class="muted small ellipsis">{i.site.clone()}</div>
                                    {i.last_error.clone().map(|e| { let t = e.clone(); view! { <div class="error small" title=t>{e}</div> } })}
                                    {move || test_result().map(|(_, ok, m)| view! { <div class=if ok { "ok-text small" } else { "error small" }>{m}</div> })}
                                </div>
                                <div class="row wrap end">
                                    <label class="switch" title=if i.enabled { "On: searched for releases" } else { "Off: not searched" }>
                                        <input type="checkbox" prop:checked=i.enabled on:change=move |_| toggle(i1.clone())/>
                                        <span></span>
                                    </label>
                                    {resting.then(|| view! {
                                        <button class="ghost small" title="Stop resting it and use it again now"
                                            on:click=move |_| spawn_local(async move { if let Err(e) = api::retry_indexer(id).await { ctx.fail(e) } load(); })>"Retry now"</button>
                                    })}
                                    <button class="ghost small" disabled=move || testing.get() == Some(id) title="Run a test search now"
                                        on:click=move |_| { testing.set(Some(id)); spawn_local(async move { say(api::test_indexer(id).await); testing.set(None); load(); }); }>
                                        {move || if testing.get() == Some(id) { "Testing\u{2026}" } else { "Test" }}
                                    </button>
                                    <button class="ghost small" title="Settings" on:click=move |_| edit(i2.clone())>"Edit"</button>
                                    <button class="ghost small danger" title="Remove this indexer"
                                        on:click=move |_| {
                                            let i = i3.clone();
                                            if web_sys::window().and_then(|w| w.confirm_with_message(&format!("Remove {}?", i.name)).ok()).unwrap_or(false) {
                                                spawn_local(async move { if let Err(e) = api::delete_indexer(i.id).await { ctx.fail(e) } load(); });
                                            }
                                        }>"Remove"</button>
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any()
        })}
        {move || adding.get().then(|| view! { <AddIndexer catalog=catalog on_pick=Callback::new(move |d: DefinitionInfo| {
            adding.set(false);
            let settings = d.settings.iter().filter(|s| s.kind != "info").map(|s| (s.name.clone(), s.default.clone())).collect();
            editing.set(Some((None, d.clone(), IndexerSave { definition: d.id.clone(), name: d.name.clone(), enabled: true, priority: 25, settings, options: Some(IndexerOptions::default()) }, None)));
        }) on_close=Callback::new(move |_| adding.set(false))/> })}
        {move || editing.get().map(|(id, def, save, info)| view! { <EditIndexer id=id def=def save=save info=info on_done=Callback::new(move |_| { editing.set(None); load(); })/> })}
    }
}

/// Sonarr / Radarr / Sportarr: point their indexers at Matinee (or back).
#[component]
fn ArrsCard() -> impl IntoView {
    let ctx = ctx();
    let plan = RwSignal::new(None::<Vec<ArrSwitch>>);
    let busy = RwSignal::new(false);
    let look = move |_| {
        busy.set(true);
        spawn_local(async move {
            match api::arrs_preview().await {
                Ok(p) => plan.set(Some(p)),
                Err(e) => ctx.fail(e),
            }
            busy.set(false);
        });
    };
    let run = move |back: bool| {
        let msg = if back {
            "Point Sonarr, Radarr and Sportarr back at Prowlarr (the way they were)?"
        } else {
            "Point Sonarr, Radarr and Sportarr at Matinee's feeds? Their old settings are kept, so Switch back puts them as they were."
        };
        if !web_sys::window().and_then(|w| w.confirm_with_message(msg).ok()).unwrap_or(false) {
            return;
        }
        busy.set(true);
        spawn_local(async move {
            match api::arrs_switch(back).await {
                Ok(r) => {
                    let errs: Vec<String> = r.iter().filter_map(|a| a.error.clone().map(|e| format!("{}: {e}", a.app))).collect();
                    let n: usize = r.iter().map(|a| a.changed.len() + a.added.len()).sum();
                    if errs.is_empty() {
                        ctx.say(if back { format!("Switched back {n} indexers") } else { format!("Switched over {n} indexers") }, true);
                    } else {
                        ctx.say(errs.join("; "), false);
                    }
                    plan.set(api::arrs_preview().await.ok());
                }
                Err(e) => ctx.fail(e),
            }
            busy.set(false);
        });
    };
    view! {
        <details class="card arrs-card">
            <summary><strong>"Sonarr, Radarr and Sportarr"</strong><span class="muted small">"  Use Matinee's indexers instead of Prowlarr and Jackett"</span></summary>
            <p class="muted small">"Each indexer has a Torznab feed. Switching over points the apps' indexers at those feeds (releases Premiumize has are marked, like debrid-cache-proxy did), and adds the ones they lack. Prowlarr, Jackett and debrid-cache-proxy can then be turned off."</p>
            <div class="row wrap">
                <button class="ghost" disabled=move || busy.get() on:click=look>"See what would change"</button>
                <button class="primary" disabled=move || busy.get() on:click=move |_| run(false)>"Switch over"</button>
                <button class="ghost" disabled=move || busy.get() on:click=move |_| run(true)>"Switch back"</button>
            </div>
            {move || plan.get().map(|p| view! {
                <div class="arrs-plan">
                    {p.into_iter().map(|a| view! {
                        <div class="arrs-app">
                            <strong>{a.app.clone()}</strong>
                            {a.error.clone().map(|e| view! { <p class="error small">{e}</p> })}
                            {(!a.changed.is_empty()).then(|| view! { <p class="small">"Moves: "{a.changed.join(", ")}</p> })}
                            {(!a.added.is_empty()).then(|| view! { <p class="small">"Adds: "{a.added.join(", ")}</p> })}
                            {(!a.left.is_empty()).then(|| view! { <p class="muted small">"Left alone: "{a.left.join(", ")}</p> })}
                            {(a.error.is_none() && a.changed.is_empty() && a.added.is_empty()).then(|| view! { <p class="muted small">"Nothing to change"</p> })}
                        </div>
                    }).collect_view()}
                </div>
            })}
        </details>
    }
}

#[component]
fn AddIndexer(catalog: RwSignal<Option<Vec<DefinitionInfo>>>, on_pick: Callback<DefinitionInfo>, on_close: Callback<()>) -> impl IntoView {
    let filter = RwSignal::new(String::new());
    let privacy = RwSignal::new(String::new());
    let cat = RwSignal::new(0u32);
    view! {
        <div class="overlay dialog-overlay" on:click=move |_| on_close.run(())>
            <div class="dialog card" on:click=|ev| ev.stop_propagation()>
                <h2>"Add an indexer"</h2>
                <div class="row wrap">
                    <input class="grow" type="search" placeholder="Search sites" prop:value=move || filter.get() on:input=move |ev| filter.set(event_target_value(&ev))/>
                    <select title="Public sites need no account; private ones do" on:change=move |ev| privacy.set(event_target_value(&ev))>
                        <option value="">"Any kind"</option>
                        <option value="public">"Public"</option>
                        <option value="semi-private">"Semi-private"</option>
                        <option value="private">"Private"</option>
                    </select>
                    <select title="What the site has" on:change=move |ev| cat.set(event_target_value(&ev).parse().unwrap_or(0))>
                        <option value="0">"Anything"</option>
                        <option value="2000">"Movies"</option>
                        <option value="5000">"TV"</option>
                        <option value="3000">"Audio"</option>
                        <option value="7000">"Books"</option>
                    </select>
                </div>
                <ul class="catalog-list">
                    {move || match catalog.get() {
                        None => view! { <li class="muted">"Loading\u{2026}"</li> }.into_any(),
                        Some(c) => {
                            let f = filter.get().to_lowercase();
                            let (p, k) = (privacy.get(), cat.get());
                            c.into_iter()
                                .filter(|d| f.is_empty() || d.name.to_lowercase().contains(&f) || d.description.to_lowercase().contains(&f))
                                .filter(|d| p.is_empty() || d.kind == p)
                                .filter(|d| k == 0 || d.categories.contains(&k))
                                .take(200)
                                .map(|d| { let d2 = d.clone(); view! {
                                    <li>
                                        <button class="catalog-item" on:click=move |_| on_pick.run(d2.clone())>
                                            <span class="indexer-name">{d.name.clone()}<span class="muted small">{format!("  {} · {} · {}", kind_label(&d.kind), d.language, d.categories.iter().map(|c| cat_label(*c)).collect::<Vec<_>>().join(", "))}</span></span>
                                            <span class="muted small">{d.description.clone()}</span>
                                            {d.has_login.then(|| view! { <span class="muted small">"Needs your account: Matinee signs in with your user name and password"</span> })}
                                            {d.needs_login.then(|| view! { <span class="warn-text small">"Needs a cookie from your browser (its sign-in has a picture puzzle or similar)"</span> })}
                                        </button>
                                    </li>
                                } })
                                .collect_view()
                                .into_any()
                        }
                    }}
                </ul>
                <p class="hint">"Missing a site? Ask for it at github.com/Prowlarr/Indexers, or drop its .yml file in Matinee's definitions folder."</p>
                <div class="row end"><button class="ghost" on:click=move |_| on_close.run(())>"Close"</button></div>
            </div>
        </div>
    }
}

fn opt_num(v: &str) -> Option<i64> {
    v.trim().parse().ok().filter(|n: &i64| *n > 0)
}

#[component]
fn EditIndexer(id: Option<i64>, def: DefinitionInfo, save: IndexerSave, info: Option<IndexerInfo>, on_done: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let name = RwSignal::new(save.name.clone());
    let priority = RwSignal::new(save.priority);
    let enabled = save.enabled;
    let o = save.options.clone().unwrap_or_default();
    let rss = RwSignal::new(o.rss);
    let auto = RwSignal::new(o.auto_search);
    let inter = RwSignal::new(o.interactive);
    let min_seeders = RwSignal::new(o.min_seeders.to_string());
    let ratio = RwSignal::new(o.seed_ratio.map(|r| r.to_string()).unwrap_or_default());
    let seed_time = RwSignal::new(o.seed_time.map(|r| r.to_string()).unwrap_or_default());
    let pack_time = RwSignal::new(o.pack_seed_time.map(|r| r.to_string()).unwrap_or_default());
    let qlimit = RwSignal::new(o.query_limit.map(|r| r.to_string()).unwrap_or_default());
    let glimit = RwSignal::new(o.grab_limit.map(|r| r.to_string()).unwrap_or_default());
    let unit = RwSignal::new(o.limit_unit.clone());
    let magnet = RwSignal::new(o.prefer_magnet);
    let tags = RwSignal::new(o.tags.join(", "));
    let debug = RwSignal::new(o.debug);
    let feed = RwSignal::new(None::<String>);
    let values: Vec<(String, RwSignal<String>)> = ["sitelink".to_owned()]
        .into_iter()
        .chain(def.settings.iter().filter(|s| s.kind != "info").map(|s| s.name.clone()))
        .chain(["cookie".to_owned(), "useragent".to_owned()])
        .map(|k| {
            // Saved value, else the definition's default (what searches use when it's unset).
            let v = save.settings.iter().find(|(x, _)| *x == k).map(|(_, v)| v.clone()).filter(|v| !v.is_empty())
                .or_else(|| def.settings.iter().find(|s| s.name == k).map(|s| s.default.clone()))
                .unwrap_or_default();
            (k, RwSignal::new(v))
        })
        .collect();
    let values = StoredValue::new(values);
    let field = move |k: &str| values.with_value(|v| v.iter().find(|(x, _)| x == k).map(|(_, s)| *s)).unwrap();
    let definition = def.id.clone();
    let submit = move |_| {
        let settings: Vec<(String, String)> = values.with_value(|v| v.iter().map(|(k, s)| (k.clone(), s.get_untracked())).collect());
        let options = IndexerOptions {
            rss: rss.get_untracked(),
            auto_search: auto.get_untracked(),
            interactive: inter.get_untracked(),
            min_seeders: min_seeders.get_untracked().trim().parse().unwrap_or(0),
            seed_ratio: ratio.get_untracked().trim().replace(',', ".").parse().ok().filter(|r: &f64| *r > 0.0),
            seed_time: opt_num(&seed_time.get_untracked()),
            pack_seed_time: opt_num(&pack_time.get_untracked()),
            query_limit: opt_num(&qlimit.get_untracked()),
            grab_limit: opt_num(&glimit.get_untracked()),
            limit_unit: unit.get_untracked(),
            prefer_magnet: magnet.get_untracked(),
            tags: tags.get_untracked().split(',').map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect(),
            debug: debug.get_untracked(),
        };
        let s = IndexerSave { definition: definition.clone(), name: name.get_untracked(), enabled, priority: priority.get_untracked(), settings, options: Some(options) };
        spawn_local(async move {
            match api::save_indexer(id, &s).await {
                Ok(()) => {
                    ctx.say("Saved", true);
                    on_done.run(());
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let site_options: Vec<String> = def.links.iter().chain(def.legacylinks.iter()).cloned().collect();
    let feed_url = info.as_ref().map(|i| i.feed_url.clone());
    let signed_in = info.as_ref().and_then(|i| i.signed_in_at.clone());
    let num_input = |sig: RwSignal<String>, ph: &'static str| view! {
        <input type="number" min="0" inputmode="decimal" placeholder=ph prop:value=move || sig.get() on:input=move |ev| sig.set(event_target_value(&ev))/>
    };
    view! {
        <div class="overlay dialog-overlay" on:click=move |_| on_done.run(())>
            <div class="dialog card wide" on:click=|ev| ev.stop_propagation()>
                <h2>{if id.is_some() { format!("Edit {}", def.name) } else { format!("Add {}", def.name) }}</h2>
                <p class="muted small">{def.description.clone()}</p>
                <label>"Name"<input prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/></label>
                {(!site_options.is_empty()).then(|| view! {
                <label>"Site address"
                    <select on:change=move |ev| field("sitelink").set(event_target_value(&ev))>
                        <option value="" selected=move || field("sitelink").get().is_empty()>{format!("Default ({})", site_options.first().cloned().unwrap_or_default())}</option>
                        {site_options.iter().map(|l| { let (l, l2, l3) = (l.clone(), l.clone(), l.clone()); view! { <option value=l selected=move || field("sitelink").get() == l2>{l3}</option> } }).collect_view()}
                    </select>
                </label>
                <p class="hint">"Pick another mirror if the main site is blocked or down."</p>
                })}
                {def.has_login.then(|| view! {
                    <p class="hint">{match signed_in.clone() { Some(t) => format!("Matinee is signed in (since {}). Changing the user name or password signs in again.", crate::when(&t)), None => "Matinee signs in with the user name and password below, and keeps the session.".to_owned() }}</p>
                })}
                {def.settings.iter().map(|s| {
                    let sig = if s.kind == "info" { None } else { Some(field(&s.name)) };
                    match (s.kind.as_str(), sig) {
                        ("info", _) => view! { <p class="hint">{strip_tags(&s.default)}</p> }.into_any(),
                        ("checkbox", Some(v)) => view! {
                            <label class="check"><input type="checkbox" prop:checked=move || v.get() == "true" on:change=move |ev| v.set(event_target_checked(&ev).to_string())/>{s.label.clone()}</label>
                        }.into_any(),
                        ("select", Some(v)) => view! {
                            <label>{s.label.clone()}
                                <select on:change=move |ev| v.set(event_target_value(&ev))>
                                    {s.options.iter().map(|(k, l)| { let k2 = k.clone(); view! { <option value=k.clone() selected=move || v.get() == k2>{l.clone()}</option> } }).collect_view()}
                                </select>
                            </label>
                        }.into_any(),
                        (kind, Some(v)) => {
                            let password = kind == "password";
                            view! {
                                <label>{s.label.clone()}
                                    <input type=if password { "password" } else { "text" } placeholder=if password { "Unchanged" } else { "" }
                                        prop:value=move || if password && v.get() == "set" { String::new() } else { v.get() }
                                        on:input=move |ev| v.set(event_target_value(&ev))/>
                                </label>
                            }.into_any()
                        }
                        _ => ().into_any(),
                    }
                }).collect_view()}
                <details class="advanced">
                    <summary>"Cookie and browser"</summary>
                    <label>"Cookie (optional)"
                        <input type="password" placeholder="Unchanged" prop:value=move || { let v = field("cookie").get(); if v == "set" { String::new() } else { v } } on:input=move |ev| field("cookie").set(event_target_value(&ev))/>
                    </label>
                    <p class="hint">"For sites Matinee can't sign in to (picture puzzles, two-step sign-in): sign in with your browser, then copy the Cookie header from its developer tools (Network › a request to the site › Request headers)."</p>
                    <label>"User agent (optional)"
                        <input prop:value=move || field("useragent").get() on:input=move |ev| field("useragent").set(event_target_value(&ev))/>
                    </label>
                    <p class="hint">"Some sites tie the cookie to your browser: paste that browser's User-Agent too."</p>
                </details>
                <fieldset class="opts">
                    <legend>"Use it for"</legend>
                    <label class="check" title="Checked every few minutes for new releases (Sonarr/Radarr's RSS sync)"><input type="checkbox" prop:checked=move || rss.get() on:change=move |ev| rss.set(event_target_checked(&ev))/>"New releases (RSS)"</label>
                    <label class="check" title="Searches Matinee or the apps start by themselves"><input type="checkbox" prop:checked=move || auto.get() on:change=move |ev| auto.set(event_target_checked(&ev))/>"Automatic searches"</label>
                    <label class="check" title="Stream now and the Search page"><input type="checkbox" prop:checked=move || inter.get() on:change=move |ev| inter.set(event_target_checked(&ev))/>"Searches by hand"</label>
                    <label class="check" title="When a site offers both, send the magnet (debrid wants magnets)"><input type="checkbox" prop:checked=move || magnet.get() on:change=move |ev| magnet.set(event_target_checked(&ev))/>"Prefer magnet links"</label>
                </fieldset>
                <div class="grid-2">
                    <label>"Priority"<input type="number" min="1" max="50" prop:value=move || priority.get().to_string() on:input=move |ev| priority.set(event_target_value(&ev).parse().unwrap_or(25))/></label>
                    <label>"Minimum seeders"{num_input(min_seeders, "1")}</label>
                </div>
                <p class="hint">"Priority 1–50: lower is searched first and wins ties. Releases with fewer seeders are left out."</p>
                <details class="advanced">
                    <summary>"Seeding goals and limits"</summary>
                    <div class="grid-2">
                        <label>"Seed ratio"{num_input(ratio, "none")}</label>
                        <label>"Seed time (minutes)"{num_input(seed_time, "none")}</label>
                        <label>"Season pack seed time (minutes)"{num_input(pack_time, "none")}</label>
                    </div>
                    <p class="hint">"For private trackers: passed to Sonarr/Radarr with each release so qBittorrent keeps seeding long enough."</p>
                    <div class="grid-2">
                        <label>"Searches allowed"{num_input(qlimit, "no limit")}</label>
                        <label>"Downloads allowed"{num_input(glimit, "no limit")}</label>
                        <label>"Per"
                            <select on:change=move |ev| unit.set(event_target_value(&ev))>
                                <option value="day" selected=move || unit.get() != "hour">"day"</option>
                                <option value="hour" selected=move || unit.get() == "hour">"hour"</option>
                            </select>
                        </label>
                    </div>
                    <p class="hint">"Sites with API limits: once used up, the site is skipped until the period is over."</p>
                    <label class="check"><input type="checkbox" prop:checked=move || debug.get() on:change=move |ev| debug.set(event_target_checked(&ev))/>"Log requests"</label>
                    <p class="hint">"Writes each request and the start of each reply to System › Logs (passwords, keys and cookies hidden). For finding out why a site stopped working; turn it off afterwards."</p>
                </details>
                <label>"Tags"<input placeholder="anime, kids" prop:value=move || tags.get() on:input=move |ev| tags.set(event_target_value(&ev))/></label>
                {feed_url.map(|u| view! {
                    <details class="advanced" on:toggle=move |_| if feed.get_untracked().is_none() { spawn_local(async move { if let Ok(k) = api::feed_key().await { feed.set(Some(k)) } }) }>
                        <summary>"Torznab feed for other apps"</summary>
                        <p class="hint">"Add it in any app that takes Torznab (URL, API path /api, and this key)."</p>
                        <code class="selectable">{u}</code>
                        <code class="selectable">{move || feed.get().unwrap_or_else(|| "\u{2026}".into())}</code>
                    </details>
                })}
                <div class="row end">
                    <button class="ghost" on:click=move |_| on_done.run(())>"Cancel"</button>
                    <button class="primary" on:click=submit>"Save"</button>
                </div>
            </div>
        </div>
    }
}

// ---------- Search ----------

/// The Search page on its own (Downloads › Search).
#[component]
pub fn SearchSites() -> impl IntoView {
    let ctx = ctx();
    let list = RwSignal::new(None::<Vec<IndexerInfo>>);
    spawn_local(async move {
        match api::indexers().await {
            Ok(l) => list.set(Some(l)),
            Err(e) => ctx.fail(e),
        }
    });
    view! { <SearchPage list=list/> }
}

#[component]
fn SearchPage(list: RwSignal<Option<Vec<IndexerInfo>>>) -> impl IntoView {
    let ctx = ctx();
    let q = RwSignal::new(String::new());
    let kind = RwSignal::new("search".to_owned());
    let cat = RwSignal::new(String::new());
    let picked = RwSignal::new(Vec::<i64>::new());
    let busy = RwSignal::new(false);
    let reply = RwSignal::new(None::<SourcesReply>);
    let filter = RwSignal::new(String::new());
    let sort = RwSignal::new("seeders".to_owned());
    let run = move || {
        let term = q.get_untracked();
        if term.trim().is_empty() {
            return;
        }
        busy.set(true);
        let ids = picked.get_untracked().iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let (k, c) = (kind.get_untracked(), cat.get_untracked());
        spawn_local(async move {
            match api::manual_search(&term, &k, &c, &ids).await {
                Ok(r) => reply.set(Some(r)),
                Err(e) => ctx.fail(e),
            }
            busy.set(false);
        });
    };
    let rows = move || {
        let r = reply.get()?;
        let f = filter.get().to_lowercase();
        let mut v: Vec<Source> = r.sources.into_iter().filter(|s| f.is_empty() || s.title.to_lowercase().contains(&f) || s.indexer.to_lowercase().contains(&f)).collect();
        match sort.get().as_str() {
            "size" => v.sort_by(|a, b| b.size.cmp(&a.size)),
            "age" => v.sort_by(|a, b| b.date.cmp(&a.date)),
            "title" => v.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
            "indexer" => v.sort_by(|a, b| a.indexer.cmp(&b.indexer)),
            "cached" => v.sort_by(|a, b| b.cached.cmp(&a.cached).then(b.seeders.cmp(&a.seeders))),
            _ => v.sort_by(|a, b| b.seeders.cmp(&a.seeders)),
        }
        Some(v)
    };
    view! {
        <form class="search-form card" on:submit=move |ev| { ev.prevent_default(); run(); }>
            <div class="row wrap">
                <input class="grow" type="search" placeholder="Words, or ids like {ImdbId:tt0133093} {Season:1} {Episode:2}" prop:value=move || q.get() on:input=move |ev| q.set(event_target_value(&ev))/>
                <select title="Kind of search" on:change=move |ev| kind.set(event_target_value(&ev))>
                    <option value="search">"Anything"</option>
                    <option value="tv">"TV"</option>
                    <option value="movie">"Movies"</option>
                </select>
                <select title="Category" on:change=move |ev| cat.set(event_target_value(&ev))>
                    <option value="">"All categories"</option>
                    <option value="2000">"Movies"</option>
                    <option value="2045">"Movies › 4K"</option>
                    <option value="5000">"TV"</option>
                    <option value="5045">"TV › 4K"</option>
                    <option value="5070">"TV › Anime"</option>
                    <option value="5060">"TV › Sport"</option>
                    <option value="3000">"Audio"</option>
                    <option value="7000">"Books"</option>
                    <option value="4000">"PC"</option>
                    <option value="8000">"Other"</option>
                </select>
                <button class="primary" disabled=move || busy.get()>{move || if busy.get() { "Searching\u{2026}" } else { "Search" }}</button>
            </div>
            <div class="chips scroll">
                <button type="button" class="chip" class:active=move || picked.get().is_empty() on:click=move |_| picked.set(Vec::new())>"Every site"</button>
                {move || list.get().unwrap_or_default().into_iter().filter(|i| i.enabled).map(|i| { let id = i.id; view! {
                    <button type="button" class="chip" class:active=move || picked.get().contains(&id)
                        on:click=move |_| picked.update(|p| if let Some(x) = p.iter().position(|x| *x == id) { p.remove(x); } else { p.push(id); })>{i.name.clone()}</button>
                } }).collect_view()}
            </div>
        </form>
        {move || reply.get().map(|r| view! {
            <div class="row wrap results-head">
                <span class="muted small grow">{format!("{} results from {}", r.sources.len(), r.searched.len())}</span>
                <input type="search" placeholder="Filter" prop:value=move || filter.get() on:input=move |ev| filter.set(event_target_value(&ev))/>
                <select title="Sort" on:change=move |ev| sort.set(event_target_value(&ev))>
                    <option value="seeders">"Most seeders"</option>
                    <option value="cached">"On Premiumize first"</option>
                    <option value="age">"Newest"</option>
                    <option value="size">"Largest"</option>
                    <option value="title">"Title"</option>
                    <option value="indexer">"Site"</option>
                </select>
            </div>
            {(!r.errors.is_empty()).then(|| view! { <p class="error small">{r.errors.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join(" · ")}</p> })}
        })}
        <ul class="search-results">
            {move || rows().unwrap_or_default().into_iter().map(|s| view! { <ResultRow s=s/> }).collect_view()}
        </ul>
    }
}

#[component]
fn ResultRow(s: Source) -> impl IntoView {
    let ctx = ctx();
    let busy = RwSignal::new(false);
    let src = SourceRef { title: s.title.clone(), magnet: s.magnet.clone(), download: s.download.clone().or(s.details.clone()), infohash: s.infohash.clone(), indexer_id: s.indexer_id };
    let src = StoredValue::new(src);
    let grab = move |route: &'static str| {
        busy.set(true);
        spawn_local(async move {
            match api::grab(&src.get_value(), route).await {
                Ok(m) => ctx.say(m, true),
                Err(e) => ctx.fail(e),
            }
            busy.set(false);
        });
    };
    let res = match s.resolution {
        2160 => "4K",
        1080 => "1080p",
        720 => "720p",
        0 => "",
        _ => "SD",
    };
    let magnet = s.magnet.clone();
    view! {
        <li class="search-result card">
            <div class="grow min0">
                <div class="result-title" title=s.title.clone()>
                    {match s.details.clone() { Some(d) => view! { <a href=d target="_blank" rel="noopener noreferrer">{s.title.clone()}</a> }.into_any(), None => view! { <span>{s.title.clone()}</span> }.into_any() }}
                </div>
                <div class="row wrap tight muted small">
                    {s.cached.then(|| view! { <span class="chip tag" title="Premiumize has it: ready at once">"On Premiumize"</span> })}
                    {(!res.is_empty()).then(|| view! { <span class="chip">{res}</span> })}
                    {(!s.source.is_empty()).then(|| view! { <span class="chip">{s.source.clone()}</span> })}
                    <span>{s.indexer.clone()}</span>
                    <span>{size_text(s.size)}</span>
                    <span title="Seeders / leechers">{format!("{} / {}", s.seeders.map(|x| x.to_string()).unwrap_or("?".into()), s.leechers.map(|x| x.to_string()).unwrap_or("?".into()))}</span>
                    {s.date.clone().map(|d| view! { <span>{crate::when(&d)}</span> })}
                    {s.categories.first().map(|c| view! { <span>{cat_label(c / 1000 * 1000)}</span> })}
                </div>
            </div>
            <div class="row wrap end">
                <button class="ghost small" disabled=move || busy.get() title="Send to Premiumize (download it there, then to the drive)" on:click=move |_| grab("premiumize")>"Premiumize"</button>
                <button class="ghost small" disabled=move || busy.get() title="Send to qBittorrent" on:click=move |_| grab("qbittorrent")>"qBittorrent"</button>
                {magnet.map(|m| view! {
                    <button class="ghost small icon-only" title="Copy the magnet link" aria-label="Copy magnet"
                        on:click=move |_| { if let Some(w) = web_sys::window() { let _ = w.navigator().clipboard().write_text(&m); } ctx.say("Magnet link copied", true); }>"⧉"</button>
                })}
            </div>
        </li>
    }
}

// ---------- Stats ----------

#[component]
fn Stats() -> impl IntoView {
    let ctx = ctx();
    let days = RwSignal::new(30i64);
    let stats = RwSignal::new(None::<Vec<IndexerStats>>);
    Effect::new(move |_| {
        let d = days.get();
        spawn_local(async move {
            match api::indexer_stats(d).await {
                Ok(s) => stats.set(Some(s)),
                Err(e) => ctx.fail(e),
            }
        });
    });
    view! {
        <div class="row wrap">
            <p class="muted grow">"Slow or failing sites hold searches up; sites that never give anything can go."</p>
            <select on:change=move |ev| days.set(event_target_value(&ev).parse().unwrap_or(30))>
                <option value="7">"Last 7 days"</option>
                <option value="30" selected>"Last 30 days"</option>
                <option value="90">"Last 90 days"</option>
            </select>
        </div>
        {move || stats.get().map(|s| {
            let max_ms = s.iter().map(|x| x.avg_ms).max().unwrap_or(1).max(1);
            let max_q = s.iter().map(|x| x.queries).max().unwrap_or(1).max(1);
            view! {
                <ul class="stats-list">
                    {s.into_iter().map(|x| {
                        let fail = if x.queries > 0 { x.failed * 100 / x.queries } else { 0 };
                        let fail_class = if fail > 25 { "error" } else { "" };
                        view! {
                            <li class="card stat-row">
                                <div class="row wrap">
                                    <strong class="grow">{x.name.clone()}</strong>
                                    <span class="muted small">{x.by_source.iter().map(|(s, n)| format!("{s} {n}")).collect::<Vec<_>>().join(" · ")}</span>
                                </div>
                                <div class="stat-bars">
                                    <span class="small">"Searches"</span>
                                    <span class="bar"><span style=format!("width: {}%", x.queries * 100 / max_q)></span></span>
                                    <span class="small num">{format!("{} ({} RSS)", x.queries, x.rss)}</span>
                                    <span class="small">"Answer time"</span>
                                    <span class="bar slow"><span style=format!("width: {}%", x.avg_ms * 100 / max_ms)></span></span>
                                    <span class="small num">{if x.avg_ms > 0 { format!("{:.1} s", x.avg_ms as f64 / 1000.0) } else { "–".into() }}</span>
                                </div>
                                <div class="row wrap tight muted small">
                                    <span class=fail_class>{format!("{} failed ({fail}%)", x.failed)}</span>
                                    <span>{format!("{} results", x.results)}</span>
                                    <span>{format!("{} downloads{}", x.grabs, if x.failed_grabs > 0 { format!(", {} failed", x.failed_grabs) } else { String::new() })}</span>
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }
        })}
    }
}

// ---------- History ----------

#[component]
fn History(list: RwSignal<Option<Vec<IndexerInfo>>>) -> impl IntoView {
    let ctx = ctx();
    let indexer = RwSignal::new(None::<i64>);
    let kind = RwSignal::new(String::new());
    let failed = RwSignal::new(false);
    let rows = RwSignal::new(Vec::<QueryLog>::new());
    let more = RwSignal::new(true);
    let open = RwSignal::new(None::<i64>);
    let fetch = move |reset: bool| {
        let before = if reset { None } else { rows.get_untracked().last().map(|r| r.id) };
        let (i, k, f) = (indexer.get_untracked(), kind.get_untracked(), failed.get_untracked());
        spawn_local(async move {
            match api::indexer_history(i, &k, f, before).await {
                Ok(r) => {
                    more.set(r.len() == 100);
                    if reset { rows.set(r) } else { rows.update(|v| v.extend(r)) }
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    Effect::new(move |_| {
        indexer.track();
        kind.track();
        failed.track();
        fetch(true);
    });
    view! {
        <div class="row wrap">
            <select on:change=move |ev| indexer.set(event_target_value(&ev).parse().ok())>
                <option value="">"Every site"</option>
                {move || list.get().unwrap_or_default().into_iter().map(|i| view! { <option value=i.id.to_string()>{i.name.clone()}</option> }).collect_view()}
            </select>
            <select on:change=move |ev| kind.set(event_target_value(&ev))>
                <option value="">"Everything"</option>
                <option value="search">"Searches"</option>
                <option value="rss">"RSS checks"</option>
                <option value="grab">"Downloads"</option>
                <option value="test">"Tests"</option>
                <option value="login">"Sign-ins"</option>
            </select>
            <label class="check small"><input type="checkbox" prop:checked=move || failed.get() on:change=move |ev| failed.set(event_target_checked(&ev))/>"Only failures"</label>
        </div>
        <ul class="history-list">
            {move || rows.get().into_iter().map(|r| {
                let id = r.id;
                let what = match r.kind.as_str() {
                    "grab" => r.title.clone().unwrap_or_default(),
                    "login" => "Signed in".to_owned(),
                    "rss" => "New releases".to_owned(),
                    _ => if r.query.is_empty() { "(latest)".to_owned() } else { r.query.clone() },
                };
                view! {
                    <li class="card history-row" class:failed=r.error.is_some() on:click=move |_| open.update(|o| *o = if *o == Some(id) { None } else { Some(id) })>
                        <div class="row wrap tight">
                            <span class=if r.error.is_some() { "dot bad" } else { "dot ok" }></span>
                            <strong class="grow min0 ellipsis">{what}</strong>
                            <span class="muted small">{crate::when(&r.at)}</span>
                        </div>
                        <div class="row wrap tight muted small">
                            <span>{r.indexer.clone()}</span>
                            <span class="chip">{r.kind.clone()}</span>
                            {(!r.source.is_empty()).then(|| view! { <span>{format!("from {}", r.source)}</span> })}
                            {(!matches!(r.kind.as_str(), "login" | "grab")).then(|| view! { <span>{format!("{} results", r.results)}</span> })}
                            <span>{format!("{:.1} s", r.ms as f64 / 1000.0)}</span>
                        </div>
                        {r.error.clone().map(|e| view! { <div class="error small">{e}</div> })}
                        {move || (open.get() == Some(id) && r.params != "[]").then(|| view! { <pre class="params selectable" title="What was sent to the site">{r.params.clone()}</pre> })}
                    </li>
                }
            }).collect_view()}
        </ul>
        {move || more.get().then(|| view! { <div class="row center"><button class="ghost" on:click=move |_| fetch(false)>"Load more"</button></div> })}
    }
}

/// Definition notes carry a little HTML (<b>, <br>); shown as plain text.
fn strip_tags(s: &str) -> String {
    let s = s.replace("<br>", "\n").replace("<br/>", "\n").replace("</br>", "\n");
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"")
}
