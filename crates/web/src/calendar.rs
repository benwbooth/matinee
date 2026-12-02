//! The Calendar page: episodes, movie releases and sports events, as a list
//! by day (phones) or a month grid, plus the private feed for calendar apps.

use crate::api;
use crate::{ctx, when};
use chrono::{Datelike, Duration, Local, NaiveDate};
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;

fn local_day(e: &CalendarEvent) -> NaiveDate {
    if e.all_day {
        return NaiveDate::parse_from_str(&e.start, "%Y-%m-%d").unwrap_or_default();
    }
    chrono::DateTime::parse_from_rfc3339(&e.start).map(|t| t.with_timezone(&Local).date_naive()).unwrap_or_default()
}

fn local_time(e: &CalendarEvent) -> String {
    if e.all_day {
        return String::new();
    }
    chrono::DateTime::parse_from_rfc3339(&e.start).map(|t| t.with_timezone(&Local).format("%-I:%M %p").to_string()).unwrap_or_default()
}

fn status_word(s: &str) -> &'static str {
    match s {
        "downloaded" => "On the drive",
        "missing" => "Not downloaded",
        "airing" => "On now",
        "unmonitored" => "Not monitored",
        _ => "Coming up",
    }
}

#[component]
pub fn Calendar() -> impl IntoView {
    let ctx = ctx();
    let today = Local::now().date_naive();
    let month_view = RwSignal::new(!ctx.mobile());
    // The first day shown (agenda) or any day in the month shown (grid).
    let anchor = RwSignal::new(today);
    let unmonitored = RwSignal::new(false);
    let kinds = RwSignal::new(vec!["episode", "sports", "movie"]);
    let events = RwSignal::new(None::<Vec<CalendarEvent>>);
    let range = move || {
        let a = anchor.get();
        if month_view.get() {
            let first = a.with_day(1).unwrap_or(a);
            let start = first - Duration::days(first.weekday().num_days_from_sunday() as i64);
            (start, start + Duration::days(42))
        } else {
            (a - Duration::days(1), a + Duration::days(30))
        }
    };
    Effect::new(move |_| {
        let (s, e) = range();
        let un = unmonitored.get();
        spawn_local(async move {
            match api::calendar(&s.format("%Y-%m-%d").to_string(), &e.format("%Y-%m-%d").to_string(), un).await {
                Ok(list) => events.set(Some(list)),
                Err(e) => ctx.fail(e),
            }
        });
    });
    let shown = move || {
        let k = kinds.get();
        events.get().unwrap_or_default().into_iter().filter(|e| k.contains(&match e.kind.as_str() { "episode" => "episode", "sports" => "sports", _ => "movie" })).collect::<Vec<_>>()
    };
    let step = move |dir: i64| {
        anchor.update(|a| {
            *a = if month_view.get_untracked() {
                let m = a.with_day(1).unwrap_or(*a);
                if dir > 0 { (m + Duration::days(32)).with_day(1).unwrap_or(m) } else { (m - Duration::days(1)).with_day(1).unwrap_or(m) }
            } else {
                *a + Duration::days(30 * dir)
            }
        })
    };
    let toggle_kind = move |k: &'static str| kinds.update(|v| if v.contains(&k) { v.retain(|x| *x != k) } else { v.push(k) });
    view! {
        <div class="title-row">
            <h1>"Calendar"</h1>
            <div class="segmented" role="tablist">
                <button class:selected=move || !month_view.get() title="Day by day" on:click=move |_| month_view.set(false)>"List"</button>
                <button class:selected=move || month_view.get() title="A month at a glance" on:click=move |_| month_view.set(true)>"Month"</button>
            </div>
        </div>
        <div class="row wrap cal-bar">
            <button class="ghost" aria-label="Earlier" on:click=move |_| step(-1)>"\u{2039}"</button>
            <button class="ghost" on:click=move |_| anchor.set(today)>"Today"</button>
            <button class="ghost" aria-label="Later" on:click=move |_| step(1)>"\u{203a}"</button>
            <strong>{move || if month_view.get() { anchor.get().format("%B %Y").to_string() } else { format!("From {}", anchor.get().format("%b %-d")) }}</strong>
            <span class="grow"></span>
            <div class="chips">
                {[("episode", "Shows"), ("movie", "Movies"), ("sports", "Sports")].into_iter().map(|(k, l)| view! {
                    <button class="chip" class:active=move || kinds.get().contains(&k) on:click=move |_| toggle_kind(k)>{l}</button>
                }).collect_view()}
                <button class="chip" class:active=move || unmonitored.get() title="Also show what Matinee isn't downloading" on:click=move |_| unmonitored.update(|u| *u = !*u)>"Unmonitored"</button>
            </div>
        </div>
        {move || if month_view.get() {
            let (start, _) = range();
            let month = anchor.get().month();
            let list = shown();
            view! {
                <div class="cal-grid">
                    {["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].into_iter().map(|d| view! { <div class="cal-head muted small">{d}</div> }).collect_view()}
                    {(0..42).map(|i| {
                        let day = start + Duration::days(i);
                        let items: Vec<CalendarEvent> = list.iter().filter(|e| local_day(e) == day).cloned().collect();
                        view! {
                            <div class="cal-day" class:other=day.month() != month class:today=day == today>
                                <div class="cal-num small">{day.day()}</div>
                                {items.into_iter().map(|e| view! {
                                    <a class=format!("cal-ev {}", e.status) href=format!("#title/{}", e.title_id) title=format!("{} · {} · {}", e.title, e.subtitle, status_word(&e.status))>
                                        {e.live.then(|| view! { <span class="live-dot"></span> })}
                                        <span class="ellipsis">{e.title.clone()}</span>
                                    </a>
                                }).collect_view()}
                            </div>
                        }
                    }).collect_view()}
                </div>
            }.into_any()
        } else {
            let list = shown();
            if events.get().is_none() {
                return view! { <p class="muted">"Loading\u{2026}"</p> }.into_any();
            }
            if list.is_empty() {
                return view! { <p class="muted">"Nothing in the next month."</p> }.into_any();
            }
            let mut days: Vec<(NaiveDate, Vec<CalendarEvent>)> = Vec::new();
            for e in list {
                let d = local_day(&e);
                match days.last_mut() {
                    Some((last, v)) if *last == d => v.push(e),
                    _ => days.push((d, vec![e])),
                }
            }
            view! {
                <div class="cal-agenda">
                    {days.into_iter().map(|(d, list)| view! {
                        <div class="cal-agenda-day">
                            <h3 class:today=d == today>{if d == today { "Today".to_owned() } else if d == today + Duration::days(1) { "Tomorrow".to_owned() } else { d.format("%A, %B %-d").to_string() }}</h3>
                            <ul class="list">
                                {list.into_iter().map(|e| view! {
                                    <li class=format!("cal-row {}", e.status)>
                                        {e.poster.clone().map(|p| view! { <img class="mini-poster" src=crate::library::img(&p, 92) alt="" loading="lazy"/> })}
                                        <div class="grow min0">
                                            <a class="strong ellipsis" href=format!("#title/{}", e.title_id)>{e.title.clone()}</a>
                                            <div class="small ellipsis">{e.subtitle.clone()}</div>
                                            <div class="muted small">{format!("{}{}", local_time(&e), if e.all_day { status_word(&e.status).to_owned() } else { format!(" · {}", status_word(&e.status)) })}</div>
                                        </div>
                                        {e.live.then(|| view! { <span class="pill live">"Live now"</span> })}
                                    </li>
                                }).collect_view()}
                            </ul>
                        </div>
                    }).collect_view()}
                </div>
            }.into_any()
        }}
        <FeedCard/>
    }
}

/// The private calendar feed (iCal for phones and Almanac, JSON for Hearth).
#[component]
fn FeedCard() -> impl IntoView {
    let ctx = ctx();
    let feed = RwSignal::new(None::<CalendarFeed>);
    spawn_local(async move {
        if let Ok(f) = api::calendar_feed().await {
            feed.set(Some(f));
        }
    });
    let make = move |_| {
        spawn_local(async move {
            match api::calendar_feed_new().await {
                Ok(f) => feed.set(Some(f)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    let stop = move |_| {
        spawn_local(async move {
            match api::calendar_feed_delete().await {
                Ok(()) => feed.set(Some(CalendarFeed::default())),
                Err(e) => ctx.fail(e),
            }
        })
    };
    view! {
        <div class="card">
            <h3 title="Subscribe from your phone, Almanac or any calendar app">"Calendar feed"</h3>
            {move || feed.get().map(|f| match (f.exists, f.ics.clone()) {
                (_, Some(ics)) => {
                    let webcal = ics.replacen("https://", "webcal://", 1).replacen("http://", "webcal://", 1);
                    view! {
                        <p class="muted small">"Your private address. Keep it to yourself: anyone with it can see your calendar. It's only shown now; make a new one if you lose it."</p>
                        <label>"iCal (phones, Almanac, Google Calendar)"<input readonly prop:value=ics.clone() on:focus=move |ev| { let _ = event_target::<web_sys::HtmlInputElement>(&ev).select(); }/></label>
                        <label>"JSON (Hearth widget)"<input readonly prop:value=f.json.clone().unwrap_or_default() on:focus=move |ev| { let _ = event_target::<web_sys::HtmlInputElement>(&ev).select(); }/></label>
                        <div class="row wrap"><a class="button primary" href=webcal>"Subscribe on this device"</a></div>
                    }.into_any()
                }
                (true, None) => view! {
                    <p class="muted small">{format!("You have a feed address{}. Make a new one to see it again (the old one stops working).", f.last_used.as_deref().map(|l| format!(", last read {}", when(l))).unwrap_or_default())}</p>
                    <div class="row wrap">
                        <button class="ghost" on:click=make>"Make a new address"</button>
                        <button class="ghost" title="The address stops working" on:click=stop>"Turn off the feed"</button>
                    </div>
                }.into_any(),
                (false, None) => view! {
                    <p class="muted small">"Get a private address to see this calendar in your phone's calendar, Almanac or Hearth."</p>
                    <button class="primary" on:click=make>"Make my feed address"</button>
                }.into_any(),
            })}
        </div>
    }
}
