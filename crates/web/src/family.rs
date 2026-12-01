//! The parent's controls for one person (System › People): what a kid may
//! watch, when, how many requests a week, what's been approved, and what
//! they watched. Plus "Notifications on this device".

use crate::api;
use crate::ctx;
use crate::library::img;
use gloo_net::http::Request;
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/push.js")]
extern "C" {
    #[wasm_bindgen(js_name = pushSupport)]
    fn push_support() -> String;
    #[wasm_bindgen(js_name = pushEnabled)]
    async fn push_enabled() -> JsValue;
    #[wasm_bindgen(js_name = enablePush, catch)]
    async fn enable_push(key: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = deviceLabel)]
    fn device_label() -> String;
}

const AGES: [(Option<i64>, &str); 7] = [
    (None, "Only what I approve"),
    (Some(0), "All ages (G, TV-Y, TV-G)"),
    (Some(7), "7+ (TV-Y7)"),
    (Some(10), "10+ (PG, TV-PG)"),
    (Some(13), "13+ (PG-13)"),
    (Some(16), "16+ (TV-14, 16)"),
    (Some(18), "Everything"),
];

#[component]
pub fn FamilyPanel(user_id: i64, role: Role, name: String) -> impl IntoView {
    let ctx = ctx();
    let rules = RwSignal::new(None::<FamilyRules>);
    let genres = RwSignal::new(Vec::<String>::new());
    let people = RwSignal::new(Vec::<UserRow>::new());
    let grants = RwSignal::new(Vec::<Grant>::new());
    let activity = RwSignal::new(None::<Vec<PlayRecord>>);
    let kid = role == Role::Kid;
    let load = move || {
        spawn_local(async move {
            match api::family_rules(user_id).await {
                Ok(r) => rules.set(Some(r)),
                Err(e) => ctx.fail(e),
            }
            if kid {
                if let Ok(r) = Request::get("/api/library/genres").send().await {
                    if let Ok(g) = r.json::<Vec<String>>().await {
                        genres.set(g);
                    }
                }
                if let Ok(u) = api::users().await {
                    people.set(u);
                }
                if let Ok(g) = api::grants(user_id).await {
                    grants.set(g);
                }
                if let Ok(a) = api::activity(user_id).await {
                    activity.set(Some(a));
                }
            }
        });
    };
    load();
    let save = move || {
        let Some(r) = rules.get_untracked() else { return };
        spawn_local(async move {
            match api::save_family_rules(user_id, &r).await {
                Ok(r) => {
                    rules.set(Some(r));
                    ctx.say("Saved.", true);
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let edit = move |f: Box<dyn FnOnce(&mut FamilyRules)>| {
        rules.update(|r| {
            if let Some(r) = r {
                f(r)
            }
        })
    };
    let toggle_genre = move |g: String, blocked: bool| {
        edit(Box::new(move |r| {
            let list = if blocked { &mut r.blocked_genres } else { &mut r.allowed_genres };
            if let Some(i) = list.iter().position(|x| *x == g) {
                list.remove(i);
            } else {
                list.push(g);
            }
        }))
    };
    let hours_field = move |day: &'static str, i: usize| {
        move || rules.get().and_then(|r| r.hours.get(day).and_then(|w| w.get(i).cloned())).unwrap_or_default()
    };
    let set_hours = move |day: &'static str, on: bool| {
        edit(Box::new(move |r| {
            if on {
                r.hours.insert(day.into(), vec![if day == "weekday" { "07:00".into() } else { "08:00".into() }, if day == "weekday" { "20:00".into() } else { "21:00".into() }]);
            } else {
                r.hours.remove(day);
            }
        }))
    };
    let set_time = move |day: &'static str, i: usize, v: String| {
        edit(Box::new(move |r| {
            if let Some(w) = r.hours.get_mut(day) {
                if w.len() == 2 {
                    w[i] = v;
                }
            }
        }))
    };

    view! {
        <div class="family-panel">
            {move || rules.get().map(|r| view! {
                {kid.then(|| view! {
                    <h3>{format!("What {name} can watch without asking")}</h3>
                    <select on:change=move |ev| { let v = event_target_value(&ev); edit(Box::new(move |r| r.max_age = v.parse().ok())); }>
                        {AGES.iter().map(|(age, label)| { let a = *age; view! { <option value=a.map(|x| x.to_string()).unwrap_or_default() selected=move || rules.get().is_some_and(|r| r.max_age == a)>{*label}</option> } }).collect_view()}
                    </select>
                    <p class="hint">"Anything else needs a request you approve. Ratings from the US and Europe are put on one age scale."</p>
                    <label class="check"><input type="checkbox" prop:checked=r.allow_unrated on:change=move |ev| { let c = event_target_checked(&ev); edit(Box::new(move |r| r.allow_unrated = c)); }/>"Allow titles with no rating"</label>
                    <label class="check"><input type="checkbox" prop:checked=r.show_locked on:change=move |ev| { let c = event_target_checked(&ev); edit(Box::new(move |r| r.show_locked = c)); }/>"Show other titles locked, with a Request button (off: hide them)"</label>
                    <h3>"Never these genres"</h3>
                    <div class="chips">
                        {move || genres.get().into_iter().map(|g| { let g2 = g.clone(); let g3 = g.clone(); view! {
                            <button type="button" class="chip" class:active=move || rules.get().is_some_and(|r| r.blocked_genres.contains(&g2)) on:click=move |_| toggle_genre(g3.clone(), true)>{g}</button>
                        } }).collect_view()}
                    </div>
                    <h3>"Only these genres (none picked = any)"</h3>
                    <div class="chips">
                        {move || genres.get().into_iter().map(|g| { let g2 = g.clone(); let g3 = g.clone(); view! {
                            <button type="button" class="chip" class:active=move || rules.get().is_some_and(|r| r.allowed_genres.contains(&g2)) on:click=move |_| toggle_genre(g3.clone(), false)>{g}</button>
                        } }).collect_view()}
                    </div>
                    <h3>"Also allowed"</h3>
                    <select on:change=move |ev| { let v = event_target_value(&ev); edit(Box::new(move |r| r.inherit_from = v.parse().ok())); }>
                        <option value="" selected=move || rules.get().is_some_and(|r| r.inherit_from.is_none())>"Nothing more"</option>
                        {move || people.get().into_iter().filter(|p| p.id != user_id && p.role == Role::Kid).map(|p| { let id = p.id; view! {
                            <option value=id.to_string() selected=move || rules.get().is_some_and(|r| r.inherit_from == Some(id))>{format!("What's approved for {}", p.display_name)}</option>
                        } }).collect_view()}
                    </select>
                    <h3>"Viewing hours"</h3>
                    {[("weekday", "School days"), ("weekend", "Weekends")].into_iter().map(|(day, label)| view! {
                        <div class="row hours-row">
                            <label class="check"><input type="checkbox" prop:checked=move || rules.get().is_some_and(|r| r.hours.contains_key(day)) on:change=move |ev| set_hours(day, event_target_checked(&ev))/>{label}</label>
                            {move || rules.get().is_some_and(|r| r.hours.contains_key(day)).then(|| view! {
                                <input type="time" prop:value=hours_field(day, 0) on:change=move |ev| set_time(day, 0, event_target_value(&ev))/>
                                <span class="muted">"to"</span>
                                <input type="time" prop:value=hours_field(day, 1) on:change=move |ev| set_time(day, 1, event_target_value(&ev))/>
                            })}
                            {move || (!rules.get().is_some_and(|r| r.hours.contains_key(day))).then(|| view! { <span class="muted small">"any time"</span> })}
                        </div>
                    }).collect_view()}
                })}
                <h3>"Requests per week"</h3>
                <input type="number" min="0" max="100" placeholder="No limit" prop:value=r.weekly_requests.map(|n| n.to_string()).unwrap_or_default()
                    on:input=move |ev| { let v = event_target_value(&ev); edit(Box::new(move |r| r.weekly_requests = v.parse().ok())); }/>
                <h3>"Request limits"</h3>
                <div class="row wrap limits-row">
                    <label>"Movies"<input type="number" min="0" max="1000" placeholder="Default" prop:value=r.movie_limit.map(|n| n.to_string()).unwrap_or_default()
                        on:input=move |ev| { let v = event_target_value(&ev); edit(Box::new(move |r| r.movie_limit = v.parse().ok())); }/></label>
                    <label>"Seasons"<input type="number" min="0" max="1000" placeholder="Default" prop:value=r.season_limit.map(|n| n.to_string()).unwrap_or_default()
                        on:input=move |ev| { let v = event_target_value(&ev); edit(Box::new(move |r| r.season_limit = v.parse().ok())); }/></label>
                    <label>"Every"<input type="number" min="1" max="365" placeholder="7" prop:value=r.quota_days.map(|n| n.to_string()).unwrap_or_default()
                        on:input=move |ev| { let v = event_target_value(&ev); edit(Box::new(move |r| r.quota_days = v.parse().ok())); }/>" days"</label>
                </div>
                <p class="hint">"Empty uses the defaults in Settings › Requests."</p>
                {(role == Role::Adult).then(|| view! {
                    <label class="check"><input type="checkbox" prop:checked=r.auto_approve on:change=move |ev| { let c = event_target_checked(&ev); edit(Box::new(move |r| r.auto_approve = c)); }/>"Their requests go through without waiting for me"</label>
                    <label class="check"><input type="checkbox" prop:checked=r.can_approve on:change=move |ev| { let c = event_target_checked(&ev); edit(Box::new(move |r| r.can_approve = c)); }/>"They can approve the kids' requests too"</label>
                })}
                <div class="row end"><button class="primary" on:click=move |_| save()>"Save rules"</button></div>
            })}
            {kid.then(|| view! {
                <h3>"Approved for them"</h3>
                {move || {
                    let g = grants.get();
                    if g.is_empty() {
                        view! { <p class="muted small">"Nothing yet."</p> }.into_any()
                    } else {
                        view! { <ul class="grant-list">{g.into_iter().map(|g| { let id = g.id; view! {
                            <li>
                                <span class="grow">
                                    {g.title.clone()}
                                    {g.season.map(|s| format!(" · season {s}"))}
                                    {g.user_id.is_none().then_some(" · every kid")}
                                    {g.until.as_deref().map(|u| format!(" · until {}", crate::when(u)))}
                                </span>
                                <button class="ghost small danger" title="Take this approval back"
                                    on:click=move |_| spawn_local(async move { if api::remove_grant(id).await.is_ok() { if let Ok(g) = api::grants(user_id).await { grants.set(g) } } })>"Remove"</button>
                            </li>
                        } }).collect_view()}</ul> }.into_any()
                    }
                }}
                <h3>"What they watched"</h3>
                {move || match activity.get() {
                    None => view! { <p class="muted small">"Loading\u{2026}"</p> }.into_any(),
                    Some(a) if a.is_empty() => view! { <p class="muted small">"Nothing yet."</p> }.into_any(),
                    Some(a) => view! { <ul class="activity-list">{a.into_iter().take(50).map(|p| view! {
                        <li>
                            <span class="activity-poster">{p.poster.clone().map(|i| view! { <img src=img(&i, 100) alt="" loading="lazy"/> })}</span>
                            <span class="grow">
                                <span>{p.title.clone()}</span>
                                {p.episode.clone().map(|e| view! { <span class="muted small">{format!(" · {e}")}</span> })}
                                <div class="muted small">{crate::when(&p.started_at)}{(!p.device.is_empty()).then(|| format!(" · {}", p.device))}{format!(" · watched {} min", (p.position / 60.0).round() as i64)}</div>
                            </span>
                        </li>
                    }).collect_view()}</ul> }.into_any(),
                }}
            })}
        </div>
    }
}

/// Turn on notifications for this device (requests, answers, "ready to watch").
#[component]
pub fn NotificationsCard() -> impl IntoView {
    let ctx = ctx();
    let support = push_support();
    let on = RwSignal::new(false);
    spawn_local(async move {
        on.set(push_enabled().await.as_bool().unwrap_or(false));
    });
    let enable = move |_| {
        spawn_local(async move {
            let key = match api::push_key().await {
                Ok(k) => k,
                Err(e) => return ctx.fail(e),
            };
            match enable_push(&key).await {
                Ok(sub) => match api::push_subscribe(&with_label(&sub.as_string().unwrap_or_default())).await {
                    Ok(()) => {
                        on.set(true);
                        ctx.say("Notifications are on for this device.", true);
                    }
                    Err(e) => ctx.fail(e),
                },
                Err(e) => ctx.say(e.as_string().or_else(|| js_sys::Reflect::get(&e, &"message".into()).ok().and_then(|m| m.as_string())).unwrap_or_else(|| "Couldn't turn notifications on.".into()), false),
            }
        });
    };
    let test = move |_| {
        spawn_local(async move {
            match api::push_test().await {
                Ok(n) => ctx.say(if n > 0 { format!("Sent to {n} device(s).") } else { "No device got it: turn notifications on first.".into() }, n > 0),
                Err(e) => ctx.fail(e),
            }
        });
    };
    view! {
        <div class="card">
            <h3>"Notifications on this device"</h3>
            <p class="muted">{if ctx.is_kid() { "Get a message when a grown-up answers your request." } else { "Get requests on your phone with Approve and Deny buttons, and a message when something you asked for is ready." }}</p>
            <NotifyPrefsEditor/>
            {match support.as_str() {
                "ok" => view! {
                    <div class="row">
                        <button class="primary" on:click=enable>{move || if on.get() { "On (turn on again)" } else { "Turn on" }}</button>
                        <button class="ghost" on:click=test>"Send a test"</button>
                    </div>
                }.into_any(),
                "install" => view! { <p class="hint">"On iPhone and iPad: tap Share › Add to Home Screen, open Matinee from there, then turn notifications on here."</p> }.into_any(),
                "insecure" => view! { <p class="hint">"Notifications need the https:// address."</p> }.into_any(),
                _ => view! { <p class="hint">"This browser can't show notifications."</p> }.into_any(),
            }}
        </div>
    }
}

fn with_label(sub: &str) -> String {
    let mut v: serde_json::Value = serde_json::from_str(sub).unwrap_or_default();
    v["label"] = serde_json::json!(device_label());
    v.to_string()
}

/// Which events to be told about, and this person's devices.
#[component]
fn NotifyPrefsEditor() -> impl IntoView {
    let ctx = ctx();
    let prefs = RwSignal::new(None::<Vec<String>>);
    let devices = RwSignal::new(Vec::<PushDevice>::new());
    let load = move || {
        spawn_local(async move {
            if let Ok(p) = api::notify_prefs().await {
                prefs.set(Some(p.events));
            }
            if let Ok(d) = api::push_devices().await {
                devices.set(d);
            }
        })
    };
    load();
    let toggle = move |e: &'static str| {
        let mut list = prefs.get_untracked().unwrap_or_default();
        if let Some(i) = list.iter().position(|x| x == e) {
            list.remove(i);
        } else {
            list.push(e.to_owned());
        }
        prefs.set(Some(list.clone()));
        spawn_local(async move {
            if let Err(err) = api::save_notify_prefs(&NotifyPrefs { events: list }).await {
                ctx.fail(err);
            }
        });
    };
    let kid = ctx.is_kid();
    view! {
        {move || prefs.get().map(|p| view! {
            <details class="notify-prefs">
                <summary>"What to be told about"</summary>
                {NOTIFY_EVENTS.iter().filter(|(k, _)| !kid || !k.contains("pending") && !k.contains("failed") && *k != "issue_created").map(|(k, label)| { let on = p.contains(&k.to_string()); view! {
                    <label class="check"><input type="checkbox" prop:checked=on on:change=move |_| toggle(k)/>{*label}</label>
                } }).collect_view()}
            </details>
        })}
        {move || (!devices.get().is_empty()).then(|| view! {
            <details class="notify-prefs">
                <summary>{move || format!("Devices getting notifications ({})", devices.get().len())}</summary>
                <ul class="grant-list">
                    {move || devices.get().into_iter().map(|d| { let id = d.id; view! {
                        <li><span class="grow">{d.label.clone()}<span class="muted small">{format!("  since {}", crate::when(&d.created_at))}</span></span>
                            <button class="ghost small danger" on:click=move |_| spawn_local(async move { if api::remove_push_device(id).await.is_ok() { load() } })>"Remove"</button></li>
                    } }).collect_view()}
                </ul>
            </details>
        })}
    }
}
