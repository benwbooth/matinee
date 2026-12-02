//! Downloads › Wanted (missing, and files that could be better) and
//! Downloads › Shadow (Matinee's picks next to what Sonarr, Radarr and
//! Sportarr downloaded, until Matinee takes over).

use crate::api;
use crate::ctx;
use crate::sources::{size_text, SourcesFor, SourcesSheet};
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;

fn score_text(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}{out}", if n < 0 { "−" } else { "" })
}

#[component]
pub fn Wanted() -> impl IntoView {
    let ctx = ctx();
    let reason = RwSignal::new("missing".to_owned());
    let kind = RwSignal::new(String::new());
    let reply = RwSignal::new(None::<WantedReply>);
    let picking = RwSignal::new(None::<SourcesFor>);
    let busy = RwSignal::new(false);
    let load = move || {
        let (r, k) = (reason.get_untracked(), kind.get_untracked());
        spawn_local(async move {
            match api::wanted(&r, &k).await {
                Ok(w) => reply.set(Some(w)),
                Err(e) => ctx.fail(e),
            }
        });
    };
    Effect::new(move |_| {
        reason.track();
        kind.track();
        if reason.get_untracked() != "subtitles" {
            load();
        }
    });
    let search_now = move |_| {
        busy.set(true);
        spawn_local(async move {
            match api::acquire_run("search").await {
                Ok(m) => ctx.say(m, true),
                Err(e) => ctx.fail(e),
            }
            busy.set(false);
            load();
        });
    };
    view! {
        <div class="row wrap">
            <div class="chips">
                <button class="chip" class:active=move || reason.get() == "missing" on:click=move |_| reason.set("missing".into())>
                    {move || format!("Missing{}", reply.get().map(|r| format!(" {}", r.missing)).unwrap_or_default())}
                </button>
                <button class="chip" class:active=move || reason.get() == "upgrade" title="On disk, but below the profile's cutoff" on:click=move |_| reason.set("upgrade".into())>
                    {move || format!("Could be better{}", reply.get().map(|r| format!(" {}", r.upgrades)).unwrap_or_default())}
                </button>
                <button class="chip" class:active=move || reason.get() == "subtitles" title="Files missing a subtitle language" on:click=move |_| reason.set("subtitles".into())>"Subtitles"</button>
            </div>
            <select on:change=move |ev| kind.set(event_target_value(&ev))>
                <option value="">"Shows and movies"</option>
                <option value="series">"Shows"</option>
                <option value="movie">"Movies"</option>
                <option value="sports">"Sports"</option>
            </select>
            <span class="grow"></span>
            <button class="ghost" class:hidden=move || reason.get() == "subtitles" disabled=move || busy.get() title="Search for the next few wanted ones now (they're also searched a few each hour)" on:click=search_now>
                {move || if busy.get() { "Searching\u{2026}" } else { "Search some now" }}
            </button>
        </div>
        {move || (reason.get() == "subtitles").then(|| view! { <crate::subtitles::WantedSubtitles/> })}
        <div class:hidden=move || reason.get() == "subtitles">
        <p class="muted small">"Monitored episodes that have aired and movies that are out, with no file, or a file below the profile's cutoff. Monitoring comes from Sonarr, Radarr and Sportarr until Matinee takes over."</p>
        <ul class="wanted-list">
            {move || reply.get().map(|r| if r.items.is_empty() {
                view! { <li class="muted">"Nothing wanted."</li> }.into_any()
            } else {
                r.items.into_iter().map(|w| {
                    let what = match (w.season, w.number) { (Some(s), Some(e)) => format!("S{s:02}E{e:02}{}", if w.episode_title.is_empty() { String::new() } else { format!(" · {}", w.episode_title) }), _ => w.year.map(|y| y.to_string()).unwrap_or_default() };
                    let label = format!("{} · {what}", w.title);
                    let target = SourcesFor { title_id: Some(w.title_id), episode_id: w.episode_id, label };
                    view! {
                        <li class="card wanted-row">
                            {w.poster.clone().map(|p| view! { <img class="mini-poster" src=crate::library::img(&p, 92) alt="" loading="lazy"/> })}
                            <div class="grow min0">
                                <a class="strong ellipsis" href=format!("#title/{}", w.title_id)>{w.title.clone()}</a>
                                <div class="small ellipsis">{what}</div>
                                <div class="muted small">
                                    {w.air_date.clone().map(|d| format!("Aired {d}")).unwrap_or_default()}
                                    {w.file_quality.clone().map(|q| format!(" · has {q}")).unwrap_or_default()}
                                    {if w.not_out_yet { " · not out yet: searched once it's released".to_owned() } else { w.last_search.clone().map(|t| format!(" · searched {}", crate::when(&t))).unwrap_or_else(|| " · not searched yet".into()) }}
                                </div>
                            </div>
                            <button class="ghost small" title="Search now and pick a release yourself" on:click=move |_| picking.set(Some(target.clone()))>"Find"</button>
                        </li>
                    }
                }).collect_view().into_any()
            })}
        </ul>
        </div>
        {move || picking.get().map(|t| view! { <SourcesSheet target=t on_close=Callback::new(move |_| picking.set(None))/> })}
    }
}

fn verdict_label(v: &str) -> (&'static str, &'static str) {
    match v {
        "same" => ("Same pick", "ok"),
        "better" => ("Matinee's is better", "ok"),
        "equal" => ("Different, as good", "ok"),
        "worse" => ("App's is better", "bad"),
        "different" => ("Different", "warn"),
        "arr_only" => ("Only the app grabbed", "warn"),
        _ => ("Only Matinee", "off"),
    }
}

#[component]
pub fn Shadow() -> impl IntoView {
    let ctx = ctx();
    let verdict = RwSignal::new(String::new());
    let rows = RwSignal::new(None::<Vec<ShadowDecision>>);
    let summary = RwSignal::new(None::<ShadowSummary>);
    let busy = RwSignal::new(None::<&'static str>);
    let load = move || {
        let v = verdict.get_untracked();
        spawn_local(async move {
            match api::shadow(&v).await {
                Ok(r) => rows.set(Some(r)),
                Err(e) => ctx.fail(e),
            }
            if let Ok(s) = api::shadow_summary().await {
                summary.set(Some(s));
            }
        });
    };
    Effect::new(move |_| {
        verdict.track();
        load();
    });
    let run = move |job: &'static str| {
        busy.set(Some(job));
        spawn_local(async move {
            match api::acquire_run(job).await {
                Ok(m) => ctx.say(m, true),
                Err(e) => ctx.fail(e),
            }
            busy.set(None);
            load();
        });
    };
    view! {
        <p class="muted small">"Until Matinee takes over, it only decides what it would download and writes it down. Here each pick sits next to what Sonarr, Radarr or Sportarr grabbed for the same episode or movie."</p>
        {move || summary.get().map(|s| view! {
            <div class="card shadow-summary">
                <div class="row wrap tight">
                    {s.modes.iter().map(|(k, m)| view! { <span class="chip">{format!("{}: {}", match k.as_str() { "series" => "Shows", "movie" => "Movies", _ => "Sports" }, m)}</span> }).collect_view()}
                    <span class="muted small">{s.last_rss.clone().map(|t| format!("Last check for new releases {}", crate::when(&t))).unwrap_or_else(|| "No check for new releases yet since Matinee started".into())}</span>
                </div>
                <div class="row wrap tight">
                    {s.verdicts.iter().map(|(v, n)| { let (l, c) = verdict_label(v); view! { <span class=format!("pill verdict {c}")>{format!("{l}: {n}")}</span> } }).collect_view()}
                    {(s.arr_only > 0).then(|| view! { <span class="pill verdict warn">{format!("Only the app grabbed: {}", s.arr_only)}</span> })}
                </div>
            </div>
        })}
        <div class="row wrap">
            <select on:change=move |ev| verdict.set(event_target_value(&ev))>
                <option value="">"Everything"</option>
                <option value="same">"Same pick"</option>
                <option value="better">"Matinee's is better"</option>
                <option value="worse">"App's is better"</option>
                <option value="equal">"Different, as good"</option>
                <option value="arr_only">"Only the app grabbed"</option>
                <option value="matinee_only">"Only Matinee"</option>
            </select>
            <span class="grow"></span>
            <button class="ghost small" disabled=move || busy.get().is_some() on:click=move |_| run("rss")>{move || if busy.get() == Some("rss") { "Checking\u{2026}" } else { "Check new releases" }}</button>
            <button class="ghost small" disabled=move || busy.get().is_some() on:click=move |_| run("compare")>{move || if busy.get() == Some("compare") { "Comparing\u{2026}" } else { "Compare now" }}</button>
        </div>
        <ul class="shadow-list">
            {move || rows.get().map(|r| if r.is_empty() {
                view! { <li class="muted">"Nothing yet. Picks appear after the next check for new releases."</li> }.into_any()
            } else {
                r.into_iter().map(|d| {
                    let (vl, vc) = verdict_label(&d.verdict);
                    view! {
                        <li class="card shadow-row">
                            <div class="row wrap tight">
                                <a class="strong grow min0 ellipsis" href=format!("#title/{}", d.title_id)>{format!("{}{}", d.title, if d.what.is_empty() { String::new() } else { format!(" · {}", d.what) })}</a>
                                <span class=format!("pill verdict {vc}")>{vl}</span>
                            </div>
                            {(!d.release_title.is_empty()).then(|| view! {
                                <div class="pick">
                                    <span class="who">"Matinee"</span>
                                    <span class="min0 rel" title=d.release_title.clone()>{d.release_title.clone()}</span>
                                    <span class="muted small">{format!("{} · {} · {}{} · {} · {} of {} releases · {}", d.quality, score_text(d.score), if d.cached { "on Premiumize · " } else { "" }, size_text(d.size), d.indexer, d.reason, d.candidates, crate::when(&d.at))}</span>
                                </div>
                            })}
                            {d.arr_title.clone().map(|t| view! {
                                <div class="pick">
                                    <span class="who">"App"</span>
                                    <span class="min0 rel" title=t.clone()>{t.clone()}</span>
                                    <span class="muted small">{format!("{} · {}{}", d.arr_quality.clone().unwrap_or_default(), d.arr_score.map(score_text).unwrap_or_else(|| "?".into()), d.arr_at.clone().map(|a| format!(" · {}", crate::when(&a))).unwrap_or_default())}</span>
                                </div>
                            })}
                            {d.message.clone().map(|m| view! { <p class="muted small">{m}</p> })}
                        </li>
                    }
                }).collect_view().into_any()
            })}
        </ul>
    }
}

fn state_label(s: &str) -> (&'static str, &'static str) {
    match s {
        "downloading" => ("Downloading", "dl"),
        "importing" => ("Importing", "checking"),
        "imported" => ("In the library", "up"),
        "failed" => ("Replaced", "error"),
        _ => ("?", ""),
    }
}

/// Matinee's own downloads (once it downloads by itself) and its blocklist.
#[component]
pub fn Queue() -> impl IntoView {
    let ctx = ctx();
    let rows = RwSignal::new(None::<Vec<QueueItem>>);
    let blocked = RwSignal::new(None::<Vec<BlocklistEntry>>);
    let load = move || {
        spawn_local(async move {
            match api::acquire_queue().await {
                Ok(r) => rows.set(Some(r)),
                Err(e) => ctx.fail(e),
            }
            if let Ok(b) = api::release_blocklist().await {
                blocked.set(Some(b));
            }
        });
    };
    load();
    let timer = set_interval_with_handle(load, std::time::Duration::from_secs(15)).ok();
    on_cleanup(move || {
        if let Some(t) = timer {
            t.clear();
        }
    });
    view! {
        <p class="muted small">"What Matinee downloads by itself, once it has taken over from Sonarr, Radarr or Sportarr. Nothing here ever waits for you: a download that stalls (10 minutes), has a program or no video in it, or can't be imported (15 minutes) is put on the blocklist and the next best release is fetched."</p>
        <ul class="shadow-list">
            {move || rows.get().map(|r| if r.is_empty() {
                view! { <li class="muted">"Nothing yet. Matinee only downloads by itself after the switch (System › Settings › Acquisition)."</li> }.into_any()
            } else {
                r.into_iter().map(|q| {
                    let (label, class) = state_label(&q.state);
                    view! {
                        <li class="card shadow-row">
                            <div class="row wrap tight">
                                <a class="strong grow min0 ellipsis" href=format!("#title/{}", q.title_id)>{format!("{}{}", q.title, if q.what.is_empty() { String::new() } else { format!(" · {}", q.what) })}</a>
                                <span class=format!("pill state {class}")>{label}</span>
                            </div>
                            <div class="small rel">{q.release_title.clone()}</div>
                            {(q.state == "downloading").then(|| view! { <div class="bar"><span style=format!("width: {:.0}%", q.progress * 100.0)></span></div> })}
                            <div class="muted small">{format!("{} · {} · {}{}", q.quality, if q.route == "premiumize" { "Premiumize" } else { "qBittorrent" }, crate::when(&q.added_at), q.message.clone().map(|m| format!(" · {m}")).unwrap_or_default())}</div>
                        </li>
                    }
                }).collect_view().into_any()
            })}
        </ul>
        <h3>"Blocklist"</h3>
        <p class="muted small">"Releases Matinee won't take again for that title."</p>
        <ul class="shadow-list">
            {move || blocked.get().map(|b| if b.is_empty() {
                view! { <li class="muted">"Empty."</li> }.into_any()
            } else {
                b.into_iter().map(|x| { let id = x.id; view! {
                    <li class="card row wrap tight">
                        <div class="grow min0">
                            <div class="strong">{x.title.clone()}</div>
                            <div class="small rel">{x.release_title.clone()}</div>
                            <div class="muted small">{format!("{} · {}", x.reason, crate::when(&x.at))}</div>
                        </div>
                        <button class="ghost small" title="Allow this release again" on:click=move |_| spawn_local(async move { if let Err(e) = api::release_unblock(id).await { ctx.fail(e) } load(); })>"Remove"</button>
                    </li>
                } }).collect_view().into_any()
            })}
        </ul>
    }
}

/// The owner's download settings on a title page: monitored, profile, when a
/// movie counts as out, and Search now.
#[component]
pub fn TitleDownloads(title_id: i64, kind: String) -> impl IntoView {
    let ctx = ctx();
    let info = RwSignal::new(None::<TitleAcquire>);
    let profiles = RwSignal::new(Vec::<QualityProfile>::new());
    let busy = RwSignal::new(false);
    spawn_local(async move {
        if let Ok(i) = api::title_acquire(title_id).await {
            info.set(Some(i));
        }
        if let Ok(s) = api::quality_setup().await {
            profiles.set(s.profiles);
        }
    });
    let save = move |v: serde_json::Value| {
        spawn_local(async move {
            match api::set_title_acquire(title_id, &v).await {
                Ok(i) => info.set(Some(i)),
                Err(e) => ctx.fail(e),
            }
        });
    };
    let search = move |_| {
        busy.set(true);
        spawn_local(async move {
            match api::search_title(title_id).await {
                Ok(m) => ctx.say(m, true),
                Err(e) => ctx.fail(e),
            }
            busy.set(false);
        });
    };
    let set_season = move |season: i64, on: bool| {
        spawn_local(async move {
            match api::set_season_monitored(title_id, season, on).await {
                Ok(i) => info.set(Some(i)),
                Err(e) => ctx.fail(e),
            }
        });
    };
    let movie = kind == "movie";
    let show = kind == "series";
    let sport = kind == "sports";
    let for_kind = kind.clone();
    view! {
        {move || info.get().map(|i| {
            let for_kind = for_kind.clone();
            view! {
                <details class="card title-downloads">
                    <summary>
                        <strong>"Downloading"</strong>
                        <span class="muted small">{format!("  {}{}", if i.monitored { "monitored" } else { "not monitored" }, match i.mode.as_str() { "matinee" => " · Matinee downloads it", "shadow" => " · shadow mode (the old app still downloads)", _ => " · off" })}</span>
                    </summary>
                    <label class="check" title="Monitored: Matinee looks for it (and for better copies) by itself">
                        <input type="checkbox" prop:checked=i.monitored on:change=move |ev| save(serde_json::json!({ "monitored": event_target_checked(&ev) }))/>
                        "Monitored"
                    </label>
                    <label class="check" title="Keep: never deleted by the clean-up, not even when the drive is nearly full">
                        <input type="checkbox" prop:checked=i.keep on:change=move |ev| save(serde_json::json!({ "keep": event_target_checked(&ev) }))/>
                        "Keep (never clean up)"
                    </label>
                    <div class="grid-2">
                        <label>"Profile"
                            <select on:change=move |ev| save(serde_json::json!({ "profile_id": event_target_value(&ev).parse::<i64>().unwrap_or(0) }))>
                                <option value="0" selected=i.profile_id.is_none()>"The default"</option>
                                {move || profiles.get().into_iter().filter(|p| p.kind == "any" || p.kind == for_kind || (for_kind == "sports" && p.kind == "series")).map(|p| { let sel = i.profile_id == Some(p.id); view! { <option value=p.id.to_string() selected=sel>{p.name.clone()}</option> } }).collect_view()}
                            </select>
                        </label>
                        {movie.then(|| { let m = i.min_availability.clone(); view! {
                            <label title="When Matinee starts looking for it">"Counts as out"
                                <select on:change=move |ev| save(serde_json::json!({ "min_availability": event_target_value(&ev) }))>
                                    {[("announced", "Once announced"), ("inCinemas", "In cinemas"), ("released", "Released (digital or disc)")].into_iter().map(|(v, l)| { let sel = m == v; view! { <option value=v selected=sel>{l}</option> } }).collect_view()}
                                </select>
                            </label>
                        } })}
                        {show.then(|| { let n = i.monitor_new.clone(); let t = i.series_type.clone(); view! {
                            <label title="When a new season appears, whether Matinee monitors it (and so downloads it)">"New seasons"
                                <select on:change=move |ev| save(serde_json::json!({ "monitor_new": event_target_value(&ev) }))>
                                    <option value="all" selected=n == "all">"Monitor them"</option>
                                    <option value="none" selected=n == "none">"Leave them alone"</option>
                                </select>
                            </label>
                            <label title="How episodes are numbered in release names. Anime usually uses one running number (episode 1042); daily shows use the air date.">"Kind of show"
                                <select on:change=move |ev| save(serde_json::json!({ "series_type": event_target_value(&ev) }))>
                                    {[("standard", "Seasons and episodes"), ("daily", "Daily (by air date)"), ("anime", "Anime (running numbers)")].into_iter().map(|(v, l)| { let sel = t == v; view! { <option value=v selected=sel>{l}</option> } }).collect_view()}
                                </select>
                            </label>
                        } })}
                    </div>
                    {sport.then(|| {
                        let parts = i.monitored_parts.clone();
                        let types = i.event_types.clone();
                        let toggle = move |list: String, item: &'static str, on: bool, key: &'static str| {
                            let mut v: Vec<String> = list.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty() && s != item).collect();
                            if on {
                                v.push(item.to_owned());
                            }
                            save(serde_json::json!({ key: v.join(",") }));
                        };
                        view! {
                            <div class="season-monitor" title="Which parts of each event to download. Leave them all unticked to download whole events.">
                                <strong class="small">"Card parts"</strong>
                                {["Early Prelims", "Prelims", "Main Card"].into_iter().map(|p| {
                                    let on = parts.split(',').any(|x| x.trim() == p);
                                    let list = parts.clone();
                                    view! { <label class="check"><input type="checkbox" prop:checked=on on:change=move |ev| toggle(list.clone(), p, event_target_checked(&ev), "monitored_parts")/>{p}</label> }
                                }).collect_view()}
                            </div>
                            <label title="Delete each event's files this many days after the event, watched or not (like Sportarr's league retention). 0: only once watched, by the usual clean-up rules.">"Delete events after (days)"
                                <input type="number" min="0" max="3650" prop:value=i.delete_after_days.to_string()
                                    on:change=move |ev| save(serde_json::json!({ "delete_after_days": event_target_value(&ev).parse::<i64>().unwrap_or(0) }))/>
                            </label>
                            <div class="season-monitor" title="Which kinds of event new ones are monitored for">
                                <strong class="small">"Events to follow"</strong>
                                {[("PPV", "Numbered events"), ("FightNight", "Fight Nights"), ("ContenderSeries", "Contender Series"), ("Other", "Everything else")].into_iter().map(|(v, l)| {
                                    let on = types.split(',').any(|x| x.trim() == v);
                                    let list = types.clone();
                                    view! { <label class="check"><input type="checkbox" prop:checked=on on:change=move |ev| toggle(list.clone(), v, event_target_checked(&ev), "event_types")/>{l}</label> }
                                }).collect_view()}
                            </div>
                        }
                    })}
                    {(show && !i.seasons.is_empty()).then(|| view! {
                        <div class="season-monitor" title="Tick a season to have Matinee download all of it; untick to stop looking for it">
                            {i.seasons.iter().map(|s| {
                                let season = s.season;
                                let all = s.monitored == s.episodes && s.episodes > 0;
                                let some = s.monitored > 0 && !all;
                                let label = if season == 0 { "Specials".to_string() } else { format!("Season {season}") };
                                view! {
                                    <label class="check">
                                        <input type="checkbox" prop:checked=all prop:indeterminate=some on:change=move |ev| set_season(season, event_target_checked(&ev))/>
                                        {label}
                                        <span class="muted small">{format!(" {} of {} here", s.have, s.episodes)}</span>
                                    </label>
                                }
                            }).collect_view()}
                        </div>
                    })}
                    <div class="row end">
                        <button class="ghost" disabled=move || busy.get() title="Search every indexer for what's wanted of this now" on:click=search>{move || if busy.get() { "Searching\u{2026}" } else { "Search now" }}</button>
                    </div>
                </details>
            }
        })}
    }
}
