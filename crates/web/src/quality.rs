//! System › Quality: which releases are wanted and which one wins. Quality
//! profiles, custom formats (with TRaSH import), size limits per quality,
//! release rules, and "Try a release" to see what the engine makes of a name.

use crate::api;
use crate::ctx;
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Try,
    Profiles,
    Formats,
    Sizes,
    Rules,
    Naming,
}

impl View {
    const ALL: [View; 6] = [View::Try, View::Profiles, View::Formats, View::Sizes, View::Rules, View::Naming];
    fn label(self) -> &'static str {
        match self {
            View::Try => "Try a release",
            View::Profiles => "Profiles",
            View::Formats => "Custom formats",
            View::Sizes => "Sizes",
            View::Rules => "Release rules",
            View::Naming => "Naming",
        }
    }
    fn tip(self) -> &'static str {
        match self {
            View::Try => "Paste a release name and see its quality, matching formats, score and whether it's wanted",
            View::Profiles => "Which qualities are allowed, how formats score, and when upgrades stop",
            View::Formats => "Named rules that add or take away points (resolution, source, cached, group ...)",
            View::Sizes => "Smallest and largest size for each quality, per minute of running time",
            View::Rules => "Words a release must contain or must not contain",
            View::Naming => "Checks that Matinee would name every file in the library as it's named now",
        }
    }
}

const KINDS: [(&str, &str); 12] = [
    ("title", "Name matches (regex)"),
    ("group", "Release group (regex)"),
    ("resolution", "Resolution"),
    ("source", "Source"),
    ("modifier", "Modifier"),
    ("language", "Language"),
    ("size", "Size (GB)"),
    ("release_type", "Single, multi or pack"),
    ("cached", "On Premiumize"),
    ("library", "Already on disk"),
    ("flag", "Indexer flag"),
    ("kind", "Movie or show"),
];

fn kind_label(k: &str) -> &'static str {
    KINDS.iter().find(|(x, _)| *x == k).map(|(_, l)| *l).unwrap_or("?")
}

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
pub fn QualityTab() -> impl IntoView {
    let ctx = ctx();
    let view = RwSignal::new(View::Try);
    let setup = RwSignal::new(None::<QualitySetup>);
    let load = move || {
        spawn_local(async move {
            match api::quality_setup().await {
                Ok(s) => setup.set(Some(s)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    load();
    let reload = Callback::new(move |_| load());
    view! {
        <p class="muted">"How Matinee chooses releases to download. It starts out exactly like the Any profiles in Sonarr and Radarr: resolution first, then whether Premiumize already has it, then the source."</p>
        <div class="chips scroll sub-tabs" role="tablist">
            {View::ALL.into_iter().map(|v| view! {
                <button class="chip" role="tab" class:active=move || view.get() == v title=v.tip() aria-selected=move || (view.get() == v).to_string()
                    on:click=move |_| view.set(v)>{v.label()}</button>
            }).collect_view()}
        </div>
        {move || setup.get().map(|s| match view.get() {
            View::Try => view! { <TryIt setup=s/> }.into_any(),
            View::Profiles => view! { <Profiles setup=s reload=reload/> }.into_any(),
            View::Formats => view! { <Formats setup=s reload=reload/> }.into_any(),
            View::Sizes => view! { <Sizes setup=s reload=reload/> }.into_any(),
            View::Rules => view! { <Rules setup=s reload=reload/> }.into_any(),
            View::Naming => view! { <NamingView/> }.into_any(),
        })}
    }
}

// ---------- Try a release ----------

#[component]
fn TryIt(setup: QualitySetup) -> impl IntoView {
    let ctx = ctx();
    let title = RwSignal::new(String::new());
    let size_gb = RwSignal::new(String::new());
    let kind = RwSignal::new("series".to_owned());
    let runtime = RwSignal::new(String::new());
    let cached = RwSignal::new(false);
    let profile = RwSignal::new(None::<i64>);
    let result = RwSignal::new(None::<ReleaseDecision>);
    let profiles = setup.profiles.clone();
    let run = move || {
        let t = TryRelease {
            title: title.get_untracked(),
            size: (size_gb.get_untracked().replace(',', ".").trim().parse::<f64>().unwrap_or(0.0) * 1_073_741_824.0) as u64,
            kind: kind.get_untracked(),
            runtime: runtime.get_untracked().trim().parse().ok(),
            cached: cached.get_untracked(),
            profile_id: profile.get_untracked(),
            ..Default::default()
        };
        spawn_local(async move {
            match api::try_release(&t).await {
                Ok(d) => result.set(Some(d)),
                Err(e) => ctx.fail(e),
            }
        });
    };
    view! {
        <form class="card try-form" on:submit=move |ev| { ev.prevent_default(); run(); }>
            <label>"Release name"
                <input placeholder="Severance.S02E03.2160p.ATVP.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-FLUX" prop:value=move || title.get() on:input=move |ev| title.set(event_target_value(&ev))/>
            </label>
            <div class="grid-2">
                <label>"For"
                    <select on:change=move |ev| kind.set(event_target_value(&ev))>
                        <option value="series">"A show"</option>
                        <option value="movie">"A movie"</option>
                    </select>
                </label>
                <label>"Profile"
                    <select on:change=move |ev| profile.set(event_target_value(&ev).parse().ok())>
                        <option value="">"The default for it"</option>
                        {profiles.iter().map(|p| view! { <option value=p.id.to_string()>{p.name.clone()}</option> }).collect_view()}
                    </select>
                </label>
                <label>"Size (GB, optional)"<input inputmode="decimal" prop:value=move || size_gb.get() on:input=move |ev| size_gb.set(event_target_value(&ev))/></label>
                <label>"Minutes long (optional)"<input inputmode="numeric" prop:value=move || runtime.get() on:input=move |ev| runtime.set(event_target_value(&ev))/></label>
            </div>
            <label class="check"><input type="checkbox" prop:checked=move || cached.get() on:change=move |ev| cached.set(event_target_checked(&ev))/>"Premiumize has it"</label>
            <div class="row end"><button class="primary">"Check"</button></div>
        </form>
        {move || result.get().map(|d| view! {
            <div class="card decision" class:ok=d.accepted class:bad=!d.accepted>
                <div class="row wrap">
                    <strong class="grow">{if d.accepted { "Wanted" } else { "Not wanted" }}</strong>
                    <span class="chip">{d.quality.clone()}</span>
                    <span class="score" title="Custom format score">{score_text(d.score)}</span>
                </div>
                <div class="row wrap tight">
                    {d.formats.iter().map(|f| view! { <span class="chip tag">{f.clone()}</span> }).collect_view()}
                </div>
                <p class="muted small">{format!("{} · {} · group {}{}", d.source, d.release_type, if d.group.is_empty() { "?" } else { &d.group }, if d.meets_cutoff { " · good enough: no upgrade after this" } else { "" })}</p>
                {(!d.rejections.is_empty()).then(|| view! { <ul class="rejections">{d.rejections.iter().map(|r| view! { <li>{r.clone()}</li> }).collect_view()}</ul> })}
            </div>
        })}
    }
}

// ---------- Profiles ----------

#[component]
fn Profiles(setup: QualitySetup, reload: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let editing = RwSignal::new(None::<QualityProfile>);
    let formats = StoredValue::new(setup.formats.clone());
    let profiles = setup.profiles.clone();
    let blank = {
        let s = setup.clone();
        move || QualityProfile {
            name: "New profile".into(),
            kind: "any".into(),
            upgrade_allowed: true,
            cutoff: s.qualities.last().map(|q| q.name.clone()).unwrap_or_default(),
            min_upgrade_format_score: 1,
            items: s.qualities.iter().map(|q| ProfileItem { name: q.name.clone(), qualities: vec![q.name.clone()], allowed: q.resolution >= 720 }).collect(),
            ..Default::default()
        }
    };
    view! {
        <div class="row end"><button class="primary" on:click=move |_| editing.set(Some(blank()))>"Add profile"</button></div>
        <ul class="plain-list">
            {profiles.into_iter().map(|p| {
                let (p2, p3) = (p.clone(), p.clone());
                let allowed: usize = p.items.iter().filter(|i| i.allowed).map(|i| i.qualities.len()).sum();
                view! {
                    <li class="card row wrap">
                        <div class="grow min0">
                            <strong>{p.name.clone()}</strong>
                            <div class="muted small">{format!("{} · {allowed} qualities allowed · {} · upgrades stop at {} and score {}", match p.kind.as_str() { "series" => "Shows", "movie" => "Movies", _ => "Shows and movies" }, if p.upgrade_allowed { "upgrades on" } else { "no upgrades" }, p.cutoff, score_text(p.cutoff_format_score))}</div>
                        </div>
                        <button class="ghost small" on:click=move |_| editing.set(Some(p2.clone()))>"Edit"</button>
                        <button class="ghost small" title="Make a copy to change" on:click=move |_| { let mut c = p3.clone(); c.id = 0; c.name = format!("{} (copy)", c.name); c.kind = "any".into(); editing.set(Some(c)); }>"Clone"</button>
                        <button class="ghost small danger" on:click=move |_| {
                            let id = p.id;
                            if web_sys::window().and_then(|w| w.confirm_with_message(&format!("Remove the profile {}?", p.name)).ok()).unwrap_or(false) {
                                spawn_local(async move { match api::delete_profile(id).await { Ok(()) => reload.run(()), Err(e) => ctx.fail(e) } });
                            }
                        }>"Remove"</button>
                    </li>
                }
            }).collect_view()}
        </ul>
        {move || editing.get().map(|p| view! { <ProfileEditor profile=p formats=formats.get_value() on_done=Callback::new(move |saved: bool| { editing.set(None); if saved { reload.run(()) } })/> })}
    }
}

#[component]
fn ProfileEditor(profile: QualityProfile, formats: Vec<CustomFormat>, on_done: Callback<bool>) -> impl IntoView {
    let ctx = ctx();
    let p = RwSignal::new(profile);
    let num = |v: &str| v.replace([',', ' '], "").replace('−', "-").trim().parse::<i64>().unwrap_or(0);
    let save = move |_| {
        let prof = p.get_untracked();
        spawn_local(async move {
            match api::save_profile(&prof).await {
                Ok(()) => {
                    ctx.say("Saved", true);
                    on_done.run(true);
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let move_item = move |i: usize, up: bool| p.update(|x| {
        let j = if up { i.checked_sub(1) } else { (i + 1 < x.items.len()).then_some(i + 1) };
        if let Some(j) = j {
            x.items.swap(i, j);
        }
    });
    // Splits a quality out of its group (as its own rung just above it).
    let split = move |i: usize, q: String| p.update(|x| {
        x.items[i].qualities.retain(|n| *n != q);
        let allowed = x.items[i].allowed;
        x.items.insert(i + 1, ProfileItem { name: q.clone(), qualities: vec![q], allowed });
        if x.items[i].qualities.is_empty() {
            x.items.remove(i);
        }
    });
    // Joins a rung into the one above (equal rank).
    let join_up = move |i: usize| p.update(|x| {
        if i == 0 {
            return;
        }
        let item = x.items.remove(i);
        let above = &mut x.items[i - 1];
        if above.qualities.len() == 1 && above.name == above.qualities[0] {
            above.name = format!("{} group", above.name);
        }
        above.qualities.extend(item.qualities);
    });
    view! {
        <div class="overlay dialog-overlay" on:click=move |_| on_done.run(false)>
            <div class="dialog card wide" on:click=|ev| ev.stop_propagation()>
                <h2>{move || format!("Profile: {}", p.with(|x| x.name.clone()))}</h2>
                <div class="grid-2">
                    <label>"Name"<input prop:value=move || p.with(|x| x.name.clone()) on:input=move |ev| p.update(|x| x.name = event_target_value(&ev))/></label>
                    <label>"Used for"
                        <select on:change=move |ev| p.update(|x| x.kind = event_target_value(&ev))>
                            {[("any", "Shows and movies"), ("series", "Shows (the default for shows)"), ("movie", "Movies (the default for movies)")].into_iter().map(|(v, l)| view! {
                                <option value=v selected=move || p.with(|x| x.kind == v)>{l}</option>
                            }).collect_view()}
                        </select>
                    </label>
                </div>
                <label class="check"><input type="checkbox" prop:checked=move || p.with(|x| x.upgrade_allowed) on:change=move |ev| p.update(|x| x.upgrade_allowed = event_target_checked(&ev))/>"Upgrade to better releases after the first download"</label>
                <div class="grid-2">
                    <label>"Upgrades stop at"
                        <select on:change=move |ev| p.update(|x| x.cutoff = event_target_value(&ev))>
                            {move || p.with(|x| x.items.iter().filter(|i| i.allowed).map(|i| { let n = i.name.clone(); let n2 = n.clone(); let sel = x.cutoff == n; view! { <option value=n selected=sel>{n2}</option> } }).collect_view())}
                        </select>
                    </label>
                    <label title="Upgrading also stops once a release scores this much">"…and score"<input inputmode="numeric" prop:value=move || score_text(p.with(|x| x.cutoff_format_score)) on:change=move |ev| p.update(|x| x.cutoff_format_score = num(&event_target_value(&ev)))/></label>
                    <label title="Releases scoring less are never taken">"Lowest score taken"<input inputmode="numeric" prop:value=move || score_text(p.with(|x| x.min_format_score)) on:change=move |ev| p.update(|x| x.min_format_score = num(&event_target_value(&ev)))/></label>
                    <label title="An upgrade of the same quality must score at least this much more">"Upgrade needs at least"<input inputmode="numeric" prop:value=move || score_text(p.with(|x| x.min_upgrade_format_score)) on:change=move |ev| p.update(|x| x.min_upgrade_format_score = num(&event_target_value(&ev)))/></label>
                </div>
                <h3>"Qualities, best last"</h3>
                <p class="hint">"Ticked ones are allowed. Qualities in one group count as equal, and their custom-format score decides. Join a quality to the one above to make them equal, or take one out of a group."</p>
                <ul class="profile-items">
                    {move || p.with(|x| x.items.clone()).into_iter().enumerate().map(|(i, item)| {
                        let group = item.qualities.len() > 1;
                        view! {
                            <li class:off=!item.allowed>
                                <label class="check grow min0"><input type="checkbox" prop:checked=item.allowed on:change=move |ev| p.update(|x| x.items[i].allowed = event_target_checked(&ev))/>
                                    <span class="min0">{item.name.clone()}</span>
                                </label>
                                <button class="ghost small icon-only" title="Move up (worse)" aria-label="Move up" on:click=move |_| move_item(i, true)>"↑"</button>
                                <button class="ghost small icon-only" title="Move down (better)" aria-label="Move down" on:click=move |_| move_item(i, false)>"↓"</button>
                                <button class="ghost small icon-only" title="Join the one above (equal rank)" aria-label="Join above" on:click=move |_| join_up(i)>"⤒"</button>
                                {group.then(|| view! {
                                    <div class="group-members">
                                        {item.qualities.iter().map(|q| { let q2 = q.clone(); view! {
                                            <button class="chip" title="Take it out of the group" on:click=move |_| split(i, q2.clone())>{q.clone()}" ×"</button>
                                        } }).collect_view()}
                                    </div>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
                <h3>"Custom format scores"</h3>
                <p class="hint">"Points each matching format adds (or takes away). The release with the best quality rung, then the highest total, wins."</p>
                <div class="score-table">
                    {formats.into_iter().map(|f| {
                        let id = f.id;
                        view! {
                            <label class="score-row">
                                <span class="grow min0">{f.name.clone()}</span>
                                <input inputmode="numeric" prop:value=move || score_text(p.with(|x| x.scores.iter().find(|(fid, _)| *fid == id).map(|(_, s)| *s).unwrap_or(0)))
                                    on:change=move |ev| { let v = num(&event_target_value(&ev)); p.update(|x| { x.scores.retain(|(fid, _)| *fid != id); if v != 0 { x.scores.push((id, v)); } }) }/>
                            </label>
                        }
                    }).collect_view()}
                </div>
                <div class="row end">
                    <button class="ghost" on:click=move |_| on_done.run(false)>"Cancel"</button>
                    <button class="primary" on:click=save>"Save"</button>
                </div>
            </div>
        </div>
    }
}

// ---------- Custom formats ----------

#[component]
fn Formats(setup: QualitySetup, reload: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let editing = RwSignal::new(None::<CustomFormat>);
    let importing = RwSignal::new(false);
    let import_text = RwSignal::new(String::new());
    let import_app = RwSignal::new("sonarr".to_owned());
    let do_import = move |_| {
        let text = import_text.get_untracked();
        let app = import_app.get_untracked();
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            return ctx.say("That isn't valid JSON.", false);
        };
        spawn_local(async move {
            match api::import_formats(&app, &v).await {
                Ok(m) => {
                    ctx.say(m, true);
                    importing.set(false);
                    import_text.set(String::new());
                    reload.run(());
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    view! {
        <div class="row end">
            <button class="ghost" title="Paste a custom format exported from Sonarr or Radarr, or one of TRaSH's" on:click=move |_| importing.set(true)>"Import JSON"</button>
            <button class="primary" on:click=move |_| editing.set(Some(CustomFormat { name: "New format".into(), conditions: vec![FormatCondition { kind: "title".into(), ..Default::default() }], ..Default::default() }))>"Add format"</button>
        </div>
        <ul class="plain-list">
            {setup.formats.iter().cloned().map(|f| {
                let f2 = f.clone();
                let summary = f.conditions.iter().map(|c| format!("{}{}{}", if c.negate { "not " } else { "" }, kind_label(&c.kind).to_lowercase(), if c.value.is_empty() || c.kind == "title" && c.value.len() > 40 { String::new() } else { format!(" {}", c.value) })).collect::<Vec<_>>().join(", ");
                let summary_tip = summary.clone();
                view! {
                    <li class="card row wrap">
                        <div class="grow min0">
                            <strong>{f.name.clone()}</strong>
                            <div class="muted small ellipsis" title=summary_tip>{summary}</div>
                        </div>
                        <button class="ghost small" on:click=move |_| editing.set(Some(f2.clone()))>"Edit"</button>
                        <button class="ghost small danger" on:click=move |_| {
                            let id = f.id;
                            if web_sys::window().and_then(|w| w.confirm_with_message(&format!("Remove {}? Its scores go from every profile.", f.name)).ok()).unwrap_or(false) {
                                spawn_local(async move { match api::delete_format(id).await { Ok(()) => reload.run(()), Err(e) => ctx.fail(e) } });
                            }
                        }>"Remove"</button>
                    </li>
                }
            }).collect_view()}
        </ul>
        {move || importing.get().then(|| view! {
            <div class="overlay dialog-overlay" on:click=move |_| importing.set(false)>
                <div class="dialog card" on:click=|ev| ev.stop_propagation()>
                    <h2>"Import custom formats"</h2>
                    <p class="hint">"Paste one format or a list, as Sonarr/Radarr export them (Settings › Custom Formats › Export) or from TRaSH's guides. A format with the same name is updated."</p>
                    <label>"From"
                        <select on:change=move |ev| import_app.set(event_target_value(&ev))>
                            <option value="sonarr">"Sonarr (shows)"</option>
                            <option value="radarr">"Radarr (movies)"</option>
                        </select>
                    </label>
                    <textarea class="code" rows="12" placeholder="{\"name\": \"...\", \"specifications\": [...]}" prop:value=move || import_text.get() on:input=move |ev| import_text.set(event_target_value(&ev))></textarea>
                    <div class="row end">
                        <button class="ghost" on:click=move |_| importing.set(false)>"Cancel"</button>
                        <button class="primary" on:click=do_import>"Import"</button>
                    </div>
                </div>
            </div>
        })}
        {move || editing.get().map(|f| view! { <FormatEditor format=f on_done=Callback::new(move |saved: bool| { editing.set(None); if saved { reload.run(()) } })/> })}
    }
}

#[component]
fn FormatEditor(format: CustomFormat, on_done: Callback<bool>) -> impl IntoView {
    let ctx = ctx();
    let f = RwSignal::new(format);
    let save = move |_| {
        let fmt = f.get_untracked();
        spawn_local(async move {
            match api::save_format(&fmt).await {
                Ok(()) => {
                    ctx.say("Saved", true);
                    on_done.run(true);
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let value_input = move |i: usize, kind: String| -> AnyView {
        let set = move |v: String| f.update(|x| x.conditions[i].value = v);
        let current = move || f.with(|x| x.conditions.get(i).map(|c| c.value.clone()).unwrap_or_default());
        let select = |opts: &'static [(&'static str, &'static str)]| view! {
            <select on:change=move |ev| set(event_target_value(&ev))>
                {opts.iter().map(|(v, l)| view! { <option value=*v selected=move || current() == *v>{*l}</option> }).collect_view()}
            </select>
        }.into_any();
        match kind.as_str() {
            "resolution" => select(&[("2160", "2160p (4K)"), ("1080", "1080p"), ("720", "720p"), ("576", "576p"), ("480", "480p")]),
            "source" => select(&[("web", "WEB-DL"), ("webrip", "WEBRip"), ("bluray", "Blu-ray"), ("tv", "HDTV / TV"), ("dvd", "DVD"), ("cam", "CAM"), ("telesync", "Telesync"), ("telecine", "Telecine"), ("workprint", "Workprint"), ("unknown", "Unknown")]),
            "modifier" => select(&[("remux", "Remux"), ("brdisk", "BR-DISK"), ("regional", "Regional"), ("screener", "Screener"), ("rawhd", "Raw HD")]),
            "release_type" => select(&[("single", "One episode"), ("multi", "Several episodes"), ("pack", "Season pack")]),
            "kind" => select(&[("series", "A show"), ("movie", "A movie")]),
            "flag" => select(&[("freeleech", "Freeleech"), ("halfleech", "Half leech"), ("doubleupload", "Double upload"), ("internal", "Internal"), ("scene", "Scene")]),
            "cached" | "library" => view! { <span class="muted small">"(no value)"</span> }.into_any(),
            "size" => view! {
                <span class="row tight">
                    <input inputmode="decimal" placeholder="more than" prop:value=move || f.with(|x| x.conditions[i].min.map(|v| v.to_string()).unwrap_or_default()) on:change=move |ev| f.update(|x| x.conditions[i].min = event_target_value(&ev).trim().parse().ok())/>
                    <input inputmode="decimal" placeholder="at most" prop:value=move || f.with(|x| x.conditions[i].max.map(|v| v.to_string()).unwrap_or_default()) on:change=move |ev| f.update(|x| x.conditions[i].max = event_target_value(&ev).trim().parse().ok())/>
                </span>
            }.into_any(),
            _ => view! { <input class="grow" placeholder=if kind == "language" { "English" } else { "a regular expression" } prop:value=current on:input=move |ev| set(event_target_value(&ev))/> }.into_any(),
        }
    };
    view! {
        <div class="overlay dialog-overlay" on:click=move |_| on_done.run(false)>
            <div class="dialog card wide" on:click=|ev| ev.stop_propagation()>
                <h2>"Custom format"</h2>
                <label>"Name"<input prop:value=move || f.with(|x| x.name.clone()) on:input=move |ev| f.update(|x| x.name = event_target_value(&ev))/></label>
                <label class="check"><input type="checkbox" prop:checked=move || f.with(|x| x.include_in_rename) on:change=move |ev| f.update(|x| x.include_in_rename = event_target_checked(&ev))/>"Put it in file names when renaming"</label>
                <h3>"Conditions"</h3>
                <p class="hint">"Conditions of the same kind: any one is enough, unless marked required. Conditions of different kinds must all match. \"Not\" turns a condition around."</p>
                <ul class="conditions">
                    {move || f.with(|x| x.conditions.clone()).into_iter().enumerate().map(|(i, c)| {
                        let kind = c.kind.clone();
                        view! {
                            <li class="card">
                                <div class="row wrap">
                                    <select on:change=move |ev| f.update(|x| { x.conditions[i].kind = event_target_value(&ev); x.conditions[i].value.clear(); })>
                                        {KINDS.iter().map(|(v, l)| { let sel = c.kind == *v; view! { <option value=*v selected=sel>{*l}</option> } }).collect_view()}
                                    </select>
                                    {value_input(i, kind)}
                                </div>
                                <div class="row wrap">
                                    <label class="check small"><input type="checkbox" prop:checked=c.negate on:change=move |ev| f.update(|x| x.conditions[i].negate = event_target_checked(&ev))/>"Not"</label>
                                    <label class="check small"><input type="checkbox" prop:checked=c.required on:change=move |ev| f.update(|x| x.conditions[i].required = event_target_checked(&ev))/>"Required"</label>
                                    <span class="grow"></span>
                                    <button class="ghost small danger" on:click=move |_| f.update(|x| { x.conditions.remove(i); })>"Remove"</button>
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                <button class="ghost" on:click=move |_| f.update(|x| x.conditions.push(FormatCondition { kind: "title".into(), ..Default::default() }))>"Add condition"</button>
                <div class="row end">
                    <button class="ghost" on:click=move |_| on_done.run(false)>"Cancel"</button>
                    <button class="primary" on:click=save>"Save"</button>
                </div>
            </div>
        </div>
    }
}

// ---------- Sizes ----------

#[component]
fn Sizes(setup: QualitySetup, reload: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let list = RwSignal::new(setup.qualities.clone());
    let save = move |_| {
        let l = list.get_untracked();
        spawn_local(async move {
            match api::save_qualities(&l).await {
                Ok(()) => {
                    ctx.say("Saved", true);
                    reload.run(());
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let parse = |v: String| v.replace(',', ".").trim().parse::<f64>().ok();
    view! {
        <p class="hint">"Megabytes per minute of running time (a season pack: times its episodes). Too small usually means a fake or a sample; too big, a waste of space. 4K starts at 10 MB/min so normal HEVC 4K WEB releases pass."</p>
        <div class="sizes-table">
            <div class="sizes-row head"><span>"Quality"</span><span>"Smallest"</span><span>"Ideal"</span><span>"Largest"</span></div>
            {move || list.get().into_iter().enumerate().map(|(i, q)| view! {
                <div class="sizes-row">
                    <span class="min0 ellipsis">{q.name.clone()}</span>
                    <input inputmode="decimal" prop:value=q.min_mb_min.to_string() on:change=move |ev| list.update(|l| l[i].min_mb_min = parse(event_target_value(&ev)).unwrap_or(0.0))/>
                    <input inputmode="decimal" placeholder="–" prop:value=q.preferred_mb_min.map(|v| v.to_string()).unwrap_or_default() on:change=move |ev| list.update(|l| l[i].preferred_mb_min = parse(event_target_value(&ev)))/>
                    <input inputmode="decimal" placeholder="∞" prop:value=q.max_mb_min.map(|v| v.to_string()).unwrap_or_default() on:change=move |ev| list.update(|l| l[i].max_mb_min = parse(event_target_value(&ev)))/>
                </div>
            }).collect_view()}
        </div>
        <div class="row end"><button class="primary" on:click=save>"Save sizes"</button></div>
    }
}

// ---------- Release rules ----------

#[component]
fn Rules(setup: QualitySetup, reload: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let editing = RwSignal::new(None::<ReleaseProfile>);
    view! {
        <div class="row end"><button class="primary" on:click=move |_| editing.set(Some(ReleaseProfile { name: "New rule".into(), enabled: true, ..Default::default() }))>"Add rule"</button></div>
        <ul class="plain-list">
            {setup.release_profiles.iter().cloned().map(|p| {
                let p2 = p.clone();
                view! {
                    <li class="card row wrap" class:off=!p.enabled>
                        <div class="grow min0">
                            <strong>{p.name.clone()}</strong>
                            <div class="muted small ellipsis">{format!("{}{}{}", if p.required.is_empty() { String::new() } else { format!("must contain {} · ", p.required.len()) }, if p.ignored.is_empty() { String::new() } else { format!("must not contain {} ", p.ignored.len()) }, if p.tags.is_empty() { "· every title".to_owned() } else { format!("· tags {}", p.tags.join(", ")) })}</div>
                        </div>
                        <button class="ghost small" on:click=move |_| editing.set(Some(p2.clone()))>"Edit"</button>
                        <button class="ghost small danger" on:click=move |_| {
                            let id = p.id;
                            if web_sys::window().and_then(|w| w.confirm_with_message(&format!("Remove {}?", p.name)).ok()).unwrap_or(false) {
                                spawn_local(async move { match api::delete_release_profile(id).await { Ok(()) => reload.run(()), Err(e) => ctx.fail(e) } });
                            }
                        }>"Remove"</button>
                    </li>
                }
            }).collect_view()}
        </ul>
        {move || editing.get().map(|p| {
            let rp = RwSignal::new(p);
            let lines = |v: &[String]| v.join("\n");
            let split = |s: String| s.lines().map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect::<Vec<_>>();
            let save = move |_| {
                let r = rp.get_untracked();
                spawn_local(async move {
                    match api::save_release_profile(&r).await {
                        Ok(()) => {
                            editing.set(None);
                            reload.run(());
                        }
                        Err(e) => ctx.fail(e),
                    }
                });
            };
            view! {
                <div class="overlay dialog-overlay" on:click=move |_| editing.set(None)>
                    <div class="dialog card" on:click=|ev| ev.stop_propagation()>
                        <h2>"Release rule"</h2>
                        <label>"Name"<input prop:value=move || rp.with(|x| x.name.clone()) on:input=move |ev| rp.update(|x| x.name = event_target_value(&ev))/></label>
                        <label class="check"><input type="checkbox" prop:checked=move || rp.with(|x| x.enabled) on:change=move |ev| rp.update(|x| x.enabled = event_target_checked(&ev))/>"On"</label>
                        <label>"Must contain one of (one per line)"<textarea rows="3" prop:value=move || rp.with(|x| lines(&x.required)) on:change=move |ev| rp.update(|x| x.required = split(event_target_value(&ev)))></textarea></label>
                        <label>"Must not contain any of"<textarea class="code" rows="4" prop:value=move || rp.with(|x| lines(&x.ignored)) on:change=move |ev| rp.update(|x| x.ignored = split(event_target_value(&ev)))></textarea></label>
                        <p class="hint">"Plain words match anywhere, ignoring case. Write /pattern/ for a regular expression."</p>
                        <label>"Only for titles tagged (optional)"<input placeholder="anime, kids" prop:value=move || rp.with(|x| x.tags.join(", ")) on:change=move |ev| rp.update(|x| x.tags = event_target_value(&ev).split(',').map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect())/></label>
                        <div class="row end">
                            <button class="ghost" on:click=move |_| editing.set(None)>"Cancel"</button>
                            <button class="primary" on:click=save>"Save"</button>
                        </div>
                    </div>
                </div>
            }
        })}
    }
}

#[component]
fn NamingView() -> impl IntoView {
    let ctx = ctx();
    let check = RwSignal::new(None::<NamingCheck>);
    spawn_local(async move {
        match api::naming_check().await {
            Ok(c) => check.set(Some(c)),
            Err(e) => ctx.fail(e),
        }
    });
    view! {
        <p class="hint">"New files are named by the formats in System › Settings › Naming (they start as Sonarr's and Radarr's). Here every file already in the library is named again, to check nothing would come out different."</p>
        {move || match check.get() {
            None => view! { <p class="muted">"Checking\u{2026}"</p> }.into_any(),
            Some(c) => view! {
                <div class="card">
                    <strong>{format!("{} of {} files would be named exactly as they are", c.same, c.total)}</strong>
                    <p class="muted small">"The rest were usually named before a show's title changed, or brought in without renaming; Sonarr leaves those as they are too, and so does Matinee."</p>
                </div>
                <ul class="plain-list">
                    {c.differences.into_iter().map(|(is, would)| view! {
                        <li class="card naming-diff">
                            <div class="small rel"><span class="muted">"Now: "</span>{is.rsplit('/').next().unwrap_or_default().to_owned()}</div>
                            <div class="small rel"><span class="muted">"Matinee: "</span>{would.rsplit('/').next().unwrap_or_default().to_owned()}</div>
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}
