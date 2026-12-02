//! Subtitles on the title page and in Wanted (Bazarr's screens).

use crate::api;
use crate::{ctx, when};
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;

pub(crate) fn lang_name(code: &str) -> String {
    let base = code.split(' ').next().unwrap_or(code);
    let name = match base {
        "eng" => "English",
        "spa" => "Spanish",
        "fre" => "French",
        "ger" => "German",
        "ita" => "Italian",
        "por" => "Portuguese",
        "dut" => "Dutch",
        "swe" => "Swedish",
        "dan" => "Danish",
        "nor" => "Norwegian",
        "fin" => "Finnish",
        "pol" => "Polish",
        "rus" => "Russian",
        "jpn" => "Japanese",
        "kor" => "Korean",
        "chi" => "Chinese",
        "ara" => "Arabic",
        "heb" => "Hebrew",
        "und" => "Unknown language",
        other => other,
    };
    if code.ends_with("(forced)") { format!("{name} (forced)") } else { name.to_owned() }
}

fn have_label(h: &SubtitleHave) -> String {
    let mut s = lang_name(&h.language);
    if h.hi {
        s.push_str(" SDH");
    }
    if h.forced {
        s.push_str(" (forced)");
    }
    s
}

fn have_detail(h: &SubtitleHave) -> String {
    if h.embedded {
        return format!("Inside the file · {}{}", h.provider, if h.image { " (picture)" } else { "" });
    }
    let mut parts = vec![match h.provider.as_str() {
        "disk" => "File next to the video".to_owned(),
        "extracted" => "Saved from the video".to_owned(),
        p => format!("From {p}"),
    }];
    if let Some(s) = h.score {
        parts.push(format!("{s}% match"));
    }
    if h.synced {
        parts.push("synced".into());
    }
    if h.manual {
        parts.push("picked by hand".into());
    }
    parts.join(" · ")
}

/// The Subtitles panel on a title page: every video, what it has, what's missing.
#[component]
pub fn TitleSubtitles(title_id: i64) -> impl IntoView {
    let ctx = ctx();
    let files = RwSignal::new(None::<Vec<FileSubtitles>>);
    let open = RwSignal::new(false);
    let picking = RwSignal::new(None::<(i64, String, String)>);
    let load = move || {
        spawn_local(async move {
            match api::title_subtitles(title_id).await {
                Ok(f) => files.set(Some(f)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    // Loaded when opened: it looks inside every file the first time.
    Effect::new(move |_| {
        if open.get() && files.get_untracked().is_none() {
            load();
        }
    });
    let act = move |fut: std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, api::ApiError>>>>| {
        spawn_local(async move {
            match fut.await {
                Ok(m) => ctx.say(m, true),
                Err(e) => ctx.fail(e),
            }
            load();
        })
    };
    view! {
        <details class="card title-subtitles" on:toggle=move |ev| open.set(event_target::<web_sys::HtmlDetailsElement>(&ev).open())>
            <summary>
                <strong>"Subtitles"</strong>
                <span class="muted small">{move || files.get().map(|f| {
                    let missing = f.iter().filter(|x| !x.missing.is_empty()).count();
                    if missing == 0 { "  every file has them".to_owned() } else { format!("  {missing} of {} missing some", f.len()) }
                }).unwrap_or_default()}</span>
            </summary>
            {move || match files.get() {
                None => view! { <p class="muted small">"Looking\u{2026}"</p> }.into_any(),
                Some(list) if list.is_empty() => view! { <p class="muted small">"No files on the drive."</p> }.into_any(),
                Some(list) => view! {
                    <ul class="list subs-list">
                        {list.into_iter().map(|f| {
                            let file = f.file_id;
                            let label = if f.label.is_empty() { f.path.rsplit('/').next().unwrap_or_default().to_owned() } else { f.label.clone() };
                            let label2 = label.clone();
                            view! {
                                <li class="subs-file">
                                    <div class="grow">
                                        <div class="strong" title=f.path.clone()>{label.clone()}</div>
                                        {(!f.missing.is_empty()).then(|| view! { <div class="bad small">{format!("Missing: {}", f.missing.iter().map(|m| lang_name(m)).collect::<Vec<_>>().join(", "))}</div> })}
                                        <ul class="subs-have">
                                            {f.have.iter().map(|h| {
                                                let id = h.id;
                                                let track = h.track;
                                                let text_track = h.embedded && !h.image;
                                                view! {
                                                    <li>
                                                        <span>{have_label(h)}</span>
                                                        <span class="muted small">{format!(" · {}", have_detail(h))}</span>
                                                        <span class="subs-tools">
                                                            {id.map(|id| view! {
                                                                <button class="ghost small" title="Line it up with the speech in the video" on:click=move |_| act(Box::pin(api::subtitle_sync(id)))>"Sync"</button>
                                                                <button class="ghost small" title="Lines show too early: move them half a second later" on:click=move |_| act(Box::pin(api::subtitle_shift(id, 500)))>"+0.5 s"</button>
                                                                <button class="ghost small" title="Lines show too late: move them half a second earlier" on:click=move |_| act(Box::pin(api::subtitle_shift(id, -500)))>"\u{2212}0.5 s"</button>
                                                                <button class="ghost small" title="Remove [door slams], (laughs) and SPEAKER: labels" on:click=move |_| act(Box::pin(api::subtitle_fix(id, "hi")))>"No sound tags"</button>
                                                                <a class="button ghost small" href=format!("/api/subtitles/saved/{id}/text") target="_blank" title="Show the subtitle text">"View"</a>
                                                                <button class="ghost small" title="Delete it and never take this one again; another is looked for" on:click=move |_| act(Box::pin(api::subtitle_delete(id, true)))>"Wrong one"</button>
                                                                <button class="ghost small" title="Delete the file" on:click=move |_| act(Box::pin(api::subtitle_delete(id, false)))>"Delete"</button>
                                                            })}
                                                            {(text_track).then(|| track).flatten().map(|t| view! {
                                                                <button class="ghost small" title="Save this track as a file next to the video" on:click=move |_| act(Box::pin(api::subtitle_extract(file, t)))>"Save as file"</button>
                                                            })}
                                                        </span>
                                                    </li>
                                                }
                                            }).collect_view()}
                                        </ul>
                                    </div>
                                    <div class="col-buttons">
                                        <button class="ghost small" title="Look for the missing languages now and save the best match" on:click=move |_| act(Box::pin(api::subtitle_search(file)))>"Search"</button>
                                        <button class="ghost small" title="See every subtitle found, with how well it matches, and pick one" on:click=move |_| picking.set(Some((file, label2.clone(), String::new())))>"Pick\u{2026}"</button>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || picking.get().map(|(file, label, lang)| view! { <PickSheet file=file label=label lang=lang on_close=Callback::new(move |_| { picking.set(None); load(); })/> })}
        </details>
    }
}

/// Bazarr's manual search: every offer with its score and what matched.
#[component]
fn PickSheet(file: i64, label: String, lang: String, on_close: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let offers = RwSignal::new(None::<Result<Vec<SubtitleOffer>, String>>);
    let busy = RwSignal::new(false);
    spawn_local(async move {
        offers.set(Some(api::subtitle_offers(file, &lang).await.map_err(|e| e.to_string())));
    });
    let pick = move |key: String| {
        busy.set(true);
        spawn_local(async move {
            match api::subtitle_download(file, &key).await {
                Ok(m) => {
                    ctx.say(m, true);
                    on_close.run(());
                }
                Err(e) => ctx.fail(e),
            }
            busy.set(false);
        })
    };
    view! {
        <div class="overlay dialog-overlay" on:click=move |_| on_close.run(())>
            <div class="dialog card" on:click=|ev| ev.stop_propagation()>
                <div class="title-row">
                    <h3>{format!("Subtitles for {label}")}</h3>
                    <button class="ghost" on:click=move |_| on_close.run(())>"Close"</button>
                </div>
                <p class="muted small">"Best match first. 100% means it was made from this very file. Ones below the minimum score wouldn't be picked automatically."</p>
                {move || match offers.get() {
                    None => view! { <p class="muted">"Searching\u{2026}"</p> }.into_any(),
                    Some(Err(e)) => view! { <p class="bad">{e}</p> }.into_any(),
                    Some(Ok(list)) if list.is_empty() => view! { <p class="muted">"Nothing found."</p> }.into_any(),
                    Some(Ok(list)) => view! {
                        <ul class="list">
                            {list.into_iter().map(|o| {
                                let key = o.key.clone();
                                view! {
                                    <li class:disabled=o.below_minimum>
                                        <span class="pill state">{format!("{}%", o.score)}</span>
                                        <div class="grow min0">
                                            <div class="ellipsis" title=o.release.clone()>{if o.release.is_empty() { "(no release name)".to_owned() } else { o.release.clone() }}</div>
                                            <div class="muted small">{format!("{} · {}{}{}{}", lang_name(&o.language), o.provider, if o.hi { " · SDH" } else { "" }, if o.forced { " · forced" } else { "" }, if o.uploader.is_empty() { String::new() } else { format!(" · by {}", o.uploader) })}</div>
                                            <div class="muted small">{if o.hash { "Made for this exact file".to_owned() } else { format!("Matches: {}", o.matches.join(", ")) }}</div>
                                        </div>
                                        <button class="ghost small" disabled=move || busy.get() on:click=move |_| pick(key.clone())>"Use this"</button>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
            </div>
        </div>
    }
}

/// Wanted › Subtitles: videos missing a language, from the last pass.
#[component]
pub fn WantedSubtitles() -> impl IntoView {
    let ctx = ctx();
    let list = RwSignal::new(None::<Vec<SubtitleWanted>>);
    let black = RwSignal::new(Vec::<SubtitleBlacklisted>::new());
    let busy = RwSignal::new(false);
    let load = move || {
        spawn_local(async move {
            match api::subtitles_wanted().await {
                Ok(w) => list.set(Some(w)),
                Err(e) => ctx.fail(e),
            }
            if let Ok(b) = api::subtitle_blacklist().await {
                black.set(b);
            }
        })
    };
    load();
    let run = move |_| {
        busy.set(true);
        spawn_local(async move {
            match api::run_task("subtitles").await {
                Ok(()) => ctx.say("Searching; this list updates when it's done.", true),
                Err(e) => ctx.fail(e),
            }
            busy.set(false);
        })
    };
    let search_one = move |file: i64| {
        spawn_local(async move {
            match api::subtitle_search(file).await {
                Ok(m) => ctx.say(m, true),
                Err(e) => ctx.fail(e),
            }
        })
    };
    let unblock = move |id: i64| {
        spawn_local(async move {
            match api::subtitle_unblacklist(id).await {
                Ok(()) => load(),
                Err(e) => ctx.fail(e),
            }
        })
    };
    view! {
        <div class="row wrap">
            <p class="muted small grow">"Movies and episodes missing a subtitle language (Settings › Subtitles). Matinee keeps looking: every few hours at first, then daily, then weekly."</p>
            <button class="ghost" disabled=move || busy.get() title="Run the subtitle search now" on:click=run>"Search now"</button>
        </div>
        <ul class="wanted-list">
            {move || match list.get() {
                None => view! { <li class="muted">"Loading\u{2026}"</li> }.into_any(),
                Some(l) if l.is_empty() => view! { <li class="muted">"Nothing missing (or the subtitle search hasn't run yet)."</li> }.into_any(),
                Some(l) => l.into_iter().take(300).map(|w| {
                    let file = w.file_id;
                    view! {
                        <li class="card wanted-row">
                            <div class="grow min0">
                                <a class="strong ellipsis" href=format!("#title/{}", w.title_id)>{w.title.clone()}</a>
                                <div class="small">{format!("{}{}Missing {}", w.label, if w.label.is_empty() { "" } else { " · " }, w.missing.iter().map(|m| lang_name(m)).collect::<Vec<_>>().join(", "))}</div>
                                <div class="muted small">{match &w.last_searched { Some(t) => format!("Searched {} time{}, last {}", w.attempts, if w.attempts == 1 { "" } else { "s" }, when(t)), None => "Not searched yet".into() }}</div>
                            </div>
                            <button class="ghost small" on:click=move |_| search_one(file)>"Search"</button>
                        </li>
                    }
                }).collect_view().into_any(),
            }}
        </ul>
        {move || (!black.get().is_empty()).then(|| view! {
            <div class="card">
                <h3 title="Subtitles marked wrong: never downloaded again">"Never use these"</h3>
                <ul class="list">
                    {black.get().into_iter().map(|b| { let id = b.id; view! {
                        <li>
                            <div class="grow"><div>{format!("{} · {}", if b.title.is_empty() { "?".to_owned() } else { b.title.clone() }, lang_name(&b.language))}</div>
                            <div class="muted small">{format!("{} #{} · {} · {}", b.provider, b.provider_id, b.reason, when(&b.at))}</div></div>
                            <button class="ghost small" title="Allow it again" on:click=move |_| unblock(id)>"Allow"</button>
                        </li>
                    } }).collect_view()}
                </ul>
            </div>
        })}
    }
}
