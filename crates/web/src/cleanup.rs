//! System › Clean-up: what the clean-up deletes, why the rest stays, free
//! space, the recycle bin, and its settings (replaces the janitor's dashboard).

use crate::api;
use crate::sources::size_text;
use crate::system::{SettingsTab, live_hit};
use crate::{ctx, when};
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;

fn kind_word(kind: &str) -> &'static str {
    match kind {
        "movie" => "Movie",
        "sports" => "Sports",
        _ => "Episode",
    }
}

fn policy_word(policy: &str) -> &'static str {
    match policy {
        "emergency" => "Low space",
        "league" => "Delete after",
        _ => "Watched",
    }
}

#[component]
pub(crate) fn CleanupTab() -> impl IntoView {
    let ctx = ctx();
    let status = RwSignal::new(None::<CleanupStatus>);
    let filter = RwSignal::new(String::new());
    let only_kept = RwSignal::new(false);
    let load = move || {
        spawn_local(async move {
            match api::cleanup().await {
                Ok(s) => status.set(Some(s)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    let hits = live_hit(ctx, &["cleanup.", "task."]);
    Effect::new(move |_| {
        hits.get();
        load();
    });
    let run = move |_| {
        spawn_local(async move {
            match api::cleanup_run().await {
                Ok(m) => {
                    ctx.say(if m == "Started" { "Clean-up started; this page updates when it's done." } else { "It's already running." }, true);
                    set_timeout(load, std::time::Duration::from_secs(2));
                }
                Err(e) => ctx.fail(e),
            }
        })
    };
    let import = move |_| {
        spawn_local(async move {
            match api::cleanup_import_legacy().await {
                Ok(m) => {
                    ctx.say(&m, true);
                    load();
                }
                Err(e) => ctx.fail(e),
            }
        })
    };
    let restore = move |id: i64| {
        spawn_local(async move {
            match api::recycle_restore(id).await {
                Ok(p) => {
                    ctx.say(&format!("Put back {p}"), true);
                    load();
                }
                Err(e) => ctx.fail(e),
            }
        })
    };
    let purge = move |id: i64| {
        spawn_local(async move {
            match api::recycle_purge(id).await {
                Ok(()) => load(),
                Err(e) => ctx.fail(e),
            }
        })
    };
    view! {
        {move || status.get().map(|st| {
            let r = st.report.clone().unwrap_or_default();
            let pct = |free: i64| if r.total_bytes > 0 { free as f64 * 100.0 / r.total_bytes as f64 } else { 0.0 };
            let used = 100.0 - pct(r.free_bytes);
            let below = r.total_bytes > 0 && pct(r.free_bytes) < r.min_free_percent as f64;
            let reclaim: i64 = r.queue.iter().map(|q| q.size).sum();
            view! {
                <div class="grid">
                    <div class="card" title="Free space on the media drive, and the floor the clean-up keeps">
                        <h3>"Free space"</h3>
                        {if r.total_bytes > 0 {
                            view! {
                                <div class="meter"><div class="meter-fill" class:high=below style=format!("width:{used:.1}%")></div></div>
                                <p class="muted small">{format!("{} free of {} ({:.0}%). Floor: {}%.", size_text(r.free_bytes.max(0) as u64), size_text(r.total_bytes as u64), pct(r.free_bytes), r.min_free_percent)}</p>
                                {(r.queue.len() > 0).then(|| view! { <p class="muted small">{format!("After the queue: about {:.0}% free.", pct(r.free_after))}</p> })}
                                {r.short.then(|| view! { <p class="bad small">"Below the floor, and nothing else is allowed to go. Free some space by hand, or allow unwatched episodes to go."</p> })}
                            }.into_any()
                        } else {
                            view! { <p class="muted small">"Not measured yet."</p> }.into_any()
                        }}
                    </div>
                    <div class="card">
                        <h3>"Last pass"
                            {if r.dry_run {
                                view! { <span class="pill" title="Nothing is deleted. Turn off Practice run below to delete for real.">"Practice run"</span> }.into_any()
                            } else {
                                view! { <span class="pill" title="Files in the queue are deleted for real">"Deleting for real"</span> }.into_any()
                            }}
                        </h3>
                        {match (&r.finished_at, &r.error) {
                            (None, _) => view! { <p class="muted small">{if st.running { "Running now…" } else { "Hasn't run yet." }}</p> }.into_any(),
                            (Some(at), Some(e)) => view! { <p class="bad small">{format!("{}: stopped without deleting anything. {e}", when(at))}</p> }.into_any(),
                            (Some(at), None) => view! {
                                <p class="muted small">{if r.dry_run {
                                    format!("{}: {} file{} would go ({}).", when(at), r.queue.len(), if r.queue.len() == 1 { "" } else { "s" }, size_text(reclaim.max(0) as u64))
                                } else {
                                    format!("{}: deleted {} file{} ({}), removed {} download{}.", when(at), r.deleted, if r.deleted == 1 { "" } else { "s" }, size_text(r.freed.max(0) as u64), r.torrents_removed, if r.torrents_removed == 1 { "" } else { "s" })
                                }}</p>
                            }.into_any(),
                        }}
                        <div class="row wrap">
                            <button class="primary" disabled=st.running title="Check now instead of waiting for the next hourly pass" on:click=run>{if st.running { "Running…" } else { "Run now" }}</button>
                            <button class="ghost" title="Read again which download each old file came from (Sonarr, Radarr, Sportarr, RDTClient), and their keep tags" on:click=import>"Read the old apps again"</button>
                        </div>
                    </div>
                </div>

                <div class="card">
                    <h3>"Going next" <span class="badge">{r.queue.len()}</span></h3>
                    {if r.queue.is_empty() {
                        view! { <p class="muted small">"Nothing to delete right now."</p> }.into_any()
                    } else {
                        view! {
                            <ul class="list">
                                {r.queue.iter().map(|q| view! {
                                    <li>
                                        <div class="grow">
                                            <div><a href=format!("/title/{}", q.title_id)>{q.title.clone()}</a>" "<span class="muted">{q.label.clone()}</span></div>
                                            <div class="muted small" title=q.path.clone()>{format!("{} · {} · {}", kind_word(&q.kind), q.reason, size_text(q.size.max(0) as u64))}</div>
                                        </div>
                                        <span class="pill state">{policy_word(&q.policy)}</span>
                                    </li>
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                </div>

                <div class="card">
                    <h3 title="Every file the clean-up looked at, and what keeps it">"Why isn't this deleted?"</h3>
                    <div class="row wrap">
                        <input class="grow" placeholder="Find a title" prop:value=move || filter.get() on:input=move |ev| filter.set(event_target_value(&ev))/>
                        <label class="check-label" title="Only files that stay"><input type="checkbox" prop:checked=move || only_kept.get() on:change=move |ev| only_kept.set(event_target_checked(&ev))/>" Only what stays"</label>
                    </div>
                    {
                        let files = r.files.clone();
                        move || {
                            let q = filter.get().to_lowercase();
                            let kept = only_kept.get();
                            let shown: Vec<CleanupFile> = files.iter().filter(|f| (q.is_empty() || f.title.to_lowercase().contains(&q)) && (!kept || !f.eligible)).take(200).cloned().collect();
                            let more = files.iter().filter(|f| (q.is_empty() || f.title.to_lowercase().contains(&q)) && (!kept || !f.eligible)).count().saturating_sub(shown.len());
                            view! {
                                <ul class="list">
                                    {shown.into_iter().map(|f| view! {
                                        <li>
                                            <span class=if f.eligible { "dot ok" } else { "dot" }></span>
                                            <div class="grow">
                                                <div><a href=format!("/title/{}", f.title_id)>{f.title.clone()}</a>" "<span class="muted">{f.label.clone()}</span></div>
                                                <div class="muted small" title=f.path.clone()>
                                                    {if f.eligible { "Goes in the next clean-up".to_owned() } else { f.reasons.join(" · ") }}
                                                </div>
                                                <div class="muted small">{format!("{}{} · {}{}",
                                                    if f.watched { "Watched" } else { "Not watched" },
                                                    f.last_played.as_deref().map(|l| format!(" {}", when(l))).unwrap_or_default(),
                                                    size_text(f.size.max(0) as u64),
                                                    f.emergency_rank.map(|n| format!(" · #{n} if space runs low")).unwrap_or_default())}</div>
                                            </div>
                                        </li>
                                    }).collect_view()}
                                </ul>
                                {(more > 0).then(|| view! { <p class="muted small">{format!("{more} more; type a title to narrow it down.")}</p> })}
                            }
                        }
                    }
                </div>

                <div class="card">
                    <h3 title="Deleted and replaced files wait here until they're emptied, so they can be put back">"Recycle bin" <span class="badge">{st.recycle.len()}</span></h3>
                    {if st.recycle.is_empty() {
                        view! { <p class="muted small">"Empty. Set a recycle bin folder below to keep deleted files for a while before they're gone."</p> }.into_any()
                    } else {
                        view! {
                            <ul class="list">
                                {st.recycle.iter().map(|b| {
                                    let id = b.id;
                                    view! {
                                        <li>
                                            <div class="grow">
                                                <div title=b.path.clone()>{if b.title.is_empty() { b.path.rsplit('/').next().unwrap_or_default().to_owned() } else { b.title.clone() }}</div>
                                                <div class="muted small">{format!("{} · {} · deleted {} · emptied {}", b.reason, size_text(b.size.max(0) as u64), when(&b.deleted_at), when(&b.purge_at))}</div>
                                            </div>
                                            <button class="ghost" title="Move it back where it was" on:click=move |_| restore(id)>"Put back"</button>
                                            <button class="ghost" title="Delete it now, for good" on:click=move |_| purge(id)>"Delete now"</button>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                </div>

                <div class="card">
                    <h3>"Recent clean-up"</h3>
                    {if st.actions.is_empty() {
                        view! { <p class="muted small">"Nothing deleted yet."</p> }.into_any()
                    } else {
                        view! {
                            <ul class="list history">
                                {st.actions.iter().map(|a| view! {
                                    <li><div class="grow"><div>{a.message.clone()}</div><div class="muted small">{when(&a.at)}</div></div></li>
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                </div>
            }
        })}
        <SettingsTab only=Some("Clean-up")/>
    }
}
