//! System › Indexers: the sites Matinee searches (Prowlarr's definitions,
//! run by Matinee itself). Add, edit, test, turn on/off, import from Jackett.

use crate::api;
use crate::ctx;
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;

#[component]
pub fn IndexersTab() -> impl IntoView {
    let ctx = ctx();
    let list = RwSignal::new(None::<Vec<IndexerInfo>>);
    let catalog = RwSignal::new(None::<Vec<DefinitionInfo>>);
    let editing = RwSignal::new(None::<(Option<i64>, DefinitionInfo, IndexerSave)>);
    let adding = RwSignal::new(false);
    let testing = RwSignal::new(None::<i64>);
    let load = move || {
        spawn_local(async move {
            match api::indexers().await {
                Ok(l) => list.set(Some(l)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    load();
    let need_catalog = move || {
        if catalog.get_untracked().is_none() {
            spawn_local(async move {
                match api::indexer_catalog().await {
                    Ok(c) => catalog.set(Some(c)),
                    Err(e) => ctx.fail(e),
                }
            });
        }
    };
    let say = move |r: api::ApiResult<String>| match r {
        Ok(m) => ctx.say(m, true),
        Err(e) => ctx.fail(e),
    };
    let toggle = move |i: IndexerInfo| {
        let save = IndexerSave { definition: i.definition.clone(), name: i.name.clone(), enabled: !i.enabled, priority: i.priority, settings: Vec::new() };
        spawn_local(async move {
            if let Err(e) = api::save_indexer(Some(i.id), &save).await {
                ctx.fail(e);
            }
            load();
        });
    };
    let edit = move |i: IndexerInfo| {
        need_catalog();
        spawn_local(async move {
            let cat = match catalog.get_untracked() {
                Some(c) => c,
                None => match api::indexer_catalog().await {
                    Ok(c) => {
                        catalog.set(Some(c.clone()));
                        c
                    }
                    Err(e) => return ctx.fail(e),
                },
            };
            if let Some(def) = cat.into_iter().find(|d| d.id == i.definition) {
                editing.set(Some((Some(i.id), def, IndexerSave { definition: i.definition, name: i.name, enabled: i.enabled, priority: i.priority, settings: i.settings })));
            } else {
                ctx.say("This indexer's definition is gone from Prowlarr's list.", false);
            }
        });
    };

    view! {
        <div class="section-head">
            <p class="muted grow">"The sites Matinee searches for releases. Matinee runs Prowlarr's definition files itself (updated daily), always through the VPN."</p>
            <div class="row wrap">
                <button class="primary" on:click=move |_| { need_catalog(); adding.set(true); }>"Add indexer"</button>
                <button class="ghost" title="Bring across the indexers set up in Jackett, with their settings"
                    on:click=move |_| spawn_local(async move { say(api::import_indexers("jackett").await); load(); })>"Import from Jackett"</button>
                <button class="ghost" title="Bring across the indexers set up in Prowlarr, with their settings"
                    on:click=move |_| spawn_local(async move { say(api::import_indexers("prowlarr").await); load(); })>"Import from Prowlarr"</button>
                <button class="ghost" title="Download the newest definition files now"
                    on:click=move |_| spawn_local(async move { say(api::sync_definitions().await); })>"Update definitions"</button>
            </div>
        </div>
        {move || list.get().map(|l| if l.is_empty() {
            view! { <p class="muted">"No indexers yet. Add one, or import Jackett's."</p> }.into_any()
        } else {
            view! {
                <ul class="indexer-list">
                    {l.into_iter().map(|i| {
                        let (i1, i2, i3) = (i.clone(), i.clone(), i.clone());
                        let id = i.id;
                        let state = if i.missing { ("bad", "Definition gone") } else if !i.enabled { ("off", "Off") } else if i.disabled_until.is_some() { ("warn", "Resting after failures") } else if i.last_error.is_some() { ("warn", "Last search failed") } else if i.last_ok.is_some() { ("ok", "Working") } else { ("off", "Not used yet") };
                        view! {
                            <li class="indexer card">
                                <span class=format!("dot {}", state.0) title=state.1></span>
                                <div class="grow">
                                    <div class="indexer-name">{i.name.clone()}<span class="muted small">{format!("  {}", state.1)}</span></div>
                                    <div class="muted small ellipsis">{i.site.clone()}</div>
                                    {i.last_error.clone().map(|e| view! { <div class="error small">{e}</div> })}
                                </div>
                                <div class="row">
                                    <label class="switch" title=if i.enabled { "On: searched for releases" } else { "Off: not searched" }>
                                        <input type="checkbox" prop:checked=i.enabled on:change=move |_| toggle(i1.clone())/>
                                        <span></span>
                                    </label>
                                    <button class="ghost" disabled=move || testing.get() == Some(id) title="Run a test search now"
                                        on:click=move |_| { testing.set(Some(id)); spawn_local(async move { say(api::test_indexer(id).await); testing.set(None); load(); }); }>
                                        {move || if testing.get() == Some(id) { "Testing\u{2026}" } else { "Test" }}
                                    </button>
                                    <button class="ghost" title="Settings" on:click=move |_| edit(i2.clone())>"Edit"</button>
                                    <button class="ghost danger" title="Remove this indexer"
                                        on:click=move |_| {
                                            let i = i3.clone();
                                            if web_sys::window().and_then(|w| w.confirm_with_message(&format!("Remove {}?", i.name)).ok()).unwrap_or(false) {
                                                spawn_local(async move { if let Err(e) = api::delete_indexer(i.id).await { ctx.fail(e) } load(); });
                                            }
                                        }>"Remove"</button>
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any()
        })}
        {move || adding.get().then(|| view! { <AddIndexer catalog=catalog on_pick=Callback::new(move |d: DefinitionInfo| {
            adding.set(false);
            let settings = d.settings.iter().filter(|s| s.kind != "info").map(|s| (s.name.clone(), s.default.clone())).collect();
            editing.set(Some((None, d.clone(), IndexerSave { definition: d.id.clone(), name: d.name.clone(), enabled: true, priority: 25, settings })));
        }) on_close=Callback::new(move |_| adding.set(false))/> })}
        {move || editing.get().map(|(id, def, save)| view! { <EditIndexer id=id def=def save=save on_done=Callback::new(move |_| { editing.set(None); load(); })/> })}
    }
}

#[component]
fn AddIndexer(catalog: RwSignal<Option<Vec<DefinitionInfo>>>, on_pick: Callback<DefinitionInfo>, on_close: Callback<()>) -> impl IntoView {
    let filter = RwSignal::new(String::new());
    let public_only = RwSignal::new(true);
    view! {
        <div class="overlay dialog-overlay" on:click=move |_| on_close.run(())>
            <div class="dialog card" on:click=|ev| ev.stop_propagation()>
                <h2>"Add an indexer"</h2>
                <div class="row wrap">
                    <input class="grow" type="search" placeholder="Search sites" prop:value=move || filter.get() on:input=move |ev| filter.set(event_target_value(&ev))/>
                    <label class="check small"><input type="checkbox" prop:checked=move || public_only.get() on:change=move |ev| public_only.set(event_target_checked(&ev))/>"Public, no sign-in"</label>
                </div>
                <ul class="catalog-list">
                    {move || match catalog.get() {
                        None => view! { <li class="muted">"Loading\u{2026}"</li> }.into_any(),
                        Some(c) => {
                            let f = filter.get().to_lowercase();
                            c.into_iter()
                                .filter(|d| f.is_empty() || d.name.to_lowercase().contains(&f) || d.description.to_lowercase().contains(&f))
                                .filter(|d| !public_only.get() || (d.kind == "public" && !d.needs_login))
                                .take(200)
                                .map(|d| { let d2 = d.clone(); view! {
                                    <li>
                                        <button class="catalog-item" on:click=move |_| on_pick.run(d2.clone())>
                                            <span class="indexer-name">{d.name.clone()}<span class="muted small">{format!("  {} · {}", d.kind, d.language)}</span></span>
                                            <span class="muted small">{d.description.clone()}</span>
                                            {d.needs_login.then(|| view! { <span class="warn-text small">"Needs a sign-in Matinee can't do yet (cookie only)"</span> })}
                                        </button>
                                    </li>
                                } })
                                .collect_view()
                                .into_any()
                        }
                    }}
                </ul>
                <div class="row end"><button class="ghost" on:click=move |_| on_close.run(())>"Close"</button></div>
            </div>
        </div>
    }
}

#[component]
fn EditIndexer(id: Option<i64>, def: DefinitionInfo, save: IndexerSave, on_done: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let name = RwSignal::new(save.name.clone());
    let priority = RwSignal::new(save.priority);
    let enabled = save.enabled;
    let values: Vec<(String, RwSignal<String>)> = std::iter::once("sitelink".to_owned())
        .chain(def.settings.iter().filter(|s| s.kind != "info").map(|s| s.name.clone()))
        .chain(std::iter::once("cookie".to_owned()))
        .map(|k| {
            // Saved value, else the definition's default (what searches use when it's unset).
            let v = save.settings.iter().find(|(x, _)| *x == k).map(|(_, v)| v.clone()).filter(|v| !v.is_empty())
                .or_else(|| def.settings.iter().find(|s| s.name == k).map(|s| s.default.clone()))
                .unwrap_or_default();
            (k, RwSignal::new(v))
        })
        .collect();
    let values = StoredValue::new(values);
    let field = move |k: &str| values.with_value(|v| v.iter().find(|(x, _)| x == k).map(|(_, s)| *s)).unwrap();
    let definition = def.id.clone();
    let submit = move |_| {
        let settings: Vec<(String, String)> = values.with_value(|v| v.iter().map(|(k, s)| (k.clone(), s.get_untracked())).collect());
        let s = IndexerSave { definition: definition.clone(), name: name.get_untracked(), enabled, priority: priority.get_untracked(), settings };
        spawn_local(async move {
            match api::save_indexer(id, &s).await {
                Ok(()) => {
                    ctx.say("Saved", true);
                    on_done.run(());
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let site_options = def.links.clone();
    view! {
        <div class="overlay dialog-overlay" on:click=move |_| on_done.run(())>
            <div class="dialog card" on:click=|ev| ev.stop_propagation()>
                <h2>{if id.is_some() { format!("Edit {}", def.name) } else { format!("Add {}", def.name) }}</h2>
                <p class="muted small">{def.description.clone()}</p>
                <label>"Name"<input prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/></label>
                {(!site_options.is_empty()).then(|| view! {
                <label>"Site address"
                    <select on:change=move |ev| field("sitelink").set(event_target_value(&ev))>
                        <option value="" selected=move || field("sitelink").get().is_empty()>{format!("Default ({})", site_options.first().cloned().unwrap_or_default())}</option>
                        {site_options.iter().map(|l| { let (l, l2, l3) = (l.clone(), l.clone(), l.clone()); view! { <option value=l selected=move || field("sitelink").get() == l2>{l3}</option> } }).collect_view()}
                    </select>
                </label>
                <p class="hint">"Pick another mirror if the main site is blocked or down."</p>
                })}
                {def.settings.iter().map(|s| {
                    let sig = if s.kind == "info" { None } else { Some(field(&s.name)) };
                    match (s.kind.as_str(), sig) {
                        ("info", _) => view! { <p class="hint">{strip_tags(&s.default)}</p> }.into_any(),
                        ("checkbox", Some(v)) => view! {
                            <label class="check"><input type="checkbox" prop:checked=move || v.get() == "true" on:change=move |ev| v.set(event_target_checked(&ev).to_string())/>{s.label.clone()}</label>
                        }.into_any(),
                        ("select", Some(v)) => view! {
                            <label>{s.label.clone()}
                                <select on:change=move |ev| v.set(event_target_value(&ev))>
                                    {s.options.iter().map(|(k, l)| { let k2 = k.clone(); view! { <option value=k.clone() selected=move || v.get() == k2>{l.clone()}</option> } }).collect_view()}
                                </select>
                            </label>
                        }.into_any(),
                        (kind, Some(v)) => {
                            let password = kind == "password";
                            view! {
                                <label>{s.label.clone()}
                                    <input type=if password { "password" } else { "text" } placeholder=if password { "Unchanged" } else { "" }
                                        prop:value=move || if password && v.get() == "set" { String::new() } else { v.get() }
                                        on:input=move |ev| v.set(event_target_value(&ev))/>
                                </label>
                            }.into_any()
                        }
                        _ => ().into_any(),
                    }
                }).collect_view()}
                <label>"Cookie (optional)"
                    <input type="password" placeholder="Unchanged" prop:value=move || { let v = field("cookie").get(); if v == "set" { String::new() } else { v } } on:input=move |ev| field("cookie").set(event_target_value(&ev))/>
                </label>
                <p class="hint">"For sites that need a sign-in: copy the Cookie header from your browser after signing in there."</p>
                <label>"Priority"<input type="number" min="1" max="50" prop:value=move || priority.get().to_string() on:input=move |ev| priority.set(event_target_value(&ev).parse().unwrap_or(25))/></label>
                <p class="hint">"Lower numbers are searched first and win ties."</p>
                <div class="row end">
                    <button class="ghost" on:click=move |_| on_done.run(())>"Cancel"</button>
                    <button class="primary" on:click=submit>"Save"</button>
                </div>
            </div>
        </div>
    }
}

/// Definition notes carry a little HTML (<b>, <br>); shown as plain text.
fn strip_tags(s: &str) -> String {
    let s = s.replace("<br>", "\n").replace("<br/>", "\n").replace("</br>", "\n");
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"")
}
