//! Requests: ask for something (kids: to watch it; anyone: to get it), see
//! how your requests are going, and (parents) the approval inbox.

use crate::api::{self, ApiError};
use crate::ctx;
use crate::library::img;
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;

fn status_label(s: &str) -> &'static str {
    match s {
        "pending" => "Waiting",
        "approved" => "Approved: on its way",
        "available" => "Ready to watch",
        "denied" => "Not this time",
        "failed" => "Couldn't get it",
        _ => "",
    }
}

/// The "Ask for it" dialog: an optional note, and seasons for a show.
#[component]
pub fn RequestDialog(item: NewRequest, seasons: Vec<i64>, on_done: Callback<bool>) -> impl IntoView {
    let ctx = ctx();
    let note = RwSignal::new(String::new());
    let picked = RwSignal::new(Vec::<i64>::new());
    let busy = RwSignal::new(false);
    let kid = ctx.is_kid();
    let name = item.name.clone();
    let submit = move |_| {
        let mut r = item.clone();
        r.note = note.get_untracked();
        r.seasons = picked.get_untracked();
        busy.set(true);
        spawn_local(async move {
            match api::create_request(&r).await {
                Ok(q) => {
                    ctx.say(
                        match q.status.as_str() {
                            "available" => "Done: it's ready.".to_owned(),
                            "approved" => "Done: it's on its way.".into(),
                            _ => if kid { "Asked! You'll get a message when a grown-up answers.".into() } else { "Requested.".into() },
                        },
                        true,
                    );
                    on_done.run(true);
                }
                Err(e) => {
                    ctx.fail(e);
                    busy.set(false);
                }
            }
        });
    };
    view! {
        <div class="sheet-backdrop" on:click=move |_| on_done.run(false)>
            <div class="sources-sheet request-sheet" role="dialog" aria-label="Request" on:click=|ev| ev.stop_propagation()>
                <div class="sheet-grip" aria-hidden="true"></div>
                <header class="sources-head">
                    <div class="grow">
                        <h2>{if kid { "Ask to watch" } else { "Request" }}</h2>
                        <p class="muted small ellipsis">{name}</p>
                    </div>
                    <button class="ghost" aria-label="Close" on:click=move |_| on_done.run(false)>"✕"</button>
                </header>
                <div class="request-body">
                    {(!seasons.is_empty()).then(|| view! {
                        <label>"Which seasons? (none picked = all)"</label>
                        <div class="chips">
                            {seasons.iter().map(|s| { let s = *s; view! {
                                <button type="button" class="chip" class:active=move || picked.get().contains(&s)
                                    on:click=move |_| picked.update(|p| if let Some(i) = p.iter().position(|x| *x == s) { p.remove(i); } else { p.push(s); p.sort(); })>
                                    {format!("Season {s}")}
                                </button>
                            } }).collect_view()}
                        </div>
                    })}
                    <label for="req-note">{if kid { "Anything to tell them? (optional)" } else { "Note (optional)" }}</label>
                    <textarea id="req-note" rows="2" maxlength="300" placeholder=if kid { "For the sleepover on Friday" } else { "" }
                        prop:value=move || note.get() on:input=move |ev| note.set(event_target_value(&ev))></textarea>
                    <div class="row end">
                        <button class="ghost" on:click=move |_| on_done.run(false)>"Cancel"</button>
                        <button class="primary" disabled=move || busy.get() on:click=submit>{if kid { "Ask" } else { "Request" }}</button>
                    </div>
                </div>
            </div>
        </div>
    }
}

#[component]
pub fn Requests() -> impl IntoView {
    let ctx = ctx();
    let kid = ctx.is_kid();
    let approver = ctx.is_owner();
    let inbox = RwSignal::new(None::<Vec<MediaRequest>>);
    let mine = RwSignal::new(None::<Vec<MediaRequest>>);
    let reload = move || {
        spawn_local(async move {
            if approver {
                match api::requests("all").await {
                    Ok(l) => inbox.set(Some(l)),
                    Err(e) => ctx.fail(e),
                }
            }
            match api::requests("mine").await {
                Ok(l) => mine.set(Some(l)),
                Err(ApiError::Unauthorized) => ctx.fail(ApiError::Unauthorized),
                Err(_) => mine.set(Some(Vec::new())),
            }
        });
    };
    reload();
    view! {
        <h1>"Requests"</h1>
        <AskForSomething on_asked=Callback::new(move |_| reload())/>
        {approver.then(|| view! {
            <section class="card">
                <h2>"To answer"</h2>
                {move || match inbox.get() {
                    None => view! { <p class="muted">"Loading\u{2026}"</p> }.into_any(),
                    Some(l) => {
                        let pending: Vec<MediaRequest> = l.iter().filter(|q| q.status == "pending").cloned().collect();
                        let done: Vec<MediaRequest> = l.iter().filter(|q| q.status != "pending").take(30).cloned().collect();
                        view! {
                            {if pending.is_empty() { view! { <p class="muted">"Nothing waiting."</p> }.into_any() } else {
                                view! { <ul class="request-list">{pending.into_iter().map(|q| view! { <InboxRow q=q on_change=Callback::new(move |_| reload())/> }).collect_view()}</ul> }.into_any()
                            }}
                            {(!done.is_empty()).then(|| view! {
                                <h3>"Answered"</h3>
                                <ul class="request-list">{done.into_iter().map(|q| view! { <RequestRow q=q show_who=true on_change=Callback::new(move |_| reload())/> }).collect_view()}</ul>
                            })}
                        }.into_any()
                    }
                }}
            </section>
        })}
        <section class="card">
            <h2>{if kid { "What I asked for" } else { "My requests" }}</h2>
            {move || match mine.get() {
                None => view! { <p class="muted">"Loading\u{2026}"</p> }.into_any(),
                Some(l) if l.is_empty() => view! { <p class="muted">"Nothing yet. Find something above and ask for it."</p> }.into_any(),
                Some(l) => view! { <ul class="request-list">{l.into_iter().map(|q| view! { <RequestRow q=q show_who=false on_change=Callback::new(move |_| reload())/> }).collect_view()}</ul> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn RequestRow(q: MediaRequest, show_who: bool, on_change: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let id = q.id;
    let pending = q.status == "pending";
    let status_class = format!("pill status-{}", q.status);
    view! {
        <li class="request">
            <div class="request-poster">{q.poster.clone().map(|p| view! { <img src=img(&p, 200) alt="" loading="lazy"/> })}</div>
            <div class="grow">
                <div class="request-title">{q.name.clone()}<span class="muted small">{q.year.map(|y| format!("  {y}")).unwrap_or_default()}</span></div>
                <div class="muted small">
                    {show_who.then(|| format!("{} · ", q.user_name))}
                    {if q.certification.is_empty() { "Not rated".to_owned() } else { q.certification.clone() }}
                    {(!q.seasons.is_empty()).then(|| format!(" · season{} {}", if q.seasons.len() == 1 { "" } else { "s" }, q.seasons.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")))}
                </div>
                {(!q.note.is_empty()).then(|| view! { <div class="small">{format!("“{}”", q.note)}</div> })}
                {(!q.reason.is_empty()).then(|| view! { <div class="small muted">{q.reason.clone()}</div> })}
            </div>
            <div class="request-side">
                <span class=status_class>{status_label(&q.status)}</span>
                {q.title_id.filter(|_| q.status == "available").map(|t| view! { <a class="button-like ghost small" href=format!("#title/{t}")>"Open"</a> })}
                {pending.then(|| view! {
                    <button class="ghost small" title="Take this request back"
                        on:click=move |_| spawn_local(async move { match api::cancel_request(id).await { Ok(()) => on_change.run(()), Err(e) => ctx.fail(e) } })>"Take back"</button>
                })}
            </div>
        </li>
    }
}

#[component]
fn InboxRow(q: MediaRequest, on_change: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let id = q.id;
    let for_kid = q.for_kid;
    let busy = RwSignal::new(false);
    let decide = move |approve: bool, d: Decision| {
        busy.set(true);
        spawn_local(async move {
            match api::decide_request(id, approve, &d).await {
                Ok(r) => {
                    ctx.say(format!("{} {}", if approve { "Approved" } else { "Said no to" }, r.name), true);
                    on_change.run(());
                }
                Err(e) => {
                    ctx.fail(e);
                    busy.set(false);
                }
            }
        });
    };
    let deny = move |_| {
        let reason = web_sys::window().and_then(|w| w.prompt_with_message("Tell them why? (optional)").ok().flatten());
        if let Some(reason) = reason {
            decide(false, Decision { reason, ..Default::default() });
        }
    };
    view! {
        <li class="request inbox">
            <div class="request-poster">{q.poster.clone().map(|p| view! { <img src=img(&p, 200) alt="" loading="lazy"/> })}</div>
            <div class="grow">
                <div class="request-title">{q.name.clone()}<span class="muted small">{q.year.map(|y| format!("  {y}")).unwrap_or_default()}</span></div>
                <div class="small"><strong>{q.user_name.clone()}</strong>{if for_kid { " wants to watch this" } else { " wants this downloaded" }}</div>
                <div class="muted small">
                    {if q.certification.is_empty() { "Not rated".to_owned() } else { format!("Rated {}", q.certification) }}
                    {(!q.seasons.is_empty()).then(|| format!(" · season{} {}", if q.seasons.len() == 1 { "" } else { "s" }, q.seasons.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")))}
                    {q.title_id.is_none().then_some(" · not in the library yet")}
                </div>
                {(!q.note.is_empty()).then(|| view! { <div class="small">{format!("“{}”", q.note)}</div> })}
                {(!q.overview.is_empty()).then(|| view! { <details class="small muted"><summary>"What's it about?"</summary>{q.overview.clone()}</details> })}
            </div>
            <div class="request-actions">
                <button class="primary" disabled=move || busy.get() title=if for_kid { "Let them watch it (downloads it if it isn't here)" } else { "Download it" }
                    on:click=move |_| decide(true, Decision::default())>"Approve"</button>
                {for_kid.then(|| view! {
                    <button class="ghost" disabled=move || busy.get() title="Let them watch it and download it to keep"
                        on:click=move |_| decide(true, Decision { follow: true, ..Default::default() })>"Approve + download"</button>
                    <button class="ghost" disabled=move || busy.get() title="Allowed for the next 24 hours only"
                        on:click=move |_| decide(true, Decision { hours: Some(24), ..Default::default() })>"For 24 h"</button>
                })}
                <button class="ghost danger" disabled=move || busy.get() on:click=deny>"Deny"</button>
            </div>
        </li>
    }
}

/// Search for anything (in the library or not) and ask for it.
#[component]
fn AskForSomething(on_asked: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let kid = ctx.is_kid();
    let q = RwSignal::new(String::new());
    let results = RwSignal::new(None::<Vec<LookupResult>>);
    let searching = RwSignal::new(false);
    let asking = RwSignal::new(None::<LookupResult>);
    let search = move || {
        let term = q.get_untracked();
        if term.trim().len() < 2 {
            return;
        }
        searching.set(true);
        spawn_local(async move {
            match api::lookup(&term).await {
                Ok(r) => results.set(Some(r)),
                Err(e) => ctx.fail(e),
            }
            searching.set(false);
        });
    };
    view! {
        <section class="card ask-card">
            <h2>{if kid { "Ask for something new" } else { "Request something" }}</h2>
            <form class="row" on:submit=move |ev| { ev.prevent_default(); search(); }>
                <input class="grow" type="search" placeholder="A movie or show" prop:value=move || q.get() on:input=move |ev| q.set(event_target_value(&ev))/>
                <button class="primary" disabled=move || searching.get()>{move || if searching.get() { "Searching\u{2026}" } else { "Search" }}</button>
            </form>
            {move || results.get().map(|r| if r.is_empty() {
                view! { <p class="muted">"Nothing found. Try other words."</p> }.into_any()
            } else {
                view! {
                    <div class="lookup-grid">
                        {r.into_iter().map(|item| {
                            let it = item.clone();
                            let status = if item.allowed && item.title_id.is_some() { Some("You can watch this") } else if item.pending { Some("Asked already") } else { None };
                            view! {
                                <div class="lookup-card">
                                    <div class="lookup-poster">{item.poster.clone().map(|p| view! { <img src=img(&p, 300) alt="" loading="lazy"/> })}</div>
                                    <div class="lookup-name ellipsis" title=item.name.clone()>{item.name.clone()}</div>
                                    <div class="muted small">
                                        {item.year.map(|y| y.to_string()).unwrap_or_default()}
                                        {if item.kind == "movie" { " · Movie" } else { " · Show" }}
                                        {(!item.certification.is_empty()).then(|| format!(" · {}", item.certification))}
                                    </div>
                                    {match (status, item.title_id.filter(|_| item.allowed)) {
                                        (_, Some(t)) => view! { <a class="button-like ghost small" href=format!("#title/{t}")>"Open"</a> }.into_any(),
                                        (Some(s), None) => view! { <span class="pill">{s}</span> }.into_any(),
                                        (None, _) => view! { <button class="primary small" on:click=move |_| asking.set(Some(it.clone()))>{if kid { "Ask" } else { "Request" }}</button> }.into_any(),
                                    }}
                                </div>
                            }
                        }).collect_view()}
                    </div>
                }.into_any()
            })}
        </section>
        {move || asking.get().map(|it| {
            let seasons = if it.kind == "series" { it.seasons.clone() } else { Vec::new() };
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
                certification: it.certification.clone(),
                ..Default::default()
            };
            view! { <RequestDialog item=req seasons=seasons on_done=Callback::new(move |ok: bool| {
                asking.set(None);
                if ok {
                    on_asked.run(());
                    let term = q.get_untracked();
                    spawn_local(async move { if let Ok(r) = api::lookup(&term).await { results.set(Some(r)) } });
                }
            })/> }
        })}
    }
}
