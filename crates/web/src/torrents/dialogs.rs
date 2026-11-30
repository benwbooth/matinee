//! The torrent dialogs.

use super::columns::COLUMNS;
use super::format::*;
use super::{Dialog, Ui, qapi, ui};
use crate::ctx;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};

#[component]
pub fn DialogHost(dialog: Dialog) -> impl IntoView {
    let ui = ui();
    let body = match dialog {
        Dialog::Add(prefill) => view! { <super::add::AddDialog prefill=prefill/> }.into_any(),
        Dialog::Delete(h) => view! { <DeleteDialog hashes=h/> }.into_any(),
        Dialog::Location(h) => view! { <LocationDialog hashes=h/> }.into_any(),
        Dialog::Rename(h) => view! { <RenameDialog hash=h/> }.into_any(),
        Dialog::RenameFiles(h) => view! { <RenameFilesDialog hash=h/> }.into_any(),
        Dialog::Comment(h) => view! { <CommentDialog hashes=h/> }.into_any(),
        Dialog::Category { edit, parent, assign } => view! { <CategoryDialog edit=edit parent=parent assign=assign/> }.into_any(),
        Dialog::NewTag(h) => view! { <TagDialog hashes=h/> }.into_any(),
        Dialog::Limit { hashes, upload } => view! { <LimitDialog hashes=hashes upload=upload/> }.into_any(),
        Dialog::ShareLimits(h) => view! { <ShareDialog hashes=h/> }.into_any(),
        Dialog::GlobalLimits => view! { <GlobalLimitsDialog/> }.into_any(),
        Dialog::Columns => view! { <ColumnsDialog/> }.into_any(),
        Dialog::AddTrackers(h) => view! { <AddTrackersDialog hash=h/> }.into_any(),
        Dialog::AddPeers(h) => view! { <AddPeersDialog hash=h/> }.into_any(),
        Dialog::Text { title, text } => view! { <h2>{title}</h2><pre class="selectable wrap">{text}</pre><Buttons ok="Close" run=Callback::new(move |_| ui.dialog.set(None))/> }.into_any(),
    };
    view! {
        <div class="overlay dialog-overlay" on:click=move |_| ui.dialog.set(None)
            on:keydown=move |ev| if ev.key() == "Escape" { ui.dialog.set(None) }>
            <div class="dialog card" role="dialog" aria-modal="true" on:click=|ev| ev.stop_propagation()>{body}</div>
        </div>
    }
}

/// Cancel + a main button.
#[component]
pub fn Buttons(ok: &'static str, run: Callback<()>, #[prop(optional)] danger: bool) -> impl IntoView {
    let ui = ui();
    view! {
        <div class="row dialog-buttons">
            <button type="button" class="ghost" on:click=move |_| ui.dialog.set(None)>"Cancel"</button>
            <button type="submit" class=if danger { "primary danger-fill" } else { "primary" } on:click=move |ev| { ev.prevent_default(); run.run(()); }>{ok}</button>
        </div>
    }
}

fn done(ui: Ui, r: Result<String, crate::api::ApiError>) {
    match r {
        Ok(_) => ui.dialog.set(None),
        Err(e) => ctx().fail(e),
    }
}

fn names(ui: Ui, hashes: &[String]) -> String {
    match hashes {
        [one] => ui.store.get(one).map(|t| s(&t, "name")).unwrap_or_default(),
        many => format!("{} torrents", many.len()),
    }
}

#[component]
fn DeleteDialog(hashes: Vec<String>) -> impl IntoView {
    let ui = ui();
    let files = RwSignal::new(ui.pref_bool("delete_torrent_content_files"));
    let trash = ui.prefs.with_untracked(|p| p.as_ref().and_then(|p| p.get("torrent_content_remove_option")).and_then(Value::as_str) == Some("MoveToTrash"));
    let title = names(ui, &hashes);
    let run = Callback::new(move |_| {
        let h = hashes.clone();
        spawn_local(async move { done(ui, qapi::act("torrents/delete", &h, &[("deleteFiles", &files.get_untracked().to_string())]).await) });
    });
    view! {
        <h2>"Remove torrents"</h2>
        <p>{format!("Remove {title} from qBittorrent?")}</p>
        <label class="check"><input type="checkbox" prop:checked=move || files.get() on:change=move |ev| files.set(event_target_checked(&ev))/>
            {if trash { "Also move the downloaded files to the trash" } else { "Also delete the downloaded files" }}</label>
        <p class="hint">"Files already imported into the library are hardlinks and stay put; only the download copy goes."</p>
        <Buttons ok="Remove" run=run danger=true/>
    }
}

#[component]
fn LocationDialog(hashes: Vec<String>) -> impl IntoView {
    let ui = ui();
    let first = ui.store.get(&hashes[0]).map(|t| s(&t, "save_path")).unwrap_or_default();
    let path = RwSignal::new(first);
    let run = Callback::new(move |_| {
        let h = hashes.clone();
        spawn_local(async move { done(ui, qapi::act("torrents/setLocation", &h, &[("location", &path.get_untracked())]).await) });
    });
    view! {
        <h2>"Set location"</h2>
        <p class="hint">"Moves the files to the new folder (inside qBittorrent's container)."</p>
        <PathInput value=path/>
        <Buttons ok="Move" run=run/>
    }
}

/// A path box with a folder browser (`app/getDirectoryContent`).
#[component]
pub fn PathInput(value: RwSignal<String>) -> impl IntoView {
    let entries = RwSignal::new(Vec::<String>::new());
    let browse = move || {
        let dir = value.get_untracked();
        spawn_local(async move {
            let base = if dir.ends_with('/') { dir.clone() } else { dir.rsplit_once('/').map(|(a, _)| format!("{a}/")).unwrap_or_else(|| "/".into()) };
            match qapi::get(&format!("app/getDirectoryContent?dirPath={}&mode=dirs", qapi::enc(&base))).await {
                Ok(Value::Array(list)) => entries.set(list.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()),
                _ => entries.set(Vec::new()),
            }
        });
    };
    view! {
        <div class="path-input">
            <input prop:value=move || value.get() on:input=move |ev| { value.set(event_target_value(&ev)); browse(); } on:focus=move |_| browse()/>
            {move || (!entries.with(|e| e.is_empty())).then(|| view! {
                <div class="path-suggest">
                    {entries.get().into_iter().take(12).map(|e| {
                        let e2 = e.clone();
                        view! { <button type="button" class="menu-item" on:click=move |_| { value.set(format!("{}/", e2.trim_end_matches('/'))); entries.set(Vec::new()); }>{e}</button> }
                    }).collect_view()}
                </div>
            })}
        </div>
    }
}

#[component]
fn RenameDialog(hash: String) -> impl IntoView {
    let ui = ui();
    let name = RwSignal::new(ui.store.get(&hash).map(|t| s(&t, "name")).unwrap_or_default());
    let run = Callback::new(move |_| {
        let h = hash.clone();
        spawn_local(async move { done(ui, qapi::post("torrents/rename", &[("hash", &h), ("name", &name.get_untracked())]).await) });
    });
    view! {
        <h2>"Rename torrent"</h2>
        <p class="hint">"Changes the name qBittorrent shows; the files keep their names (use Rename files for those)."</p>
        <input prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/>
        <Buttons ok="Rename" run=run/>
    }
}

#[component]
fn RenameFilesDialog(hash: String) -> impl IntoView {
    let ui = ui();
    let files = RwSignal::new(Vec::<String>::new());
    let find = RwSignal::new(String::new());
    let replace = RwSignal::new(String::new());
    let regex = RwSignal::new(false);
    let all = RwSignal::new(true);
    let case = RwSignal::new(false);
    let h0 = hash.clone();
    spawn_local(async move {
        if let Ok(Value::Array(list)) = qapi::get(&format!("torrents/files?hash={h0}")).await {
            files.set(list.iter().filter_map(|f| f.get("name").and_then(Value::as_str).map(str::to_owned)).collect());
        }
    });
    let rename_one = move |name: &str| -> String {
        let pattern = find.get();
        if pattern.is_empty() {
            return name.to_owned();
        }
        let flags = format!("{}{}", if all.get() { "g" } else { "" }, if case.get() { "" } else { "i" });
        let source = if regex.get() { pattern } else { escape_regex(&pattern) };
        let re = js_sys::RegExp::new(&source, &flags);
        js_sys::JsString::from(name).replace_by_pattern(&re, &replace.get()).as_string().unwrap_or_default()
    };
    let preview = move || files.get().into_iter().map(|f| (f.clone(), rename_one(&f))).filter(|(a, b)| a != b).collect::<Vec<_>>();
    let run = Callback::new(move |_| {
        let h = hash.clone();
        let changes = preview();
        spawn_local(async move {
            for (old, new) in changes {
                if let Err(e) = qapi::post("torrents/renameFile", &[("hash", &h), ("oldPath", &old), ("newPath", &new)]).await {
                    ctx().fail(e);
                    return;
                }
            }
            ui.dialog.set(None);
        });
    });
    view! {
        <h2>"Rename files"</h2>
        <div class="grid2">
            <label>"Find"<input prop:value=move || find.get() on:input=move |ev| find.set(event_target_value(&ev))/></label>
            <label>"Replace with"<input prop:value=move || replace.get() on:input=move |ev| replace.set(event_target_value(&ev))/></label>
        </div>
        <div class="row wrap">
            <label class="check"><input type="checkbox" prop:checked=move || regex.get() on:change=move |ev| regex.set(event_target_checked(&ev))/>"Regular expression ($1 for groups)"</label>
            <label class="check"><input type="checkbox" prop:checked=move || all.get() on:change=move |ev| all.set(event_target_checked(&ev))/>"Every match"</label>
            <label class="check"><input type="checkbox" prop:checked=move || case.get() on:change=move |ev| case.set(event_target_checked(&ev))/>"Match case"</label>
        </div>
        <div class="preview-list">
            {move || {
                let p = preview();
                if p.is_empty() { view! { <p class="muted">"No file names change yet."</p> }.into_any() }
                else { p.into_iter().map(|(a, b)| view! { <div class="small"><span class="muted">{a}</span>" → "<b>{b}</b></div> }).collect_view().into_any() }
            }}
        </div>
        <Buttons ok="Rename" run=run/>
    }
}

fn escape_regex(s: &str) -> String {
    s.chars().flat_map(|c| if ".*+?^${}()|[]\\/".contains(c) { vec!['\\', c] } else { vec![c] }).collect()
}

#[component]
fn CommentDialog(hashes: Vec<String>) -> impl IntoView {
    let ui = ui();
    let text = RwSignal::new(ui.store.get(&hashes[0]).map(|t| s(&t, "comment")).unwrap_or_default());
    let run = Callback::new(move |_| {
        let h = hashes.clone();
        spawn_local(async move { done(ui, qapi::act("torrents/setComment", &h, &[("comment", &text.get_untracked())]).await) });
    });
    view! {
        <h2>"Comment"</h2>
        <textarea rows="4" prop:value=move || text.get() on:input=move |ev| text.set(event_target_value(&ev))></textarea>
        <Buttons ok="Save" run=run/>
    }
}

#[component]
fn CategoryDialog(edit: Option<String>, parent: Option<String>, assign: Vec<String>) -> impl IntoView {
    let ui = ui();
    let existing = edit.as_ref().and_then(|c| ui.store.categories.with_untracked(|m| m.get(c).cloned())).unwrap_or(Value::Null);
    let name = RwSignal::new(edit.clone().unwrap_or_else(|| parent.map(|p| format!("{p}/")).unwrap_or_default()));
    let path = RwSignal::new(existing.get("savePath").and_then(Value::as_str).unwrap_or_default().to_owned());
    let dl_mode = RwSignal::new(match existing.get("download_path") {
        Some(Value::String(p)) if !p.is_empty() => "on".to_owned(),
        Some(Value::Bool(false)) => "off".to_owned(),
        _ => "default".to_owned(),
    });
    let dl_path = RwSignal::new(existing.get("download_path").and_then(Value::as_str).unwrap_or_default().to_owned());
    let editing = edit.is_some();
    let run = Callback::new(move |_| {
        let assign = assign.clone();
        spawn_local(async move {
            let n = name.get_untracked();
            let p = path.get_untracked();
            let mode = dl_mode.get_untracked();
            let dlp = dl_path.get_untracked();
            let mut form: Vec<(&str, &str)> = vec![("category", &n), ("savePath", &p)];
            match mode.as_str() {
                "on" => { form.push(("downloadPathEnabled", "true")); form.push(("downloadPath", &dlp)); }
                "off" => form.push(("downloadPathEnabled", "false")),
                _ => {}
            }
            let r = qapi::post(if editing { "torrents/editCategory" } else { "torrents/createCategory" }, &form).await;
            if r.is_ok() && !assign.is_empty() {
                let _ = qapi::act("torrents/setCategory", &assign, &[("category", &n)]).await;
            }
            done(ui, r);
        });
    });
    view! {
        <h2>{if editing { "Edit category" } else { "New category" }}</h2>
        <label>"Name"<input prop:value=move || name.get() disabled=editing on:input=move |ev| name.set(event_target_value(&ev))/></label>
        <p class="hint">"Use a slash for subcategories, like tv/kids."</p>
        <label>"Save path"</label>
        <PathInput value=path/>
        <p class="hint">"Empty: the default save path plus the category name."</p>
        <label>"Incomplete downloads"
            <select on:change=move |ev| dl_mode.set(event_target_value(&ev))>
                <option value="default" selected=move || dl_mode.get() == "default">"Use the global setting"</option>
                <option value="on" selected=move || dl_mode.get() == "on">"Use a separate folder"</option>
                <option value="off" selected=move || dl_mode.get() == "off">"Download straight to the save path"</option>
            </select>
        </label>
        {move || (dl_mode.get() == "on").then(|| view! { <PathInput value=dl_path/> })}
        <Buttons ok=if editing { "Save" } else { "Create" } run=run/>
    }
}

#[component]
fn TagDialog(hashes: Vec<String>) -> impl IntoView {
    let ui = ui();
    let tags_text = RwSignal::new(String::new());
    let run = Callback::new(move |_| {
        let h = hashes.clone();
        let t = tags_text.get_untracked();
        spawn_local(async move {
            let r = if h.is_empty() { qapi::post("torrents/createTags", &[("tags", &t)]).await } else { qapi::act("torrents/addTags", &h, &[("tags", &t)]).await };
            done(ui, r);
        });
    });
    view! {
        <h2>"Tags"</h2>
        <label>"Tags (comma separated)"<input prop:value=move || tags_text.get() on:input=move |ev| tags_text.set(event_target_value(&ev))/></label>
        <Buttons ok="Add" run=run/>
    }
}

/// A speed limit in KiB/s (0 = unlimited) with a slider.
#[component]
pub fn SpeedInput(label: &'static str, kib: RwSignal<i64>) -> impl IntoView {
    view! {
        <label>{label}
            <div class="speed-input">
                <input type="range" min="0" max="20480" step="64" prop:value=move || kib.get().min(20480).to_string() on:input=move |ev| kib.set(event_target_value(&ev).parse().unwrap_or(0))/>
                <input type="number" min="0" prop:value=move || kib.get().to_string() on:input=move |ev| kib.set(event_target_value(&ev).parse().unwrap_or(0))/>
                <span class="muted">"KiB/s"</span>
            </div>
            <span class="hint">{move || if kib.get() == 0 { "Unlimited".to_owned() } else { speed(kib.get() as f64 * 1024.0) }}</span>
        </label>
    }
}

#[component]
fn LimitDialog(hashes: Vec<String>, upload: bool) -> impl IntoView {
    let ui = ui();
    let key = if upload { "up_limit" } else { "dl_limit" };
    let current = ui.store.get(&hashes[0]).map(|t| f(&t, key)).unwrap_or(0.0);
    let kib = RwSignal::new((current.max(0.0) / 1024.0) as i64);
    let run = Callback::new(move |_| {
        let h = hashes.clone();
        spawn_local(async move {
            let path = if upload { "torrents/setUploadLimit" } else { "torrents/setDownloadLimit" };
            done(ui, qapi::act(path, &h, &[("limit", &(kib.get_untracked() * 1024).to_string())]).await);
        });
    });
    view! {
        <h2>{if upload { "Upload limit" } else { "Download limit" }}</h2>
        <SpeedInput label=if upload { "Upload" } else { "Download" } kib=kib/>
        <Buttons ok="Set" run=run/>
    }
}

#[component]
fn ShareDialog(hashes: Vec<String>) -> impl IntoView {
    let ui = ui();
    let t = ui.store.get(&hashes[0]).unwrap_or_default();
    // -2 = use global, -1 = unlimited, otherwise a value.
    let mode = RwSignal::new(match f(&t, "ratio_limit") as i64 { -2 => "global", -1 => "none", _ => "custom" }.to_owned());
    let ratio = RwSignal::new(f(&t, "ratio_limit").max(0.0));
    let minutes = RwSignal::new(i(&t, "seeding_time_limit").max(0));
    let inactive = RwSignal::new(i(&t, "inactive_seeding_time_limit").max(0));
    let use_ratio = RwSignal::new(f(&t, "ratio_limit") >= 0.0);
    let use_time = RwSignal::new(i(&t, "seeding_time_limit") >= 0);
    let use_inactive = RwSignal::new(i(&t, "inactive_seeding_time_limit") >= 0);
    let run = Callback::new(move |_| {
        let h = hashes.clone();
        spawn_local(async move {
            let (r, s1, s2) = match mode.get_untracked().as_str() {
                "global" => ("-2".to_owned(), "-2".to_owned(), "-2".to_owned()),
                "none" => ("-1".to_owned(), "-1".to_owned(), "-1".to_owned()),
                _ => (
                    if use_ratio.get_untracked() { format!("{:.2}", ratio.get_untracked()) } else { "-1".into() },
                    if use_time.get_untracked() { minutes.get_untracked().to_string() } else { "-1".into() },
                    if use_inactive.get_untracked() { inactive.get_untracked().to_string() } else { "-1".into() },
                ),
            };
            done(ui, qapi::act("torrents/setShareLimits", &h, &[("ratioLimit", &r), ("seedingTimeLimit", &s1), ("inactiveSeedingTimeLimit", &s2)]).await);
        });
    });
    view! {
        <h2>"Share limits"</h2>
        <div class="segmented">
            {[("global", "Use global"), ("none", "No limit"), ("custom", "Set limits")].into_iter().map(|(v, l)| view! {
                <button type="button" class:selected=move || mode.get() == v on:click=move |_| mode.set(v.into())>{l}</button>
            }).collect_view()}
        </div>
        {move || (mode.get() == "custom").then(|| view! {
            <label class="check"><input type="checkbox" prop:checked=move || use_ratio.get() on:change=move |ev| use_ratio.set(event_target_checked(&ev))/>"Ratio"</label>
            <input type="number" step="0.1" min="0" prop:value=move || ratio.get().to_string() on:input=move |ev| ratio.set(event_target_value(&ev).parse().unwrap_or(0.0))/>
            <label class="check"><input type="checkbox" prop:checked=move || use_time.get() on:change=move |ev| use_time.set(event_target_checked(&ev))/>"Seeding time (minutes)"</label>
            <input type="number" min="0" prop:value=move || minutes.get().to_string() on:input=move |ev| minutes.set(event_target_value(&ev).parse().unwrap_or(0))/>
            <label class="check"><input type="checkbox" prop:checked=move || use_inactive.get() on:change=move |ev| use_inactive.set(event_target_checked(&ev))/>"Inactive seeding time (minutes)"</label>
            <input type="number" min="0" prop:value=move || inactive.get().to_string() on:input=move |ev| inactive.set(event_target_value(&ev).parse().unwrap_or(0))/>
        })}
        <p class="hint">"What happens when a limit is reached is set in Options › BitTorrent; Matinee's cleanup decides about deleting."</p>
        <Buttons ok="Set" run=run/>
    }
}

#[component]
fn GlobalLimitsDialog() -> impl IntoView {
    let ui = ui();
    let dl = RwSignal::new(0i64);
    let ul = RwSignal::new(0i64);
    let alt_dl = RwSignal::new(0i64);
    let alt_ul = RwSignal::new(0i64);
    spawn_local(async move {
        if let Ok(p) = qapi::get("app/preferences").await {
            let k = |key: &str| p.get(key).and_then(Value::as_i64).unwrap_or(0) / 1024;
            dl.set(k("dl_limit"));
            ul.set(k("up_limit"));
            alt_dl.set(k("alt_dl_limit"));
            alt_ul.set(k("alt_up_limit"));
        }
    });
    let run = Callback::new(move |_| {
        spawn_local(async move {
            let prefs = json!({
                "dl_limit": dl.get_untracked() * 1024, "up_limit": ul.get_untracked() * 1024,
                "alt_dl_limit": alt_dl.get_untracked() * 1024, "alt_up_limit": alt_ul.get_untracked() * 1024,
            });
            match qapi::set_prefs(&prefs).await { Ok(()) => ui.dialog.set(None), Err(e) => ctx().fail(e) }
        });
    });
    view! {
        <h2>"Speed limits"</h2>
        <h3>"Normal"</h3>
        <SpeedInput label="Download" kib=dl/>
        <SpeedInput label="Upload" kib=ul/>
        <h3>"Alternative (the turtle button)"</h3>
        <SpeedInput label="Download" kib=alt_dl/>
        <SpeedInput label="Upload" kib=alt_ul/>
        <Buttons ok="Save" run=run/>
    }
}

#[component]
fn ColumnsDialog() -> impl IntoView {
    let ui = ui();
    let shown = move |id: &str| ui.columns.with(|c| c.iter().any(|(i, _)| i == id));
    let toggle = move |id: &'static str, width: u32| {
        ui.columns.update(|c| {
            if let Some(pos) = c.iter().position(|(i, _)| i == id) {
                if c.len() > 1 { c.remove(pos); }
            } else {
                c.push((id.to_owned(), width));
            }
        });
        ui.save_columns();
    };
    let shift = move |id: String, by: i32| {
        ui.columns.update(|c| {
            if let Some(pos) = c.iter().position(|(i, _)| *i == id) {
                let to = (pos as i32 + by).clamp(0, c.len() as i32 - 1) as usize;
                let item = c.remove(pos);
                c.insert(to, item);
            }
        });
        ui.save_columns();
    };
    view! {
        <h2>"Columns"</h2>
        <div class="grid2">
            <div>
                <h3>"Shown, in order"</h3>
                {move || ui.columns.get().into_iter().map(|(id, _)| {
                    let label = super::columns::column(&id).map(|c| c.label).unwrap_or("?");
                    let (a, b) = (id.clone(), id.clone());
                    view! { <div class="col-row"><span class="grow">{label}</span>
                        <button class="ghost mini" title="Earlier" on:click=move |_| shift(a.clone(), -1)>"↑"</button>
                        <button class="ghost mini" title="Later" on:click=move |_| shift(b.clone(), 1)>"↓"</button></div> }
                }).collect_view()}
            </div>
            <div>
                <h3>"All columns"</h3>
                {COLUMNS.iter().map(|c| view! {
                    <label class="check" title=c.tip><input type="checkbox" prop:checked=move || shown(c.id) on:change=move |_| toggle(c.id, c.width)/>{c.label}</label>
                }).collect_view()}
            </div>
        </div>
        <div class="row dialog-buttons">
            <button class="ghost" on:click=move |_| {
                ui.columns.set(COLUMNS.iter().filter(|c| c.shown).map(|c| (c.id.to_owned(), c.width)).collect());
                ui.save_columns();
            }>"Reset"</button>
            <button class="primary" on:click=move |_| ui.dialog.set(None)>"Done"</button>
        </div>
    }
}

#[component]
fn AddTrackersDialog(hash: String) -> impl IntoView {
    let ui = ui();
    let urls = RwSignal::new(String::new());
    let run = Callback::new(move |_| {
        let h = hash.clone();
        spawn_local(async move { done(ui, qapi::post("torrents/addTrackers", &[("hash", &h), ("urls", &urls.get_untracked())]).await) });
    });
    view! {
        <h2>"Add trackers"</h2>
        <p class="hint">"One URL per line; a blank line starts a new tier."</p>
        <textarea rows="6" prop:value=move || urls.get() on:input=move |ev| urls.set(event_target_value(&ev))></textarea>
        <Buttons ok="Add" run=run/>
    }
}

#[component]
fn AddPeersDialog(hash: String) -> impl IntoView {
    let ui = ui();
    let peers = RwSignal::new(String::new());
    let run = Callback::new(move |_| {
        let h = hash.clone();
        let list = peers.get_untracked().lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("|");
        spawn_local(async move { done(ui, qapi::post("torrents/addPeers", &[("hashes", &h), ("peers", &list)]).await) });
    });
    view! {
        <h2>"Add peers"</h2>
        <p class="hint">"One per line, as address:port."</p>
        <textarea rows="5" prop:value=move || peers.get() on:input=move |ev| peers.set(event_target_value(&ev))></textarea>
        <Buttons ok="Add" run=run/>
    }
}
