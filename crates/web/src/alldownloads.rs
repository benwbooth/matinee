//! The "All" downloads tab: qBittorrent and Premiumize in one list, adding
//! with a route (auto: cached on Premiumize → Premiumize, else qBittorrent),
//! the speed control and the free-space guard.

use crate::api::ApiError;
use crate::ctx;
use crate::torrents::format::{bytes, duration, percent, speed};
use crate::torrents::store::sleep;
use gloo_net::http::Request;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};

async fn get(url: &str) -> Result<Value, ApiError> {
    let r = Request::get(url).send().await.map_err(|e| ApiError::Message(e.to_string()))?;
    if r.status() == 401 {
        return Err(ApiError::Unauthorized);
    }
    if !r.ok() {
        return Err(ApiError::Message(r.text().await.unwrap_or_default()));
    }
    r.json().await.map_err(|e| ApiError::Message(e.to_string()))
}

async fn post(url: &str, body: &Value) -> Result<Value, ApiError> {
    let r = Request::post(url).json(body).map_err(|e| ApiError::Message(e.to_string()))?.send().await.map_err(|e| ApiError::Message(e.to_string()))?;
    if r.status() == 401 {
        return Err(ApiError::Unauthorized);
    }
    if !r.ok() {
        return Err(ApiError::Message(r.text().await.unwrap_or_default()));
    }
    Ok(r.json().await.unwrap_or(Value::Null))
}

fn sv(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}
fn fv(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Open the browser's magnet links with Matinee (needs HTTPS or localhost).
pub fn register_magnet_handler() -> bool {
    let Some(w) = web_sys::window() else { return false };
    let origin = w.location().origin().unwrap_or_default();
    w.navigator().register_protocol_handler("magnet", &format!("{origin}/add?link=%s"), "Matinee").is_ok()
}

#[component]
pub fn AllDownloads(#[prop(optional)] prefill: String) -> impl IntoView {
    let prefill = (!prefill.is_empty()).then_some(prefill);
    let ctx = ctx();
    let listing = RwSignal::new(Value::Null);
    let account = RwSignal::new(Value::Null);
    let filter = RwSignal::new("all".to_owned());
    let adding = RwSignal::new(prefill.is_some());
    let links = RwSignal::new(prefill.unwrap_or_default());
    let route = RwSignal::new("auto".to_owned());
    let category = RwSignal::new(String::new());
    let cloud_only = RwSignal::new(false);
    let results = RwSignal::new(Vec::<Value>::new());
    // Matinee's own torrents only (the same switch as the Torrents tab, on by default).
    let mine_only = RwSignal::new(crate::torrents::mine_only_saved());
    let mine = RwSignal::new(None);
    let alive = StoredValue::new(true);
    on_cleanup(move || alive.set_value(false));
    let load = move || async move {
        match get("/api/downloads").await {
            Ok(v) => listing.set(v),
            Err(e) => ctx.fail(e),
        }
    };
    spawn_local(async move {
        if let Ok(a) = get("/api/downloads/debrid/account").await { account.set(a); }
        let mut n = 0;
        while alive.get_value() {
            // Matinee's torrents, asked again each minute (new grabs).
            if n % 30 == 0 { if let Some(m) = crate::torrents::fetch_mine().await { mine.set(Some(m)); } }
            n += 1;
            load().await;
            sleep(2000).await;
        }
    });
    let set_mode = move |mode: &'static str| spawn_local(async move {
        match post("/api/downloads/speed", &json!({ "mode": mode })).await { Ok(_) => load().await, Err(e) => ctx.fail(e) }
    });
    let debrid = move |id: String, action: &'static str, files: bool| spawn_local(async move {
        let n = id.trim_start_matches("pm:").to_owned();
        let url = format!("/api/downloads/debrid/{n}/{action}{}", if files { "?files=true" } else { "" });
        match post(&url, &json!({})).await { Ok(_) => load().await, Err(e) => ctx.fail(e) }
    });
    let submit = move |_| {
        let body = json!({
            "links": links.get_untracked().lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>(),
            "route": route.get_untracked(), "category": category.get_untracked(), "cloud_only": cloud_only.get_untracked(),
        });
        spawn_local(async move {
            match post("/api/downloads/add", &body).await {
                Ok(Value::Array(r)) => {
                    let all_ok = r.iter().all(|x| x.get("ok").and_then(Value::as_bool).unwrap_or(false));
                    results.set(r);
                    if all_ok { links.set(String::new()); adding.set(false); ctx.say("Added.", true); }
                    load().await;
                }
                Ok(_) => {}
                Err(e) => ctx.fail(e),
            }
        });
    };
    let items = move || {
        let f = filter.get();
        listing.with(|l| l.get("items").and_then(Value::as_array).cloned().unwrap_or_default())
            .into_iter()
            .filter(|i| {
                if sv(i, "source") != "qbittorrent" || !mine_only.get() {
                    return true;
                }
                // Not known yet: show everything rather than an empty list.
                mine.with(|m| m.as_ref().is_none_or(|m| crate::torrents::is_mine(m, sv(i, "id").trim_start_matches("qbit:"), &sv(i, "category"))))
            })
            .filter(|i| match f.as_str() {
                "active" => matches!(sv(i, "class").as_str(), "dl" | "cloud" | "stalled" | "checking"),
                "done" => matches!(sv(i, "class").as_str(), "done" | "up"),
                "failed" => sv(i, "class") == "error",
                "premiumize" => sv(i, "source") == "premiumize",
                "qbittorrent" => sv(i, "source") == "qbittorrent",
                _ => true,
            })
            .collect::<Vec<_>>()
    };
    let mode = move || listing.with(|l| l.get("speed").map(|s| sv(s, "mode")).unwrap_or_else(|| "auto".into()));
    view! {
        <div class="padded all-downloads">
            {move || listing.with(|l| l.get("guard").and_then(Value::as_str).map(str::to_owned)).map(|g| view! { <div class="banner bad">{g}</div> })}
            <div class="row wrap">
                <button class="primary" on:click=move |_| adding.update(|a| *a = !*a)>"Add"</button>
                <div class="segmented" title="Download speed">
                    {[("auto", "Follow windows"), ("full", "Full speed"), ("slow", "Slow")].into_iter().map(|(m, l)| view! {
                        <button class:selected=move || mode() == m on:click=move |_| set_mode(m)>{l}</button>
                    }).collect_view()}
                </div>
                <span class="muted small">{move || listing.with(|l| l.get("speed").map(|s| format!("Now: {} · {}", sv(s, "effective"), sv(s, "reason")))).unwrap_or_default()}</span>
                <span class="grow"></span>
                <label class="mine-switch" title="On: only the torrents Matinee grabbed, streams and its media categories. Off: everything in qBittorrent.">
                    <input type="checkbox" prop:checked=move || mine_only.get() on:change=move |ev| { let on = event_target_checked(&ev); mine_only.set(on); crate::torrents::save_mine_only(on); }/>
                    <span>"Matinee's torrents only"</span>
                </label>
                <button class="ghost" title="Make this browser open magnet links in Matinee" on:click=move |_| {
                    if register_magnet_handler() { ctx.say("This browser will ask to open magnet links with Matinee.", true); } else { ctx.say("This browser won't let Matinee handle magnet links.", false); }
                }>"Open magnet links here"</button>
            </div>
            {move || adding.get().then(|| view! {
                <div class="card add-card">
                    <label>"Magnet links or URLs (one per line)"
                        <textarea rows="3" prop:value=move || links.get() on:input=move |ev| links.set(event_target_value(&ev))></textarea>
                    </label>
                    <div class="grid2">
                        <label>"Send to"
                            <select on:change=move |ev| route.set(event_target_value(&ev))>
                                <option value="auto">"Automatic: Premiumize if it has it cached, else qBittorrent"</option>
                                <option value="premiumize">"Premiumize"</option>
                                <option value="qbittorrent">"qBittorrent"</option>
                            </select>
                        </label>
                        <label>"Category"<input placeholder="tv, movies…" prop:value=move || category.get() on:input=move |ev| category.set(event_target_value(&ev))/></label>
                    </div>
                    <label class="check"><input type="checkbox" prop:checked=move || cloud_only.get() on:change=move |ev| cloud_only.set(event_target_checked(&ev))/>"Premiumize only: keep it in the cloud for streaming, don't download"</label>
                    {move || results.get().into_iter().map(|r| view! {
                        <p class=if r.get("ok").and_then(Value::as_bool).unwrap_or(false) { "small" } else { "small error" }>{format!("{} → {}: {}", sv(&r, "link").chars().take(60).collect::<String>(), sv(&r, "route"), sv(&r, "message"))}</p>
                    }).collect_view()}
                    <div class="row dialog-buttons">
                        <button class="ghost" on:click=move |_| adding.set(false)>"Cancel"</button>
                        <button class="primary" on:click=submit>"Add"</button>
                    </div>
                </div>
            })}
            {move || {
                let a = account.get();
                (a.get("configured").and_then(Value::as_bool) == Some(true)).then(|| {
                    let text = if let Some(e) = a.get("error").and_then(Value::as_str) { format!("Premiumize: {e}") } else {
                        let days = a.get("premium_until").and_then(Value::as_f64).map(|t| (t - js_sys::Date::now() / 1000.0) / 86400.0).unwrap_or(0.0);
                        format!("Premiumize: premium for {days:.0} more days · {:.0}% fair use · {} in the cloud", fv(&a, "limit_used") * 100.0, bytes(fv(&a, "space_used")))
                    };
                    view! { <p class="muted small">{text}</p> }
                })
            }}
            <div class="tabs">
                {[("all", "All"), ("active", "Active"), ("done", "Done"), ("failed", "Failed"), ("qbittorrent", "qBittorrent"), ("premiumize", "Premiumize")].into_iter().map(|(v, l)| view! {
                    <button class:active=move || filter.get() == v on:click=move |_| filter.set(v.into())>{l}</button>
                }).collect_view()}
            </div>
            <div class="card">
                <ul class="list dl-list">
                    {move || {
                        let list = items();
                        if list.is_empty() { return view! { <li class="muted">"Nothing here."</li> }.into_any(); }
                        list.into_iter().map(|i| {
                            let id = sv(&i, "id");
                            let pm = sv(&i, "source") == "premiumize";
                            let class = sv(&i, "class");
                            let p = fv(&i, "progress");
                            let eta = i.get("eta").and_then(Value::as_i64);
                            let (a, b, c, d, e) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
                            view! {
                                <li class="dl-item">
                                    <span class=format!("source-badge {}", sv(&i, "source"))>{if pm { "PM" } else { "qB" }}</span>
                                    <div class="grow">
                                        <div class="ellipsis" title=sv(&i, "path")>{sv(&i, "name")}</div>
                                        <div class=format!("bar small {class}")><div class="fill" style=format!("width: {:.1}%", p * 100.0)></div></div>
                                        <div class="muted small">
                                            <span class=format!("pill state {class}")>{sv(&i, "state")}</span>
                                            {format!(" {} of {}", percent(p), bytes(fv(&i, "size")))}
                                            {(fv(&i, "speed") > 0.0).then(|| format!(" · ↓ {}", speed(fv(&i, "speed"))))}
                                            {eta.map(|t| format!(" · {}", duration(t)))}
                                            {(!sv(&i, "category").is_empty()).then(|| format!(" · {}", sv(&i, "category")))}
                                        </div>
                                        {i.get("error").and_then(Value::as_str).map(|e| view! { <div class="small error">{e.to_owned()}</div> })}
                                        // Where it is on the drive: the full path, to copy.
                                        {(!sv(&i, "path").is_empty()).then(|| { let path = sv(&i, "path"); let copy = path.clone(); view! {
                                            <div class="dl-path">
                                                <code title="Where it is on the server's drive">{path}</code>
                                                <button class="ghost mini" title="Copy the full path" on:click=move |_| {
                                                    if let Some(w) = web_sys::window() { let _ = w.navigator().clipboard().write_text(&copy); }
                                                    ctx.say("Path copied", true);
                                                }>"Copy path"</button>
                                            </div>
                                        } })}
                                    </div>
                                    {pm.then(|| view! {
                                        <span class="nowrap">
                                            {(class == "dl").then(|| view! { <button class="ghost mini" title="Pause" on:click=move |_| debrid(a.clone(), "pause", false)>"⏸"</button> })}
                                            {(class == "stopped").then(|| view! { <button class="ghost mini" title="Resume" on:click=move |_| debrid(b.clone(), "resume", false)>"▶"</button> })}
                                            {(class == "error").then(|| view! { <button class="ghost mini" title="Try again" on:click=move |_| debrid(c.clone(), "retry", false)>"↻"</button> })}
                                            {(class == "up").then(|| view! { <button class="ghost mini" title="Download it to the drive" on:click=move |_| debrid(d.clone(), "download", false)>"⤓"</button> })}
                                            <button class="ghost mini danger" title="Remove" on:click=move |_| {
                                                let files = crate::torrents::confirm("Also delete the downloaded files? (OK = delete files, Cancel = keep them)");
                                                debrid(e.clone(), "delete", files);
                                            }>"×"</button>
                                        </span>
                                    })}
                                </li>
                            }
                        }).collect_view().into_any()
                    }}
                </ul>
            </div>
        </div>
    }
}
