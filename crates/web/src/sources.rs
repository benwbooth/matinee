//! "Sources": releases for a movie or episode from Matinee's indexers.
//! Instant ones (on Premiumize) stream straight into the player; any can be
//! downloaded. A dialog on desktop, a bottom sheet on phones.

use crate::api;
use crate::ctx;
use crate::player::Target;
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;

/// What the sheet is for.
#[derive(Clone, Debug, PartialEq)]
pub struct SourcesFor {
    pub title_id: Option<i64>,
    pub episode_id: Option<i64>,
    /// "Severance · S02E03 · Who Is Alive"
    pub label: String,
}

pub fn size_text(b: u64) -> String {
    let gb = b as f64 / 1_073_741_824.0;
    if gb >= 1.0 { format!("{gb:.1} GB") } else { format!("{:.0} MB", b as f64 / 1_048_576.0) }
}

fn res_label(r: u32) -> &'static str {
    match r {
        2160 => "4K",
        1080 => "1080p",
        720 => "720p",
        576 | 480 => "SD",
        0 => "?",
        _ => "Low",
    }
}

fn quality_line(s: &Source) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !s.source.is_empty() {
        parts.push(s.source.clone());
    }
    if !s.codec.is_empty() {
        parts.push(s.codec.clone());
    }
    if !s.hdr.is_empty() {
        parts.push(s.hdr.join(" "));
    }
    if !s.audio.is_empty() {
        parts.push(s.audio.clone());
    }
    parts.extend(s.languages.iter().cloned());
    parts.join(" · ")
}

#[component]
pub fn SourcesSheet(target: SourcesFor, on_close: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let reply = RwSignal::new(None::<SourcesReply>);
    let error = RwSignal::new(None::<String>);
    let res_filter = RwSignal::new(0u32);
    let instant_only = RwSignal::new(true);
    let busy = RwSignal::new(None::<usize>);
    let owner = ctx.is_owner();
    let (tid, eid) = (target.title_id, target.episode_id);
    let open = StoredValue::new(true);
    on_cleanup(move || open.set_value(false));
    // The search runs on the server: Torrentio's releases come first (about a
    // second), the indexers' join them as they answer. Ask until it's done.
    spawn_local(async move {
        let mut first = true;
        loop {
            if !open.get_value() {
                return;
            }
            match api::sources(tid, eid).await {
                Ok(r) => {
                    let done = r.done;
                    // Nothing instant (once it's all in): show everything rather than an empty list.
                    if done && !r.sources.iter().any(|s| s.cached) {
                        instant_only.set(false);
                    }
                    if first && !done && !r.sources.iter().any(|s| s.cached) && !r.sources.is_empty() {
                        instant_only.set(false);
                    }
                    first = false;
                    reply.set(Some(r));
                    if done {
                        return;
                    }
                }
                Err(api::ApiError::Unauthorized) => return ctx.fail(api::ApiError::Unauthorized),
                Err(e) => return error.set(Some(e.to_string())),
            }
            crate::player::sleep_ms(1500).await;
        }
    });

    let stream = move |s: Source| {
        let source = SourceRef { title: s.title.clone(), magnet: s.magnet.clone(), download: s.download.clone(), infohash: s.infohash.clone(), indexer_id: s.indexer_id };
        on_close.run(());
        ctx.player.set(Some(Target { title_id: if eid.is_some() { None } else { tid }, episode_id: eid, source: Some(source), ..Default::default() }));
    };
    let download = move |i: usize, s: Source| {
        let Some(link) = s.magnet.clone().or(s.download.clone()) else { return };
        busy.set(Some(i));
        spawn_local(async move {
            match api::download_links(vec![link]).await {
                Ok(r) => {
                    let ok = r.first().and_then(|x| x.get("ok")).and_then(|v| v.as_bool()).unwrap_or(false);
                    let msg = r.first().and_then(|x| x.get("message")).and_then(|v| v.as_str()).unwrap_or("").to_owned();
                    ctx.say(if ok { format!("Downloading: {msg}") } else { msg }, ok);
                }
                Err(e) => ctx.fail(e),
            }
            busy.set(None);
        });
    };

    let visible = move || {
        reply.with(|r| {
            r.as_ref()
                .map(|r| {
                    r.sources
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| !instant_only.get() || s.cached)
                        .filter(|(_, s)| match res_filter.get() {
                            0 => true,
                            2160 => s.resolution >= 2160,
                            1080 => s.resolution == 1080,
                            720 => s.resolution == 720,
                            _ => s.resolution < 720,
                        })
                        .map(|(i, s)| (i, s.clone()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    };
    let counts = move |r: u32| {
        reply.with(|x| {
            x.as_ref().map_or(0, |x| {
                x.sources
                    .iter()
                    .filter(|s| !instant_only.get() || s.cached)
                    .filter(|s| match r {
                        0 => true,
                        2160 => s.resolution >= 2160,
                        1080 => s.resolution == 1080,
                        720 => s.resolution == 720,
                        _ => s.resolution < 720,
                    })
                    .count()
            })
        })
    };
    let _esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            on_close.run(());
        }
    });

    view! {
        <div class="sheet-backdrop" on:click=move |_| on_close.run(())>
            <div class="sources-sheet" role="dialog" aria-label="Sources" on:click=|ev| ev.stop_propagation()>
                <div class="sheet-grip" aria-hidden="true"></div>
                <header class="sources-head">
                    <div class="grow">
                        <h2>"Stream or download"</h2>
                        <p class="muted small ellipsis">{target.label.clone()}</p>
                    </div>
                    <button class="ghost" aria-label="Close" title="Close (Esc)" on:click=move |_| on_close.run(())>"✕"</button>
                </header>
                {move || match (reply.get(), error.get()) {
                    (_, Some(e)) => view! { <p class="error">{e}</p> }.into_any(),
                    (None, None) => view! {
                        <div class="sources-loading">
                            <div class="spinner"></div>
                            <p class="muted">"Searching your indexers and checking Premiumize\u{2026}"</p>
                        </div>
                    }.into_any(),
                    (Some(r), None) => {
                        let any_cached = r.sources.iter().any(|s| s.cached);
                        let failed = r.errors.clone();
                        let searched = r.searched.len();
                        view! {
                            <div class="sources-filters">
                                <div class="chips scroll">
                                    {[(0u32, "All"), (2160, "4K"), (1080, "1080p"), (720, "720p"), (1, "SD")].into_iter().map(|(v, l)| view! {
                                        <button class="chip" class:active=move || res_filter.get() == v on:click=move |_| res_filter.set(v)>
                                            {l}<span class="count">{move || counts(v)}</span>
                                        </button>
                                    }).collect_view()}
                                </div>
                                {any_cached.then(|| view! {
                                    <label class="check small" title="Only releases Premiumize already has: they play right away">
                                        <input type="checkbox" prop:checked=move || instant_only.get() on:change=move |ev| instant_only.set(event_target_checked(&ev))/>
                                        "Instant only"
                                    </label>
                                })}
                            </div>
                            <p class="muted small">
                                {format!("{} releases from {searched} indexers", r.sources.len())}
                                {(!failed.is_empty()).then(|| {
                                    let tip = failed.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join("\n");
                                    view! { <span class="warn-text" title=tip>{format!(" · {} didn't answer", failed.len())}</span> }
                                })}
                            </p>
                            <ul class="sources-list">
                                {move || {
                                    let list = visible();
                                    if list.is_empty() {
                                        return view! { <li class="muted empty">"Nothing here. Try another quality, or turn off Instant only."</li> }.into_any();
                                    }
                                    list.into_iter().map(|(i, s)| {
                                        let (s1, s2) = (s.clone(), s.clone());
                                        let cached = s.cached;
                                        let can_dl = owner && (s.magnet.is_some() || s.download.is_some());
                                        view! {
                                            <li class="source" class:instant=cached>
                                                <div class="source-res">
                                                    <span class="res">{res_label(s.resolution)}</span>
                                                    {cached.then(|| view! { <span class="instant-badge" title="On Premiumize: plays right away">"⚡ Instant"</span> })}
                                                </div>
                                                <div class="source-main">
                                                    <div class="source-quality">{quality_line(&s)}{s.pack.then(|| view! { <span class="chip tiny">"Season pack"</span> })}</div>
                                                    <div class="source-title muted small" title=s.title.clone()>{s.title.clone()}</div>
                                                    <div class="source-facts muted small">
                                                        <span>{size_text(s.size)}</span>
                                                        {s.seeders.map(|n| view! { <span title="Seeders">{format!("▲ {n}")}</span> })}
                                                        <span>{s.indexer.clone()}</span>
                                                    </div>
                                                </div>
                                                <div class="source-actions">
                                                    {
                                                        let seeded = s.seeders.unwrap_or(0) > 0 && (s.magnet.is_some() || s.download.is_some());
                                                        view! {
                                                            <button class=if cached { "primary" } else { "secondary" } disabled=!cached && !seeded
                                                                title=if cached { "Plays right away from Premiumize" } else if seeded { "Not on Premiumize: qBittorrent downloads it in order while you watch (starts in a minute or so; seeking ahead waits for it)" } else { "Nobody is sharing it right now" }
                                                                on:click=move |_| stream(s1.clone())>{if cached { "▶ Stream" } else { "▶ Stream (torrent)" }}</button>
                                                        }
                                                    }
                                                    {can_dl.then(|| view! {
                                                        <button class="ghost" disabled=move || busy.get() == Some(i)
                                                            title="Download it to the drive (Premiumize if it has it, else qBittorrent)"
                                                            on:click=move |_| download(i, s2.clone())>{move || if busy.get() == Some(i) { "Adding\u{2026}" } else { "Download" }}</button>
                                                    })}
                                                </div>
                                            </li>
                                        }
                                    }).collect_view().into_any()
                                }}
                            </ul>
                        }.into_any()
                    }
                }}
            </div>
        </div>
    }
}
