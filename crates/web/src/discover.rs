//! Discover: what's popular, coming soon or well rated (in the library or
//! not), with quick Request / Ask, watchlist and (owner) Block on every card.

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

/// One title card. `asking` opens the request dialog for it.
#[component]
pub fn DiscoverCard(item: DiscoverItem, asking: RwSignal<Option<DiscoverItem>>) -> impl IntoView {
    let ctx = ctx();
    let kid = ctx.is_kid();
    let owner = ctx.is_owner();
    let on_list = RwSignal::new(item.on_watchlist);
    let status = RwSignal::new(item.status.clone());
    let it = item.clone();
    let it2 = item.clone();
    let it3 = item.clone();
    let open = item.title_id.filter(|_| item.allowed || !kid);
    let toggle_watch = move |_| {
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
    let block = move |_| {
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
    let can_ask = move || status.get().is_empty() || (kid && !it.allowed && status.get() != "blocked" && status.get() != "pending");
    view! {
        <div class="discover-card">
            <a class="discover-poster" href=open.map(|t| format!("#title/{t}")).unwrap_or_else(|| "javascript:void(0)".into())
                title=item.overview.clone()>
                {item.poster.clone().map(|p| view! { <img src=img(&p, 300) alt="" loading="lazy"/> })}
                {move || badge(&status.get()).map(|(t, c)| view! { <span class=format!("discover-badge {c}")>{t}</span> })}
                {item.rating.map(|r| view! { <span class="discover-rating">{format!("★ {r:.1}")}</span> })}
            </a>
            <div class="discover-name ellipsis" title=item.name.clone()>{item.name.clone()}</div>
            <div class="muted small">{item.year.map(|y| y.to_string()).unwrap_or_default()}{if item.kind == "movie" { " · Movie" } else { " · Show" }}</div>
            <div class="discover-actions">
                {move || can_ask().then(|| { let i = item.clone(); view! {
                    <button class="primary small" on:click=move |_| asking.set(Some(i.clone()))>{if kid { "Ask" } else { "Request" }}</button>
                } })}
                <button class="ghost small icon-only" class:on=move || on_list.get() title=move || if on_list.get() { "On your watchlist (remove)" } else { "Add to your watchlist" }
                    aria-label="Watchlist" on:click=toggle_watch>{move || if on_list.get() { "✓" } else { "＋" }}</button>
                {(owner && status.get_untracked() != "blocked").then(|| view! {
                    <button class="ghost small icon-only danger" title="Block: can't be requested, kids won't see it" aria-label="Block" on:click=block>"⊘"</button>
                })}
            </div>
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
    let browsing = RwSignal::new(None::<(String, String)>);
    let asking = RwSignal::new(None::<DiscoverItem>);
    let q = RwSignal::new(String::new());
    let results = RwSignal::new(None::<Vec<DiscoverItem>>);
    let load = move || {
        spawn_local(async move {
            match api::discover_rows().await {
                Ok(r) => rows.set(Some(r)),
                Err(e) => {
                    ctx.fail(e);
                    rows.set(Some(Vec::new()));
                }
            }
        })
    };
    load();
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
            Some((key, title)) => view! { <Browse key=key title=title asking=asking on_back=Callback::new(move |_| browsing.set(None))/> }.into_any(),
            None => view! {
                <h1>"Discover"</h1>
                <form class="row discover-search" on:submit=move |ev| { ev.prevent_default(); search(); }>
                    <input class="grow" type="search" placeholder="Search every movie and show" prop:value=move || q.get()
                        on:input=move |ev| { q.set(event_target_value(&ev)); if q.get_untracked().is_empty() { results.set(None) } }/>
                    <button class="primary">"Search"</button>
                </form>
                {move || results.get().map(|r| view! {
                    <section class="lib-row">
                        <h2>"Results"</h2>
                        {if r.is_empty() { view! { <p class="muted">"Nothing found."</p> }.into_any() } else {
                            view! { <div class="discover-grid">{r.into_iter().map(|i| view! { <DiscoverCard item=i asking=asking/> }).collect_view()}</div> }.into_any()
                        }}
                    </section>
                })}
                {move || match rows.get() {
                    None => view! { <p class="muted">"Loading\u{2026}"</p> }.into_any(),
                    Some(r) if r.is_empty() => view! { <p class="muted">"Nothing to show right now."</p> }.into_any(),
                    Some(r) => r.into_iter().map(|row| {
                        let (key, title) = (row.key.clone(), row.title.clone());
                        view! {
                            <section class="lib-row">
                                <div class="row-head">
                                    <h2>{row.title.clone()}</h2>
                                    <button class="ghost small" on:click=move |_| browsing.set(Some((key.clone(), title.clone())))>"See all ›"</button>
                                </div>
                                <div class="row-scroll discover-row">{row.items.into_iter().map(|i| view! { <DiscoverCard item=i asking=asking/> }).collect_view()}</div>
                            </section>
                        }
                    }).collect_view().into_any(),
                }}
            }.into_any(),
        }}
        <AskHost asking=asking on_done=Callback::new(move |_| load())/>
    }
}

/// A whole row as a grid: genre filter and Load more.
#[component]
fn Browse(key: String, title: String, asking: RwSignal<Option<DiscoverItem>>, on_back: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let items = RwSignal::new(Vec::<DiscoverItem>::new());
    let page = RwSignal::new(1i64);
    let genre = RwSignal::new(String::new());
    let genres = RwSignal::new(Vec::<String>::new());
    let loading = RwSignal::new(false);
    let done = RwSignal::new(false);
    let key = StoredValue::new(key);
    let fetch = move |reset: bool| {
        if reset {
            page.set(1);
            items.set(Vec::new());
            done.set(false);
        }
        loading.set(true);
        let (k, p, g) = (key.get_value(), page.get_untracked(), genre.get_untracked());
        spawn_local(async move {
            match api::discover_row(&k, p, &g).await {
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
                Err(e) => ctx.fail(e),
            }
            loading.set(false);
        });
    };
    fetch(true);
    spawn_local(async move {
        if let Ok(g) = api::discover_genres().await {
            genres.set(g);
        }
    });
    view! {
        <div class="row-head">
            <button class="ghost" on:click=move |_| on_back.run(())>"‹ Discover"</button>
            <h1 class="grow">{title}</h1>
        </div>
        {(key.get_value() != "watchlist").then(|| view! {
            <div class="chips scroll genre-chips">
                <button class="chip" class:active=move || genre.get().is_empty() on:click=move |_| { genre.set(String::new()); fetch(true); }>"All"</button>
                {move || genres.get().into_iter().map(|g| { let (g2, g3) = (g.clone(), g.clone()); view! {
                    <button class="chip" class:active=move || genre.get() == g2 on:click=move |_| { genre.set(g3.clone()); fetch(true); }>{g}</button>
                } }).collect_view()}
            </div>
        })}
        <div class="discover-grid">{move || items.get().into_iter().map(|i| view! { <DiscoverCard item=i asking=asking/> }).collect_view()}</div>
        <div class="row center">
            {move || (!done.get() && key.get_value() != "watchlist").then(|| view! {
                <button class="ghost" disabled=move || loading.get() on:click=move |_| { page.update(|p| *p += 1); fetch(false); }>
                    {move || if loading.get() { "Loading\u{2026}" } else { "Load more" }}
                </button>
            })}
        </div>
    }
}
