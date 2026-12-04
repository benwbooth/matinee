//! The library: home rows, the browsable grid and title pages.

use crate::api::ApiError;
use crate::ctx;
use gloo_net::http::Request;
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;
use serde::de::DeserializeOwned;

async fn get<T: DeserializeOwned>(url: &str) -> Result<T, ApiError> {
    let r = Request::get(url).send().await.map_err(|e| ApiError::Message(e.to_string()))?;
    match r.status() {
        401 => Err(ApiError::Unauthorized),
        200..=299 => r.json().await.map_err(|e| ApiError::Message(e.to_string())),
        _ => Err(ApiError::Message(r.text().await.unwrap_or_default())),
    }
}

fn enc(s: &str) -> String {
    js_sys::encode_uri_component(s).as_string().unwrap_or_default()
}

pub fn img(src: &str, w: u32) -> String {
    format!("/api/img?src={}&w={w}", enc(src))
}

/// The title page shown, from the address (#title/123), so Back works.
pub fn open_title(id: i64) {
    if let Some(w) = web_sys::window() {
        let _ = w.location().set_hash(&format!("title/{id}"));
    }
}

async fn api_watchlist() -> Result<Vec<ListEntry>, ApiError> {
    crate::api::watchlist().await
}

pub fn title_from_hash() -> Option<i64> {
    let hash = web_sys::window()?.location().hash().ok()?;
    // "#title/12", or "#title/12/stream" (open with Stream's releases showing).
    hash.strip_prefix("#title/")?.split('/').next()?.parse().ok()
}

fn initials(title: &str) -> String {
    title.split_whitespace().filter_map(|w| w.chars().next()).filter(|c| c.is_alphanumeric()).take(2).collect()
}

fn fmt_runtime(min: i64) -> String {
    if min <= 0 { String::new() } else if min >= 60 { format!("{}h {}m", min / 60, min % 60) } else { format!("{min}m") }
}

fn fmt_date(iso: &str) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_str(iso));
    if d.get_time().is_nan() {
        return iso.chars().take(10).collect();
    }
    let opts = js_sys::Object::new();
    for (k, v) in [("year", "numeric"), ("month", "short"), ("day", "numeric")] {
        let _ = js_sys::Reflect::set(&opts, &k.into(), &v.into());
    }
    d.to_locale_date_string("default", &opts).as_string().unwrap_or_default()
}

#[component]
pub fn Poster(card: TitleCard, #[prop(optional)] wide: bool) -> impl IntoView {
    let id = card.id;
    let src = if wide { card.fanart.clone().or(card.poster.clone()) } else { card.poster.clone() };
    let progress = match card.position {
        Some(_) => None,
        None if card.kind == "movie" => (card.watched >= 1.0).then_some(1.0),
        None => (card.watched > 0.0).then_some(card.watched),
    };
    let badge = if card.kind == "movie" {
        (card.files == 0).then(|| "Not on the drive".to_owned())
    } else if card.episodes > 0 {
        Some(format!("{}/{}", card.files, card.episodes))
    } else {
        None
    };
    let label = card.title.clone();
    let resume = (card.playable && !card.locked).then(|| crate::player::Target { episode_id: card.episode_id, title_id: card.episode_id.is_none().then_some(id), ..Default::default() });
    let ctx = ctx();
    view! {
        <button class="poster" class:wide=wide class:missing=card.files == 0 class:locked=card.locked title=if card.locked { format!("{label}: ask to watch") } else { label.clone() }
            on:click=move |_| match resume.clone() { Some(t) => ctx.player.set(Some(t)), None => open_title(id) }>
            <div class="poster-art">
                {match src {
                    Some(s) => view! { <img loading="lazy" src=img(&s, if wide { 500 } else { 300 }) alt=""/> }.into_any(),
                    None => view! { <span class="poster-fallback">{initials(&label)}</span> }.into_any(),
                }}
                {badge.map(|b| view! { <span class="poster-badge">{b}</span> })}
                {card.playable.then(|| view! { <span class="poster-play" aria-hidden="true">"▶"</span> })}
                {card.locked.then(|| view! { <span class="poster-lock" aria-label="Ask to watch">"🔒"</span> })}
                {(card.kind == "movie" && card.watched >= 1.0).then(|| view! { <span class="poster-check" title="Watched">"✓"</span> })}
                {progress.filter(|p| *p < 1.0).map(|p| view! { <div class="poster-progress"><div style=format!("width: {:.0}%", p * 100.0)></div></div> })}
            </div>
            <div class="poster-title clamp2">{card.title.clone()}</div>
            <div class="poster-sub ellipsis muted">{card.subtitle.clone().unwrap_or_else(|| card.year.map(|y| y.to_string()).unwrap_or_default())}</div>
        </button>
    }
}

/// A sideways row with page arrows: › on the right while there's more, ‹ on
/// the left once moved; each click glides one screenful.
#[component]
pub fn HScroll(#[prop(optional)] class: &'static str, children: Children) -> impl IntoView {
    let el = NodeRef::<leptos::html::Div>::new();
    let more = RwSignal::new(false);
    let back = RwSignal::new(false);
    let update = move || {
        if let Some(d) = el.get_untracked() {
            let max = d.scroll_width() - d.client_width();
            back.set(d.scroll_left() > 2);
            more.set(d.scroll_left() < max - 2);
        }
    };
    // Posters load in after the first layout: look again a little later.
    Effect::new(move |_| {
        if el.get().is_some() {
            update();
            set_timeout(update, std::time::Duration::from_millis(400));
            set_timeout(update, std::time::Duration::from_millis(1500));
        }
    });
    let page = move |dir: f64| {
        if let Some(d) = el.get_untracked() {
            let o = web_sys::ScrollToOptions::new();
            o.set_left(dir * d.client_width() as f64 * 0.85);
            o.set_behavior(web_sys::ScrollBehavior::Smooth);
            d.scroll_by_with_scroll_to_options(&o);
        }
    };
    view! {
        <div class="hscroll" on:mouseenter=move |_| update()>
            <div class=format!("row-scroll {class}") node_ref=el on:scroll=move |_| update()>{children()}</div>
            <button class="row-arrow left" class:shown=move || back.get() title="Back" aria-label="Back" on:click=move |_| page(-1.0)>"‹"</button>
            <button class="row-arrow right" class:shown=move || more.get() title="More" aria-label="More" on:click=move |_| page(1.0)>"›"</button>
        </div>
    }
}

#[component]
fn Row(row: HomeRow) -> impl IntoView {
    let wide = matches!(row.key.as_str(), "continue" | "next");
    view! {
        <section class="lib-row">
            <h2>{row.title}</h2>
            <HScroll>
                {row.items.into_iter().map(|c| view! { <Poster card=c wide=wide/> }).collect_view()}
            </HScroll>
        </section>
    }
}

/// Rows for the Home page (owner and adults; kids get them with family rules).
#[component]
pub fn HomeRows() -> impl IntoView {
    let ctx = ctx();
    let rows = RwSignal::new(None::<Vec<HomeRow>>);
    // Loads now, and again whenever something is watched (here or elsewhere).
    Effect::new(move |_| {
        ctx.watch_rev.track();
        spawn_local(async move {
            match get::<Vec<HomeRow>>("/api/library/home").await {
                Ok(r) => rows.set(Some(r)),
                Err(ApiError::Message(_)) => rows.set(Some(Vec::new())),
                Err(e) => ctx.fail(e),
            }
        });
    });
    view! {
        {move || rows.get().map(|r| if r.is_empty() {
            view! { <p class="muted">"The library is empty so far. It fills in from Sonarr, Radarr, Sportarr and Jellyfin (System › Tasks › Import the library)."</p> }.into_any()
        } else {
            r.into_iter().map(|row| view! { <Row row=row/> }).collect_view().into_any()
        })}
    }
}

#[component]
pub fn Library() -> impl IntoView {
    let ctx = ctx();
    let kind = RwSignal::new(String::new());
    let q = RwSignal::new(String::new());
    let genre = RwSignal::new(String::new());
    let sort = RwSignal::new("title".to_owned());
    let on_disk = RwSignal::new(true);
    let page = RwSignal::new(None::<LibraryPage>);
    let genres = RwSignal::new(Vec::<String>::new());
    let offset = RwSignal::new(0i64);
    spawn_local(async move {
        if let Ok(g) = get::<Vec<String>>("/api/library/genres").await {
            genres.set(g);
        }
    });
    let load = move |append: bool| {
        let url = format!(
            "/api/library?kind={}&q={}&genre={}&sort={}&on_disk={}&limit=120&offset={}",
            enc(&kind.get_untracked()), enc(&q.get_untracked()), enc(&genre.get_untracked()), sort.get_untracked(), on_disk.get_untracked(), offset.get_untracked()
        );
        spawn_local(async move {
            match get::<LibraryPage>(&url).await {
                Ok(p) => page.update(|old| match (append, old.as_mut()) {
                    (true, Some(o)) => o.items.extend(p.items),
                    _ => *old = Some(p),
                }),
                Err(e) => ctx.fail(e),
            }
        });
    };
    Effect::new(move |_| {
        kind.track();
        genre.track();
        sort.track();
        on_disk.track();
        offset.set(0);
        load(false);
    });
    view! {
        <div class="title-row"><h1>"Library"</h1></div>
        <div class="filters">
            <div class="segmented">
                {[("", "Everything"), ("series", "Shows"), ("movie", "Movies"), ("sports", "Sports")].into_iter().map(|(k, l)| view! {
                    <button class:selected=move || kind.get() == k on:click=move |_| kind.set(k.into())>{l}</button>
                }).collect_view()}
            </div>
            <form class="grow" on:submit=move |ev| { ev.prevent_default(); offset.set(0); load(false); }>
                <input type="search" placeholder="Search the library…" aria-label="Search the library" prop:value=move || q.get()
                    on:input=move |ev| { q.set(event_target_value(&ev)); offset.set(0); load(false); }/>
            </form>
            <select aria-label="Genre" on:change=move |ev| genre.set(event_target_value(&ev))>
                <option value="">"All genres"</option>
                {move || genres.get().into_iter().map(|g| view! { <option value=g.clone()>{g.clone()}</option> }).collect_view()}
            </select>
            <select aria-label="Sort" on:change=move |ev| sort.set(event_target_value(&ev))>
                <option value="title">"A–Z"</option>
                <option value="added">"Recently added"</option>
                {move || (kind.get() != "movie").then(|| view! { <option value="episode">"Newest episode"</option> })}
                <option value="year">"Newest"</option>
                <option value="rating">"Best rated"</option>
            </select>
            <label class="check" title="Hide titles that are only monitored, with nothing on the drive yet">
                <input type="checkbox" prop:checked=move || on_disk.get() on:change=move |ev| on_disk.set(event_target_checked(&ev))/>"On the drive"
            </label>
        </div>
        {move || page.get().map(|p| {
            let more = (p.items.len() as i64) < p.total;
            view! {
                <p class="muted small">{format!("{} titles", p.total)}</p>
                <div class="poster-grid">{p.items.into_iter().map(|c| view! { <Poster card=c/> }).collect_view()}</div>
                {more.then(|| view! { <div class="row center-row"><button on:click=move |_| { offset.update(|o| *o += 120); load(true); }>"Show more"</button></div> })}
            }
        })}
    }
}

#[component]
pub fn TitlePage(id: i64) -> impl IntoView {
    let ctx = ctx();
    let detail = RwSignal::new(None::<TitleDetail>);
    let season = RwSignal::new(None::<i64>);
    // The Stream / Download sheet, when open.
    let sheet = RwSignal::new(None::<crate::sources::SourcesFor>);
    // The "Ask to watch" dialog, when open.
    let asking = RwSignal::new(None::<(NewRequest, Vec<i64>)>);
    let reporting = RwSignal::new(false);
    let on_list = RwSignal::new(false);
    // Cast, makers, ratings, network, where to watch (GET /api/titles/{id}/about).
    let about = RwSignal::new(None::<serde_json::Value>);
    spawn_local(async move {
        if let Ok(a) = get::<serde_json::Value>(&format!("/api/titles/{id}/about")).await {
            about.set(Some(a));
        }
    });
    spawn_local(async move {
        if let Ok(l) = api_watchlist().await {
            on_list.set(l.iter().any(|w| w.title_id == Some(id)));
        }
    });
    spawn_local(async move {
        match get::<TitleDetail>(&format!("/api/titles/{id}")).await {
            Ok(d) => {
                // Start on the first season with something unwatched, else the latest.
                let seasons: Vec<i64> = { let mut s: Vec<i64> = d.episodes.iter().map(|e| e.season).collect(); s.dedup(); s };
                let first = d.episodes.iter().find(|e| e.season > 0 && !e.played && e.file.is_some()).map(|e| e.season).or(seasons.last().copied());
                season.set(first);
                // Opened with Stream (from Discover): the movie's releases straight away.
                let stream = web_sys::window().and_then(|w| w.location().hash().ok()).is_some_and(|h| h.ends_with("/stream"));
                if stream && d.card.kind == "movie" && !ctx.is_kid() {
                    let label = format!("{}{}", d.card.title, d.card.year.map(|y| format!(" ({y})")).unwrap_or_default());
                    sheet.set(Some(crate::sources::SourcesFor { title_id: Some(id), episode_id: None, label }));
                }
                detail.set(Some(d));
            }
            Err(e) => ctx.fail(e),
        }
    });
    // Watched marks and resume points changed (on any device): reload them.
    let reload = move || spawn_local(async move {
        if let Ok(d) = get::<TitleDetail>(&format!("/api/titles/{id}")).await {
            detail.set(Some(d));
        }
    });
    Effect::new(move |first: Option<()>| {
        ctx.watch_rev.track();
        if first.is_some() {
            reload();
        }
    });
    // POST /api/watched, then reload (the change feed also tells other devices).
    let mark = move |body: serde_json::Value| spawn_local(async move {
        match crate::api::mark_watched(&body).await {
            Ok(()) => reload(),
            Err(e) => ctx.fail(e),
        }
    });
    let back = move |_| {
        if let Some(w) = web_sys::window() {
            let _ = w.history().map(|h| h.back());
        }
    };
    view! {
        {move || detail.get().map(|d| {
            let c = d.card.clone();
            let mut facts: Vec<String> = Vec::new();
            if let Some(y) = c.year { facts.push(y.to_string()); }
            if !c.certification.is_empty() { facts.push(c.certification.clone()); }
            if d.runtime > 0 { facts.push(fmt_runtime(d.runtime)); }
            if let Some(r) = c.rating { facts.push(format!("★ {r:.1}")); }
            if !d.studio.is_empty() { facts.push(d.studio.clone()); }
            if !d.status.is_empty() && c.kind != "movie" { facts.push(d.status.clone()); }
            let seasons: Vec<i64> = { let mut s: Vec<i64> = d.episodes.iter().map(|e| e.season).collect(); s.sort(); s.dedup(); s };
            let episodes = d.episodes.clone();
            let series_name = c.title.clone();
            let c_locked = c.locked;
            let kid = ctx.is_kid();
            let today = js_sys::Date::new_0().to_iso_string().as_string().unwrap_or_default()[..10].to_owned();
            // Play: the movie, or the episode in progress, else the first unwatched one on the drive.
            let play_target: Option<(crate::player::Target, String)> = if c.kind == "movie" {
                (c.files > 0).then(|| (crate::player::Target { title_id: Some(c.id), ..Default::default() }, if d.position >= 10 { "▶ Resume".to_owned() } else { "▶ Play".to_owned() }))
            } else {
                let on_drive = |e: &&EpisodeRow| e.file.is_some() && e.season > 0;
                d.episodes.iter().filter(on_drive).find(|e| e.position >= 10)
                    .map(|e| (e, "Resume"))
                    .or_else(|| d.episodes.iter().filter(on_drive).find(|e| !e.played).map(|e| (e, "Play")))
                    .or_else(|| d.episodes.iter().find(|e| e.file.is_some()).map(|e| (e, "Play")))
                    .map(|(e, verb)| (crate::player::Target { episode_id: Some(e.id), ..Default::default() }, format!("▶ {verb} S{}E{}", e.season, e.number)))
            };
            let links: Vec<(String, String)> = d.ids.iter().filter_map(|(k, v)| match k.as_str() {
                "tmdb" => Some(("TMDB".into(), format!("https://www.themoviedb.org/{}/{v}", if c.kind == "movie" { "movie" } else { "tv" }))),
                "imdb" => Some(("IMDb".into(), format!("https://www.imdb.com/title/{v}/"))),
                "tvdb" => Some(("TVDB".into(), format!("https://thetvdb.com/?tab=series&id={v}"))),
                _ => None,
            }).collect();
            view! {
                <div class="title-page">
                    <div class="backdrop" style=c.fanart.as_ref().map(|f| format!("background-image: url('{}')", img(f, 1280))).unwrap_or_default()></div>
                    <button class="ghost back" on:click=back>"‹ Back"</button>
                    <div class="title-head">
                        <div class="title-poster">
                            {c.poster.clone().map(|p| view! { <img src=img(&p, 500) alt=""/> })}
                        </div>
                        <div class="title-info">
                            <h1>{c.title.clone()}</h1>
                            {d.original_title.clone().filter(|o| *o != c.title).map(|o| view! { <p class="muted">{o}</p> })}
                            <p class="facts-line muted">{facts.join(" · ")}</p>
                            <div class="chips">{d.genres.iter().map(|g| view! { <span class="chip">{g.clone()}</span> }).collect_view()}</div>
                            <p class="overview">{d.overview.clone()}</p>
                            {move || about.get().map(|a| {
                                let st = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_owned();
                                let ratings: Vec<(String, String, String, String)> = a["ratings"].as_array().cloned().unwrap_or_default().iter().map(|r| (st(r, "source"), st(r, "label"), st(r, "value"), st(r, "url"))).collect();
                                let mut line: Vec<String> = Vec::new();
                                let network = st(&a, "network");
                                if !network.is_empty() { line.push(network); }
                                let makers: Vec<String> = a["makers"].as_array().cloned().unwrap_or_default().iter().map(|m| st(m, "name")).collect();
                                if !makers.is_empty() {
                                    let created = a["makers"][0]["role"].as_str() == Some("Creator");
                                    line.push(format!("{} {}", if created { "Created by" } else { "Directed by" }, makers.join(", ")));
                                }
                                let writers: Vec<String> = a["writers"].as_array().cloned().unwrap_or_default().iter().filter_map(|w| w.as_str().map(str::to_owned)).take(4).collect();
                                if !writers.is_empty() { line.push(format!("Written by {}", writers.join(", "))); }
                                let awards = st(&a, "awards");
                                if !awards.is_empty() { line.push(awards); }
                                let providers: Vec<(String, String, String)> = a["providers"].as_array().cloned().unwrap_or_default().iter().map(|p| (st(p, "name"), st(p, "logo"), st(p, "kind"))).collect();
                                let link = st(&a, "providers_link");
                                view! {
                                    {(!ratings.is_empty()).then(|| view! {
                                        <div class="ratings">{ratings.into_iter().map(|(src, label, value, url)| view! {
                                            <a class=format!("rating {src}") href=if url.is_empty() { "javascript:void(0)".to_owned() } else { url } target="_blank" rel="noopener noreferrer">
                                                <span class="rating-dot"></span><span class="muted">{label}</span><strong>{value}</strong>
                                            </a>
                                        }).collect_view()}</div>
                                    })}
                                    {(!line.is_empty()).then(|| view! { <p class="muted credits-line">{line.join("  ·  ")}</p> })}
                                    {(!providers.is_empty()).then(|| view! {
                                        <div class="providers">
                                            <span class="muted small">"Where to watch"</span>
                                            {providers.into_iter().map(|(name, logo, kind)| view! {
                                                <span class="provider" title=format!("{name} ({kind})")>{(!logo.is_empty()).then(|| view! { <img src=img(&logo, 92) alt=name.clone()/> })}</span>
                                            }).collect_view()}
                                            {(!link.is_empty()).then(|| view! { <a class="small" href=link target="_blank" rel="noopener noreferrer">"JustWatch ›"</a> })}
                                        </div>
                                    })}
                                }
                            })}
                            <div class="row wrap">
                                {(!c.locked).then(|| play_target.clone().map(|(t, label)| {
                                    view! {
                                        <button class="primary" on:click=move |_| ctx.player.set(Some(t.clone()))>{label}</button>

                                    }
                                }))}
                                {(!kid && !c.locked && !d.monitored && c.kind != "sports").then(|| {
                                    let owner = ctx.is_owner();
                                    let adding = RwSignal::new(false);
                                    view! {
                                        <button class="ghost" disabled=move || adding.get()
                                            title=if owner { "Add it to the library: Matinee watches for it and downloads it (new episodes too)" } else { "Ask for it to be added to the library" }
                                            on:click=move |_| {
                                                adding.set(true);
                                                spawn_local(async move {
                                                    match crate::api::create_request(&NewRequest { title_id: Some(id), ..Default::default() }).await {
                                                        Ok(_) => {
                                                            ctx.say(if owner { "Added: Matinee is looking for it." } else { "Asked." }, true);
                                                            if let Ok(d) = get::<TitleDetail>(&format!("/api/titles/{id}")).await { detail.set(Some(d)); }
                                                        }
                                                        Err(e) => ctx.fail(e),
                                                    }
                                                    adding.set(false);
                                                });
                                            }>{if owner { "＋ Add" } else { "Request" }}</button>
                                    }
                                })}
                                {c.locked.then(|| {
                                    let req = NewRequest { title_id: Some(c.id), ..Default::default() };
                                    let seasons_list: Vec<i64> = if c.kind == "movie" { Vec::new() } else { seasons.iter().copied().filter(|s| *s > 0).collect() };
                                    view! { <button class="primary" title="A grown-up gets a message and can say yes" on:click=move |_| asking.set(Some((req.clone(), seasons_list.clone())))>"🔒 Ask to watch"</button> }
                                })}
                                {(c.kind == "movie" && !ctx.is_kid()).then(|| {
                                    let (id, label) = (c.id, format!("{}{}", c.title, c.year.map(|y| format!(" ({y})")).unwrap_or_default()));
                                    let none_here = c.files == 0;
                                    view! {
                                        <button class=if none_here { "primary" } else { "ghost" }
                                            title="Releases from your indexers: stream one now (Premiumize) or download it"
                                            on:click=move |_| sheet.set(Some(crate::sources::SourcesFor { title_id: Some(id), episode_id: None, label: label.clone() }))>
                                            {if none_here { "▶ Stream" } else { "More sources" }}
                                        </button>
                                    }
                                })}
                                {d.trailer.clone().map(|t| view! { <a class="button-like" href=format!("https://www.youtube.com/watch?v={t}") target="_blank" rel="noopener noreferrer">"Trailer"</a> })}
                                {links.into_iter().map(|(l, u)| view! { <a class="button-like ghost" href=u target="_blank" rel="noopener noreferrer">{l}</a> }).collect_view()}
                                <button class="ghost" class:on=move || on_list.get() title=move || if on_list.get() { "On your watchlist (remove)" } else { "Add to your watchlist" }
                                    on:click=move |_| {
                                        let on = on_list.get_untracked();
                                        spawn_local(async move {
                                            let r = if on { crate::api::watchlist_remove_title(id).await } else { crate::api::watchlist_add(&ListEntry { title_id: Some(id), ..Default::default() }).await.map(drop) };
                                            match r { Ok(()) => on_list.set(!on), Err(e) => ctx.fail(e) }
                                        });
                                    }>{move || if on_list.get() { "✓ Watchlist" } else { "＋ Watchlist" }}</button>
                                {(!c.locked && (c.kind == "movie" || !d.episodes.is_empty())).then(|| {
                                    let movie = c.kind == "movie";
                                    let all = if movie { d.played } else { c.watched >= 1.0 };
                                    let tip = match (movie, all) {
                                        (true, false) => "Mark the movie watched (on all your devices)",
                                        (true, true) => "Watched: click to mark it not watched (its resume point goes too)",
                                        (false, false) => "Mark every episode watched (not the specials)",
                                        (false, true) => "All watched: click to mark every episode not watched",
                                    };
                                    view! {
                                        <button class="ghost" class:on=all title=tip on:click=move |_| mark(serde_json::json!({ "title_id": id, "played": !all }))>
                                            {if all { "✓ Watched" } else { "Mark watched" }}
                                        </button>
                                    }
                                })}
                                <button class="ghost" title="Report a problem with this (no sound, bad subtitles...)" on:click=move |_| reporting.set(true)>"⚑ Report"</button>
                                {ctx.is_owner().then(|| { let name = c.title.clone(); view! {
                                    <button class="ghost danger" title="Block: can't be requested, and kids won't see it"
                                        on:click=move |_| {
                                            let Some(reason) = web_sys::window().and_then(|w| w.prompt_with_message(&format!("Block {name}? Kids won't see it and it can't be requested. Reason (optional):")).ok().flatten()) else { return };
                                            spawn_local(async move {
                                                match crate::api::block(&ListEntry { title_id: Some(id), reason, ..Default::default() }).await { Ok(_) => ctx.say("Blocked.", true), Err(e) => ctx.fail(e) }
                                            });
                                        }>"⊘ Block"</button>
                                } })}
                            </div>
                            <p class="muted small">
                                {if c.kind == "movie" {
                                    if c.files > 0 { "On the drive".to_owned() } else {
                                        let when = d.release_digital.as_deref().map(|r| format!(" · digital release {}", fmt_date(r))).unwrap_or_default();
                                        format!("Not on the drive yet{when}")
                                    }
                                } else { format!("{} of {} episodes on the drive", c.files, c.episodes) }}
                                {d.monitored.then_some(" · monitored")}
                                {format!(" · from {}", d.source)}
                            </p>
                            {ctx.is_owner().then(|| view! { <crate::wanted::TitleDownloads title_id=id kind=c.kind.clone()/> })}
                            {(ctx.is_owner() && c.kind != "sports").then(|| view! { <crate::subtitles::TitleSubtitles title_id=id/> })}
                        </div>
                    </div>

                    {(!seasons.is_empty()).then(|| view! {
                        <section class="seasons">
                            <div class="tabs">
                                {seasons.iter().map(|s| { let s = *s; view! {
                                    <button class:active=move || season.get() == Some(s) on:click=move |_| season.set(Some(s))>{if s == 0 { "Specials".to_owned() } else if c.kind == "sports" { s.to_string() } else { format!("Season {s}") }}</button>
                                } }).collect_view()}
                            </div>
                            {(!c_locked).then(|| { let eps = episodes.clone(); view! {
                                <div class="row season-actions">
                                    {move || season.get().map(|s| {
                                        let all = eps.iter().filter(|e| e.season == s).all(|e| e.played);
                                        let label = if s == 0 { "specials".to_owned() } else { format!("season {s}") };
                                        view! {
                                            <button class="ghost mini" title=if all { format!("Mark {label} not watched") } else { format!("Mark every episode of {label} watched") }
                                                on:click=move |_| mark(serde_json::json!({ "title_id": id, "season": s, "played": !all }))>
                                                {if all { format!("✓ {} watched", if s == 0 { "Specials".to_owned() } else { format!("Season {s}") }) } else { format!("Mark {label} watched") }}
                                            </button>
                                        }
                                    })}
                                </div>
                            } })}
                            <ul class="episodes">
                                {move || episodes.iter().filter(|e| Some(e.season) == season.get()).cloned().map(|e| view! {
                                    <li class="episode" class:missing=e.file.is_none()>
                                        <span class="ep-num">{e.number}</span>
                                        <div class="grow">
                                            <div class="ep-title">{e.name.clone()}</div>
                                            <div class="muted small">
                                                {e.air_date.as_deref().map(fmt_date)}
                                                {(e.runtime > 0).then(|| format!(" · {}", fmt_runtime(e.runtime)))}
                                                {e.file.as_ref().map(|f| format!(" · {} {}{}", f.resolution, f.quality, if f.hdr.is_empty() { String::new() } else { format!(" {}", f.hdr) }))}
                                            </div>
                                            {(!e.overview.is_empty()).then(|| view! { <p class="ep-overview">{e.overview.clone()}</p> })}
                                            {(e.position > 0).then(|| view! { <div class="poster-progress inline"><div style=format!("width: {:.0}%", (e.position as f64 / (e.runtime.max(1) * 60) as f64 * 100.0).min(100.0))></div></div> })}
                                        </div>
                                        {(!c_locked).then(|| { let (ep, played) = (e.id, e.played); view! {
                                            <button class="ghost ep-watched" class:on=played
                                                title=if played { "Watched: click to mark it not watched" } else { "Mark watched. Shift-click: this and every episode before it" }
                                                on:click=move |ev: leptos::ev::MouseEvent| mark(serde_json::json!({ "episode_id": ep, "played": !played, "up_to": !played && ev.shift_key() }))>
                                                {if played { "✓" } else { "○" }}
                                            </button>
                                        } })}
                                        {match e.file.is_some() {
                                            true if c_locked => view! { <span class="pill">"🔒"</span> }.into_any(),
                                            true => { let ep = e.id; view! { <button class="ghost ep-play" title="Play this episode" on:click=move |_| ctx.player.set(Some(crate::player::Target { episode_id: Some(ep), ..Default::default() }))>"▶"</button> }.into_any() }
                                            false if kid => view! { <span class="pill">"Not here yet"</span> }.into_any(),
                                            false => {
                                                let (ep, label) = (e.id, format!("{} · S{:02}E{:02} · {}", series_name, e.season, e.number, e.name));
                                                let aired = e.air_date.as_deref().is_none_or(|d| d <= today.as_str());
                                                if aired {
                                                    view! { <button class="ghost ep-stream" title="Stream or download this episode"
                                                        on:click=move |_| sheet.set(Some(crate::sources::SourcesFor { title_id: None, episode_id: Some(ep), label: label.clone() }))>"Stream"</button> }.into_any()
                                                } else {
                                                    view! { <span class="pill">"Coming"</span> }.into_any()
                                                }
                                            }
                                        }}
                                    </li>
                                }).collect_view()}
                            </ul>
                        </section>
                    })}

                    {(!d.credits.is_empty() || about.get().is_some_and(|a| a["cast"].as_array().is_some_and(|c| !c.is_empty()))).then(|| view! {
                        <section class="lib-row">
                            <h2>"Cast"</h2>
                            <HScroll class="cast-row">
                                {about.get().and_then(|a| a["cast"].as_array().cloned()).filter(|c| !c.is_empty()).map(|c| c.into_iter().map(|p| Credit {
                                    person_id: 0,
                                    name: p["name"].as_str().unwrap_or_default().to_owned(),
                                    role: String::new(),
                                    character: p["role"].as_str().unwrap_or_default().to_owned(),
                                    image: p["image"].as_str().map(str::to_owned),
                                }).collect::<Vec<_>>()).unwrap_or_else(|| d.credits.clone()).into_iter().map(|p| view! {
                                    <div class="person">
                                        <div class="person-art"><span>{initials(&p.name)}</span>{p.image.as_ref().map(|i| view! {
                                            // A photo that won't load leaves the initials showing.
                                            <img loading="lazy" src=img(i, 185) alt="" onerror="this.remove()"/>
                                        })}</div>
                                        <div class="clamp2" title=p.name.clone()>{p.name.clone()}</div>
                                        { let role = if p.character.is_empty() { p.role.clone() } else { p.character.clone() }; let shown = role.clone(); view! { <div class="clamp2 muted small" title=role>{shown}</div> } }
                                    </div>
                                }).collect_view()}
                            </HScroll>
                        </section>
                    })}

                    {d.collections.clone().into_iter().map(|col| view! {
                        <section class="lib-row">
                            <h2>{col.name.clone()}</h2>
                            <HScroll>{col.titles.into_iter().map(|t| view! { <Poster card=t/> }).collect_view()}</HScroll>
                        </section>
                    }).collect_view()}

                    {(!d.files.is_empty() && c.kind == "movie").then(|| view! {
                        <section class="card files-card">
                            <h3>"Files"</h3>
                            {d.files.iter().map(|f| view! {
                                <div class="file-row">
                                    <div class="ellipsis selectable small" title=f.path.clone()>{f.path.clone()}</div>
                                    <div class="chips">
                                        {[f.quality.clone(), f.resolution.clone(), f.video_codec.clone(), f.hdr.clone(), format!("{} {}", f.audio_codec, f.audio_channels.map(|c| c.to_string()).unwrap_or_default()), crate::torrents::format::bytes(f.size as f64), f.duration.clone(), f.release_group.clone()]
                                            .into_iter().filter(|x| !x.trim().is_empty()).map(|x| view! { <span class="chip">{x}</span> }).collect_view()}
                                        {(!f.present).then(|| view! { <span class="chip bad-chip">"Missing on disk"</span> })}
                                    </div>
                                </div>
                            }).collect_view()}
                        </section>
                    })}
                </div>
            }
        })}
        {move || sheet.get().map(|t| view! { <crate::sources::SourcesSheet target=t on_close=Callback::new(move |_| sheet.set(None))/> })}
        {move || asking.get().map(|(req, seasons)| view! { <crate::requests::RequestDialog item=req seasons=seasons on_done=Callback::new(move |_| asking.set(None))/> })}
        {move || (reporting.get()).then(|| detail.get().map(|d| {
            let eps: Vec<(i64, String)> = d.episodes.iter().filter(|e| e.file.is_some()).map(|e| (e.id, format!("S{:02}E{:02} · {}", e.season, e.number, e.name))).collect();
            view! { <crate::requests::ReportIssue title_id=id name=d.card.title.clone() episodes=eps on_done=Callback::new(move |_| reporting.set(false))/> }
        })).flatten()}
    }
}
