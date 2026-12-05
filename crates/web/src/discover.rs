//! Discover, laid out like Seerr: rows of posters (trending, popular, coming
//! soon, top rated, by genre), in the library or not. Every card opens the
//! title's page; on hover it offers Add (owner) / Request (adults) / Ask
//! (kids), Stream, the watchlist and (owner) Block. Movies out on digital or
//! disc say "On video", and a toggle shows only those; another ("Released
//! only", on unless turned off) leaves out what isn't out yet. Both are kept
//! in this browser.

use crate::api;
use crate::ctx;
use crate::library::img;
use crate::requests::RequestDialog;
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;

fn badge(status: &str) -> Option<(&'static str, &'static str)> {
    match status {
        "available" => Some(("Here", "ok")),
        "partial" => Some(("Partly here", "ok")),
        "pending" => Some(("Asked", "wait")),
        "requested" => Some(("On its way", "wait")),
        "blocked" => Some(("Blocked", "bad")),
        _ => None,
    }
}

const VIDEO_KEY: &str = "matinee.discover.video";
const RELEASED_KEY: &str = "matinee.discover.released";

/// A Discover filter as last set in this browser.
fn pref(key: &str, default: bool) -> bool {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(key).ok().flatten()).map_or(default, |v| v == "1")
}

fn save_pref(key: &str, on: bool) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(key, if on { "1" } else { "0" });
    }
}

/// Discover's filters: On video only, Released only.
#[derive(Clone, Copy)]
struct DiscoverFilters {
    video: RwSignal<bool>,
    released: RwSignal<bool>,
}

impl DiscoverFilters {
    fn new() -> Self {
        DiscoverFilters { video: RwSignal::new(pref(VIDEO_KEY, false)), released: RwSignal::new(pref(RELEASED_KEY, true)) }
    }
}

/// The two filter toggles.
#[component]
fn FilterToggles(filters: DiscoverFilters, on_change: Callback<()>) -> impl IntoView {
    let toggle = move |sig: RwSignal<bool>, key: &'static str, label: &'static str, tip: &'static str| view! {
        <button type="button" class="chip video-toggle" class:active=move || sig.get() aria-pressed=move || sig.get().to_string() title=tip
            on:click=move |_| { let on = !sig.get_untracked(); sig.set(on); save_pref(key, on); on_change.run(()); }>
            {move || if sig.get() { format!("✓ {label}") } else { label.to_owned() }}
        </button>
    };
    view! {
        {toggle(filters.released, RELEASED_KEY, "Released only", "Leave out movies and shows that aren't out yet")}
        {toggle(filters.video, VIDEO_KEY, "On video only", "Only movies already out on digital or disc (shows stay)")}
    }
}

fn entry_of(it: &DiscoverItem) -> ListEntry {
    ListEntry {
        kind: it.kind.clone(),
        title_id: it.title_id,
        tmdb_id: it.tmdb_id,
        tvdb_id: it.tvdb_id,
        imdb_id: it.imdb_id.clone(),
        name: it.name.clone(),
        year: it.year,
        poster: it.poster.clone(),
        ..Default::default()
    }
}

/// A title's page: in the library already, or put there unmonitored first
/// (nothing downloads; its page has Stream and Add). `then` is "" or "/stream".
pub fn open_item(item: &DiscoverItem, then: &'static str) {
    let ctx = ctx();
    let go = move |id: i64| {
        if let Some(w) = web_sys::window() {
            let _ = w.location().set_hash(&format!("title/{id}{then}"));
        }
    };
    if let Some(t) = item.title_id {
        return go(t);
    }
    let body = serde_json::json!({ "kind": item.kind, "tmdb_id": item.tmdb_id, "tvdb_id": item.tvdb_id, "imdb_id": item.imdb_id });
    ctx.say(format!("Opening {}\u{2026}", item.name), true);
    spawn_local(async move {
        match api::discover_open(&body).await {
            Ok(id) => go(id),
            Err(e) => ctx.fail(e),
        }
    });
}

/// One title card, as Seerr draws them: the poster with its kind and status,
/// and on hover what it's about and what you can do. Clicking opens its page.
#[component]
pub fn DiscoverCard(item: DiscoverItem, asking: RwSignal<Option<DiscoverItem>>) -> impl IntoView {
    let ctx = ctx();
    let kid = ctx.is_kid();
    let owner = ctx.is_owner();
    let on_list = RwSignal::new(item.on_watchlist);
    let status = RwSignal::new(item.status.clone());
    let (it2, it3, it4, it5) = (item.clone(), item.clone(), item.clone(), item.clone());
    let toggle_watch = move |ev: leptos::ev::MouseEvent| {
        ev.stop_propagation();
        let e = entry_of(&it2);
        let on = on_list.get_untracked();
        spawn_local(async move {
            let res = if on {
                match e.title_id {
                    Some(t) => api::watchlist_remove_title(t).await,
                    None => match api::watchlist().await {
                        Ok(l) => match l.into_iter().find(|w| (w.tmdb_id.is_some() && w.tmdb_id == e.tmdb_id) || (w.imdb_id.is_some() && w.imdb_id == e.imdb_id)) {
                            Some(w) => api::watchlist_remove(w.id).await,
                            None => Ok(()),
                        },
                        Err(err) => Err(err),
                    },
                }
            } else {
                api::watchlist_add(&e).await.map(drop)
            };
            match res {
                Ok(()) => on_list.set(!on),
                Err(err) => ctx.fail(err),
            }
        });
    };
    let block = move |ev: leptos::ev::MouseEvent| {
        ev.stop_propagation();
        let mut e = entry_of(&it3);
        let Some(reason) = web_sys::window().and_then(|w| w.prompt_with_message(&format!("Block {}? It can't be requested and kids won't see it. Reason (optional):", e.name)).ok().flatten()) else { return };
        e.reason = reason;
        spawn_local(async move {
            match api::block(&e).await {
                Ok(_) => {
                    status.set("blocked".into());
                    ctx.say(format!("Blocked {}", e.name), true);
                }
                Err(err) => ctx.fail(err),
            }
        });
    };
    // Owners add straight away (Matinee watches for it and downloads it);
    // adults request; kids ask.
    let adding = RwSignal::new(false);
    let add = move |ev: leptos::ev::MouseEvent| {
        ev.stop_propagation();
        if !owner {
            asking.set(Some(it4.clone()));
            return;
        }
        let it = it4.clone();
        adding.set(true);
        spawn_local(async move {
            let req = NewRequest {
                title_id: it.title_id,
                kind: it.kind.clone(),
                tmdb_id: it.tmdb_id,
                tvdb_id: it.tvdb_id,
                imdb_id: it.imdb_id.clone(),
                name: it.name.clone(),
                year: it.year,
                poster: it.poster.clone(),
                overview: it.overview.clone(),
                ..Default::default()
            };
            match api::create_request(&req).await {
                Ok(_) => {
                    status.set("requested".into());
                    ctx.say(format!("Added {}: Matinee is looking for it.", it.name), true);
                }
                Err(e) => ctx.fail(e),
            }
            adding.set(false);
        });
    };
    let stream = move |ev: leptos::ev::MouseEvent| {
        ev.stop_propagation();
        open_item(&it5, "/stream");
    };
    let open = {
        let it = item.clone();
        move |_| {
            if kid && !(it.allowed && it.title_id.is_some()) {
                asking.set(Some(it.clone()));
            } else {
                open_item(&it, "");
            }
        }
    };
    let can_add = move || matches!(status.get().as_str(), "" | "none");
    let show = item.kind != "movie";
    view! {
        <div class="sr-card" role="button" tabindex="0" title=item.name.clone() on:click=open>
            {item.poster.clone().map(|p| view! { <img src=img(&p, 300) alt="" loading="lazy"/> })}
            {item.poster.is_none().then(|| view! { <div class="sr-noposter">{item.name.clone()}</div> })}
            <span class=if show { "sr-kind series" } else { "sr-kind movie" }>{if show { "SERIES" } else { "MOVIE" }}</span>
            {move || badge(&status.get()).map(|(t, c)| view! { <span class=format!("sr-status {c}") title=t>{match c { "ok" => "✓", "wait" => "●", _ => "⊘" }}</span> })}
            <div class="sr-hover">
                <div class="sr-year">{[
                    item.year.map(|y| y.to_string()),
                    item.on_video.then(|| item.video_date.as_ref().map_or("on video".to_owned(), |d| format!("on video since {d}"))),
                ].into_iter().flatten().collect::<Vec<_>>().join(" · ")}</div>
                <div class="sr-title">{item.name.clone()}</div>
                <div class="sr-overview">{item.overview.clone()}</div>
                <div class="sr-actions">
                    {move || (can_add() && !kid).then(|| view! {
                        <button class="sr-btn primary" disabled=move || adding.get() on:click=add.clone()
                            title=if owner { "Add it: Matinee watches for it and downloads it" } else { "Ask for it to be added" }>
                            {if owner { "＋ Add" } else { "Request" }}
                        </button>
                    })}
                    {(!kid).then(|| view! { <button class="sr-btn" title="Stream it now: nothing is saved on the drive" on:click=stream>"▶ Stream"</button> })}
                    {kid.then(|| view! { <button class="sr-btn primary" title="A grown-up gets a message and can say yes">"Ask"</button> })}
                    <button class="sr-btn icon" class:on=move || on_list.get() title=move || if on_list.get() { "On your watchlist (remove)" } else { "Add to your watchlist" }
                        aria-label="Watchlist" on:click=toggle_watch>{move || if on_list.get() { "✓" } else { "☆" }}</button>
                    {(owner && status.get_untracked() != "blocked").then(|| view! {
                        <button class="sr-btn icon danger" title="Block: can't be requested, and kids won't see it" aria-label="Block" on:click=block>"⊘"</button>
                    })}
                </div>
            </div>
            {item.rating.map(|r| view! { <span class="sr-rating">{format!("★ {r:.1}")}</span> })}
            {item.on_video.then(|| view! { <span class="sr-video">"ON VIDEO"</span> })}
        </div>
    }
}

/// Opens the request dialog for a Discover item.
#[component]
pub fn AskHost(asking: RwSignal<Option<DiscoverItem>>, on_done: Callback<()>) -> impl IntoView {
    view! {
        {move || asking.get().map(|it| {
            let req = NewRequest {
                title_id: it.title_id,
                kind: it.kind.clone(),
                tmdb_id: it.tmdb_id,
                tvdb_id: it.tvdb_id,
                imdb_id: it.imdb_id.clone(),
                name: it.name.clone(),
                year: it.year,
                poster: it.poster.clone(),
                overview: it.overview.clone(),
                ..Default::default()
            };
            view! { <RequestDialog item=req seasons=Vec::new() on_done=Callback::new(move |ok: bool| { asking.set(None); if ok { on_done.run(()) } })/> }
        })}
    }
}

#[component]
pub fn Discover() -> impl IntoView {
    let ctx = ctx();
    let rows = RwSignal::new(None::<Vec<DiscoverRow>>);
    // (row key, title, genre: set when opened from the genre bar).
    let browsing = RwSignal::new(None::<(String, String, String)>);
    let genres = RwSignal::new(Vec::<String>::new());
    let asking = RwSignal::new(None::<DiscoverItem>);
    let q = RwSignal::new(String::new());
    let results = RwSignal::new(None::<Vec<DiscoverItem>>);
    let filters = DiscoverFilters::new();
    let load = move || {
        let (v, r) = (filters.video.get_untracked(), filters.released.get_untracked());
        spawn_local(async move {
            match api::discover_rows(v, r).await {
                Ok(r) => rows.set(Some(r)),
                Err(e) => {
                    ctx.fail(e);
                    rows.set(Some(Vec::new()));
                }
            }
        })
    };
    // Rows and genres again whenever Incognito switches: Erotica (the last
    // row and the last genre) is only there while it's on.
    let private = Memo::new(move |_| ctx.me.with(|m| m.as_ref().is_some_and(|m| m.private)));
    Effect::new(move |_| {
        if !private.get() && browsing.with_untracked(|b| b.as_ref().is_some_and(|(k, _, g)| k == "genre_erotica" || g == "Erotica")) {
            browsing.set(None);
        }
        load();
        spawn_local(async move {
            if let Ok(g) = api::discover_genres().await {
                genres.set(g);
            }
        });
    });
    let search = move || {
        let term = q.get_untracked();
        if term.trim().len() < 2 {
            results.set(None);
            return;
        }
        spawn_local(async move {
            match api::discover_search(&term).await {
                Ok(r) => results.set(Some(r)),
                Err(e) => ctx.fail(e),
            }
        });
    };
    view! {
        {move || match browsing.get() {
            Some((key, title, genre)) => view! { <Browse key=key title=title genre=genre asking=asking filters=filters on_back=Callback::new(move |_| { browsing.set(None); load(); })/> }.into_any(),
            None => view! {
                <h1>"Discover"</h1>
                <form class="row discover-search" on:submit=move |ev| { ev.prevent_default(); search(); }>
                    <input class="grow" type="search" placeholder="Search every movie and show" prop:value=move || q.get()
                        on:input=move |ev| { q.set(event_target_value(&ev)); if q.get_untracked().is_empty() { results.set(None) } }/>
                    <button class="primary">"Search"</button>
                    <FilterToggles filters=filters on_change=Callback::new(move |_| { rows.set(None); load(); })/>
                </form>
                {move || (results.get().is_none() && !genres.get().is_empty()).then(|| view! {
                    <div class="chips scroll genre-bar" aria-label="Genres">
                        {genres.get().into_iter().map(|g| { let (g2, g3) = (g.clone(), g.clone()); view! {
                            <button class="chip" title=format!("Popular {} movies and shows", g2.to_lowercase())
                                on:click=move |_| browsing.set(Some(("popular_movies".into(), g3.clone(), g3.clone())))>{g}</button>
                        } }).collect_view()}
                    </div>
                })}
                {move || results.get().map(|r| view! {
                    <section class="lib-row">
                        <h2>"Results"</h2>
                        {if r.is_empty() { view! { <p class="muted">"Nothing found."</p> }.into_any() } else {
                            view! { <div class="discover-grid">{r.into_iter().map(|i| view! { <DiscoverCard item=i asking=asking/> }).collect_view()}</div> }.into_any()
                        }}
                    </section>
                })}
                {move || match rows.get() {
                    None => (0..3).map(|_| view! {
                        <section class="lib-row">
                            <div class="sr-section-head"><h2 class="muted">"\u{2026}"</h2></div>
                            <crate::library::HScroll class="sr-row">{(0..8).map(|_| view! { <div class="sr-skeleton"></div> }).collect_view()}</crate::library::HScroll>
                        </section>
                    }).collect_view().into_any(),
                    Some(r) if r.is_empty() => view! { <p class="muted">"Nothing to show right now."</p> }.into_any(),
                    Some(r) => r.into_iter().map(|row| {
                        let (key, title) = (row.key.clone(), row.title.clone());
                        view! {
                            <section class="lib-row">
                                <div class="sr-section-head">
                                    <h2>{row.title.clone()}</h2>
                                    <button class="ghost small" title="Everything in this row, with a genre filter" on:click=move |_| browsing.set(Some((key.clone(), title.clone(), String::new())))>"See all ›"</button>
                                </div>
                                <crate::library::HScroll class="sr-row">{row.items.into_iter().map(|i| view! { <DiscoverCard item=i asking=asking/> }).collect_view()}</crate::library::HScroll>
                            </section>
                        }
                    }).collect_view().into_any(),
                }}
            }.into_any(),
        }}
        <AskHost asking=asking on_done=Callback::new(move |_| load())/>
    }
}

/// A whole row as a grid with a genre filter, loading more as you scroll
/// (like Seerr), with Load more as a fallback.
#[component]
fn Browse(key: String, title: String, #[prop(optional)] genre: String, asking: RwSignal<Option<DiscoverItem>>, filters: DiscoverFilters, on_back: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let items = RwSignal::new(Vec::<DiscoverItem>::new());
    let page = RwSignal::new(1i64);
    // Opened from the genre bar: the title follows the genre, and Movies / Shows switch.
    let genre_mode = !genre.is_empty();
    let shows = RwSignal::new(key == "popular_series");
    let title = RwSignal::new(title);
    let genre = RwSignal::new(genre);
    let genres = RwSignal::new(Vec::<String>::new());
    let loading = RwSignal::new(false);
    let done = RwSignal::new(false);
    let key = StoredValue::new(key);
    let sentinel = NodeRef::<leptos::html::Div>::new();
    // Watches the end of the grid; re-observed after every page, so a page
    // that doesn't fill the screen loads the next one straight away.
    let observer = StoredValue::new_local(None::<web_sys::IntersectionObserver>);
    let reobserve = move || {
        if let (Some(o), Some(el)) = (observer.get_value(), sentinel.get_untracked()) {
            o.disconnect();
            o.observe(&el);
        }
    };
    let set_kind = move |s: bool| { shows.set(s); key.set_value(if s { "popular_series".into() } else { "popular_movies".into() }); };
    let fetch = move |reset: bool| {
        if reset {
            page.set(1);
            items.set(Vec::new());
            done.set(false);
        }
        loading.set(true);
        let (k, p, g, v, r) = (key.get_value(), page.get_untracked(), genre.get_untracked(), filters.video.get_untracked(), filters.released.get_untracked());
        spawn_local(async move {
            match api::discover_row(&k, p, &g, v, r).await {
                Ok(more) => {
                    if more.is_empty() {
                        done.set(true);
                    }
                    items.update(|v| {
                        for m in more {
                            if !v.iter().any(|x| x.name == m.name && x.year == m.year) {
                                v.push(m);
                            }
                        }
                    });
                }
                Err(e) => {
                    ctx.fail(e);
                    done.set(true);
                }
            }
            loading.set(false);
            reobserve();
        });
    };
    fetch(true);
    Effect::new(move |_| {
        use wasm_bindgen::JsCast;
        let Some(el) = sentinel.get() else { return };
        if observer.get_value().is_some() {
            return;
        }
        let cb = wasm_bindgen::closure::Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
            let seen = entries.iter().any(|e| e.unchecked_into::<web_sys::IntersectionObserverEntry>().is_intersecting());
            if seen && !loading.get_untracked() && !done.get_untracked() && key.get_value() != "watchlist" {
                page.update(|p| *p += 1);
                fetch(false);
            }
        });
        let opts = web_sys::IntersectionObserverInit::new();
        opts.set_root_margin("800px");
        if let Ok(o) = web_sys::IntersectionObserver::new_with_options(cb.as_ref().unchecked_ref(), &opts) {
            o.observe(&el);
            observer.set_value(Some(o));
        }
        cb.forget();
    });
    on_cleanup(move || {
        if let Some(o) = observer.get_value() {
            o.disconnect();
        }
    });
    spawn_local(async move {
        if let Ok(g) = api::discover_genres().await {
            genres.set(g);
        }
    });
    view! {
        <div class="row-head">
            <button class="ghost" on:click=move |_| on_back.run(())>"‹ Discover"</button>
            <h1 class="grow">{move || title.get()}</h1>
            {genre_mode.then(|| view! {
                <div class="segmented">
                    <button class:selected=move || !shows.get() on:click=move |_| { set_kind(false); fetch(true); }>"Movies"</button>
                    <button class:selected=move || shows.get() on:click=move |_| { set_kind(true); fetch(true); }>"Shows"</button>
                </div>
            })}
            <FilterToggles filters=filters on_change=Callback::new(move |_| fetch(true))/>
        </div>
        {(key.get_value() != "watchlist").then(|| view! {
            <div class="chips scroll genre-chips">
                <button class="chip" class:active=move || genre.get().is_empty() on:click=move |_| { genre.set(String::new()); if genre_mode { title.set("Everything popular".into()) } fetch(true); }>"All"</button>
                {move || genres.get().into_iter().map(|g| { let (g2, g3) = (g.clone(), g.clone()); view! {
                    <button class="chip" class:active=move || genre.get() == g2 on:click=move |_| { genre.set(g3.clone()); if genre_mode { title.set(g3.clone()) } fetch(true); }>{g}</button>
                } }).collect_view()}
            </div>
        })}
        <div class="discover-grid">{move || items.get().into_iter().map(|i| view! { <DiscoverCard item=i asking=asking/> }).collect_view()}</div>
        <div class="row center" node_ref=sentinel>
            {move || (!done.get() && key.get_value() != "watchlist").then(|| view! {
                <button class="ghost" disabled=move || loading.get() on:click=move |_| { page.update(|p| *p += 1); fetch(false); }>
                    {move || if loading.get() { "Loading\u{2026}" } else { "Load more" }}
                </button>
            })}
        </div>
    }
}
