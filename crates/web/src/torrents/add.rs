//! Adding torrents: links or files, a preview of the files with priorities,
//! and every option qBittorrent's add dialog has.

use super::details::{PRIORITIES, PrioritySelect};
use super::dialogs::{PathInput, SpeedInput};
use super::format::*;
use super::store::sleep;
use super::{qapi, ui};
use crate::ctx;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::Value;
use wasm_bindgen::JsCast;

#[derive(Clone, PartialEq)]
struct PreviewFile {
    path: String,
    size: f64,
    priority: i64,
}

#[derive(Clone, PartialEq, Default)]
struct Preview {
    hash: String,
    name: String,
    size: f64,
    comment: String,
    files: Vec<PreviewFile>,
    pending: bool,
}

fn parse_preview(v: &Value) -> Option<Preview> {
    let hash = v.get("infohash_v1").and_then(Value::as_str).filter(|h| !h.is_empty()).or_else(|| v.get("hash").and_then(Value::as_str))?.to_owned();
    let info = v.get("info");
    let files = info
        .and_then(|i| i.get("files"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|f| PreviewFile {
                    path: f.get("path").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    size: f.get("length").and_then(Value::as_f64).unwrap_or(0.0),
                    priority: 1,
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Some(Preview {
        hash,
        name: info.and_then(|i| i.get("name")).and_then(Value::as_str).unwrap_or_default().to_owned(),
        size: info.and_then(|i| i.get("length")).and_then(Value::as_f64).unwrap_or(0.0),
        comment: v.get("comment").and_then(Value::as_str).unwrap_or_default().to_owned(),
        pending: info.is_none(),
        files,
    })
}

#[component]
pub fn AddDialog(prefill: String) -> impl IntoView {
    let ui = ui();
    let ctx = ctx();
    let prefs = ui.prefs.get_untracked().unwrap_or(Value::Null);
    let pstr = |k: &str| prefs.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let pbool = |k: &str| prefs.get(k).and_then(Value::as_bool).unwrap_or(false);
    let base_save = pstr("save_path");

    let links = RwSignal::new(prefill);
    let files = RwSignal::new(None::<web_sys::FileList>);
    let file_names = RwSignal::new(Vec::<String>::new());
    let auto_tmm = RwSignal::new(pbool("auto_tmm_enabled"));
    let save_path = RwSignal::new(pstr("save_path"));
    let use_dl_path = RwSignal::new(pbool("temp_path_enabled"));
    let dl_path = RwSignal::new(pstr("temp_path"));
    let rename = RwSignal::new(String::new());
    let category = RwSignal::new(String::new());
    let tags = RwSignal::new(Vec::<String>::new());
    let start = RwSignal::new(!pbool("add_stopped_enabled"));
    let stop_condition = RwSignal::new({ let v = pstr("torrent_stop_condition"); if v.is_empty() { "None".into() } else { v } });
    let top = RwSignal::new(pbool("add_to_top_of_queue"));
    let skip_check = RwSignal::new(false);
    let sequential = RwSignal::new(false);
    let first_last = RwSignal::new(false);
    let layout = RwSignal::new({ let v = pstr("torrent_content_layout"); if v.is_empty() { "Original".into() } else { v } });
    let dl_limit = RwSignal::new(0i64);
    let up_limit = RwSignal::new(0i64);
    let ratio_limit = RwSignal::new(String::new());
    let seed_limit = RwSignal::new(String::new());
    let more = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let preview = RwSignal::new(None::<Preview>);
    let preview_error = RwSignal::new(None::<String>);

    // The category's save path when torrent management is automatic.
    Effect::new(move |_| {
        let c = category.get();
        if auto_tmm.get() {
            let path = ui.store.categories.with_untracked(|m| m.get(&c).and_then(|v| v.get("savePath")).and_then(Value::as_str).map(str::to_owned));
            let base = base_save.clone();
            save_path.set(match path { Some(p) if !p.is_empty() => p, _ if !c.is_empty() => format!("{}/{c}", base.trim_end_matches('/')), _ => base });
        }
    });

    // Preview one source: a .torrent file (instant) or a single link (fetched in the background).
    let fetch_preview = move || {
        preview.set(None);
        preview_error.set(None);
        let list = files.get_untracked();
        let link_lines: Vec<String> = links.get_untracked().lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
        spawn_local(async move {
            let one_file = list.as_ref().filter(|l| l.length() == 1).and_then(|l| l.get(0));
            if let Some(file) = one_file.filter(|_| link_lines.is_empty()) {
                let form = web_sys::FormData::new().unwrap();
                let _ = form.append_with_blob("torrents", &file);
                match qapi::post_multipart("torrents/parseMetadata", form).await {
                    Ok(text) => {
                        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                        let first = v.as_array().and_then(|a| a.first()).cloned().unwrap_or(v);
                        preview.set(parse_preview(&first));
                    }
                    Err(e) => preview_error.set(Some(e.to_string())),
                }
                return;
            }
            if link_lines.len() == 1 && list.as_ref().is_none_or(|l| l.length() == 0) {
                let source = link_lines[0].clone();
                for attempt in 0..40 {
                    match qapi::post("torrents/fetchMetadata", &[("source", &source)]).await {
                        Ok(text) => {
                            let p = serde_json::from_str::<Value>(&text).ok().and_then(|v| parse_preview(&v));
                            let pending = p.as_ref().is_none_or(|p| p.pending);
                            preview.set(p);
                            if !pending { return; }
                        }
                        Err(e) => {
                            preview_error.set(Some(e.to_string()));
                            return;
                        }
                    }
                    if attempt == 39 { preview_error.set(Some("Couldn't get the file list from peers yet; you can still add it.".into())); }
                    sleep(1500).await;
                }
            }
        });
    };

    let submit = move |_| {
        let form = web_sys::FormData::new().unwrap();
        let add = |k: &str, v: &str| { let _ = form.append_with_str(k, v); };
        let urls = links.get_untracked();
        if !urls.trim().is_empty() { add("urls", urls.trim()); }
        let mut file_count = 0;
        if let Some(list) = files.get_untracked() {
            for i in 0..list.length() {
                if let Some(f) = list.get(i) { let _ = form.append_with_blob_and_filename("torrents", &f, &f.name()); file_count += 1; }
            }
        }
        if urls.trim().is_empty() && file_count == 0 {
            ctx.say("Paste a magnet link or choose a .torrent file.", false);
            return;
        }
        let chosen = preview.get_untracked().filter(|p| !p.pending && p.files.iter().any(|f| f.priority != 1));
        let want_start = start.get_untracked();
        add("autoTMM", &auto_tmm.get_untracked().to_string());
        if !auto_tmm.get_untracked() {
            add("savepath", &save_path.get_untracked());
            add("useDownloadPath", &use_dl_path.get_untracked().to_string());
            if use_dl_path.get_untracked() { add("downloadPath", &dl_path.get_untracked()); }
        }
        if !rename.get_untracked().is_empty() { add("rename", &rename.get_untracked()); }
        add("category", &category.get_untracked());
        if !tags.get_untracked().is_empty() { add("tags", &tags.get_untracked().join(",")); }
        // With file choices, add it stopped and start once they're applied.
        add("stopped", &(chosen.is_some() || !want_start).to_string());
        add("paused", &(chosen.is_some() || !want_start).to_string());
        add("stopCondition", &stop_condition.get_untracked());
        add("addToTopOfQueue", &top.get_untracked().to_string());
        add("skip_checking", &skip_check.get_untracked().to_string());
        add("sequentialDownload", &sequential.get_untracked().to_string());
        add("firstLastPiecePrio", &first_last.get_untracked().to_string());
        add("contentLayout", &layout.get_untracked());
        if dl_limit.get_untracked() > 0 { add("dlLimit", &(dl_limit.get_untracked() * 1024).to_string()); }
        if up_limit.get_untracked() > 0 { add("upLimit", &(up_limit.get_untracked() * 1024).to_string()); }
        if !ratio_limit.get_untracked().is_empty() { add("ratioLimit", &ratio_limit.get_untracked()); }
        if !seed_limit.get_untracked().is_empty() { add("seedingTimeLimit", &seed_limit.get_untracked()); }
        busy.set(true);
        spawn_local(async move {
            let result = qapi::post_multipart("torrents/add", form).await;
            if let Err(e) = result {
                busy.set(false);
                ctx.fail(e);
                return;
            }
            if let Some(p) = chosen {
                // Wait for it to appear, then set the file priorities.
                let mut found = false;
                for _ in 0..40 {
                    if let Ok(Value::Array(a)) = qapi::get(&format!("torrents/info?hashes={}", p.hash)).await
                        && !a.is_empty()
                    {
                        found = true;
                        break;
                    }
                    sleep(250).await;
                }
                if found {
                    for (prio, _) in PRIORITIES {
                        let ids: Vec<String> = p.files.iter().enumerate().filter(|(_, f)| f.priority == prio).map(|(i, _)| i.to_string()).collect();
                        if !ids.is_empty() && prio != 1 {
                            let _ = qapi::post("torrents/filePrio", &[("hash", &p.hash), ("id", &ids.join("|")), ("priority", &prio.to_string())]).await;
                        }
                    }
                    if want_start {
                        let _ = qapi::act("torrents/start", &[p.hash.clone()], &[]).await;
                    }
                }
            }
            busy.set(false);
            ctx.say("Added.", true);
            ui.dialog.set(None);
        });
    };

    let on_files = move |ev: leptos::ev::Event| {
        let input: web_sys::HtmlInputElement = ev.target().unwrap().unchecked_into();
        let list = input.files();
        file_names.set(list.as_ref().map(|l| (0..l.length()).filter_map(|i| l.get(i).map(|f| f.name())).collect()).unwrap_or_default());
        files.set(list);
        fetch_preview();
    };
    let categories = move || {
        let mut c: Vec<String> = ui.store.categories.with(|m| m.keys().cloned().collect());
        c.sort_by_key(|x| x.to_lowercase());
        c
    };
    view! {
        <h2>"Add torrents"</h2>
        <label>"Magnet links or URLs (one per line)"
            <textarea rows="3" placeholder="magnet:?xt=urn:btih:…" prop:value=move || links.get()
                on:input=move |ev| links.set(event_target_value(&ev)) on:change=move |_| fetch_preview()></textarea>
        </label>
        <label class="button-like file-pick">"Choose .torrent files…"
            <input type="file" accept=".torrent,application/x-bittorrent" multiple=true class="visually-hidden" on:change=on_files/>
        </label>
        {move || (!file_names.with(|f| f.is_empty())).then(|| view! { <p class="muted small">{file_names.get().join(", ")}</p> })}

        {move || preview_error.get().map(|e| view! { <p class="hint">{e}</p> })}
        {move || preview.get().map(|p| {
            if p.pending {
                return view! { <p class="hint">"Getting the file list from peers…"</p> }.into_any();
            }
            let total: f64 = p.files.iter().filter(|f| f.priority != 0).map(|f| f.size).sum();
            view! {
                <div class="add-preview">
                    <div class="row"><b class="grow ellipsis">{p.name.clone()}</b><span class="muted small">{format!("{} of {}", bytes(total), bytes(p.size))}</span></div>
                    {(!p.comment.is_empty()).then(|| view! { <p class="muted small">{p.comment.clone()}</p> })}
                    <div class="preview-files">
                        {p.files.iter().enumerate().map(|(i, file)| {
                            let prio = file.priority;
                            view! {
                                <div class="preview-file" class:skipped=prio == 0>
                                    <input type="checkbox" prop:checked=prio != 0 on:change=move |ev| {
                                        let on = event_target_checked(&ev);
                                        preview.update(|p| if let Some(p) = p { p.files[i].priority = if on { 1 } else { 0 }; });
                                    }/>
                                    <span class="grow ellipsis" title=file.path.clone()>{file.path.clone()}</span>
                                    <span class="muted small">{bytes(file.size)}</span>
                                    <PrioritySelect value=prio on_change=Callback::new(move |v| preview.update(|p| if let Some(p) = p { p.files[i].priority = v; }))/>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                </div>
            }.into_any()
        })}

        <div class="grid2">
            <label>"Category"
                <select on:change=move |ev| category.set(event_target_value(&ev))>
                    <option value="">"None"</option>
                    {move || categories().into_iter().map(|c| view! { <option value=c.clone() selected=move || category.get() == c>{c.clone()}</option> }).collect_view()}
                </select>
            </label>
            <label>"Torrent management"
                <select on:change=move |ev| auto_tmm.set(event_target_value(&ev) == "auto")>
                    <option value="manual" selected=move || !auto_tmm.get()>"Manual: I choose the folder"</option>
                    <option value="auto" selected=move || auto_tmm.get()>"Automatic: the category decides"</option>
                </select>
            </label>
        </div>
        <label>"Save to"</label>
        {move || if auto_tmm.get() { view! { <p class="muted">{save_path.get()}</p> }.into_any() } else { view! { <PathInput value=save_path/> }.into_any() }}
        <div class="row wrap">
            <label class="check"><input type="checkbox" prop:checked=move || start.get() on:change=move |ev| start.set(event_target_checked(&ev))/>"Start it"</label>
            <label class="check"><input type="checkbox" prop:checked=move || sequential.get() on:change=move |ev| sequential.set(event_target_checked(&ev))/>"Download in order"</label>
            <label class="check"><input type="checkbox" prop:checked=move || first_last.get() on:change=move |ev| first_last.set(event_target_checked(&ev))/>"First and last pieces first"</label>
        </div>
        <button type="button" class="link" on:click=move |_| more.update(|m| *m = !*m)>{move || if more.get() { "Fewer options" } else { "More options" }}</button>
        {move || more.get().then(|| view! {
            <div class="add-more">
                {move || (!auto_tmm.get()).then(|| view! {
                    <label class="check"><input type="checkbox" prop:checked=move || use_dl_path.get() on:change=move |ev| use_dl_path.set(event_target_checked(&ev))/>"Keep incomplete downloads in another folder"</label>
                    {move || use_dl_path.get().then(|| view! { <PathInput value=dl_path/> })}
                })}
                <label>"Rename torrent"<input placeholder="Keep its own name" prop:value=move || rename.get() on:input=move |ev| rename.set(event_target_value(&ev))/></label>
                <label>"Tags"</label>
                <div class="row wrap">
                    {move || ui.store.tags.get().into_iter().map(|t| {
                        let (t1, t2) = (t.clone(), t.clone());
                        view! { <label class="check chip-check"><input type="checkbox" prop:checked=move || tags.with(|x| x.contains(&t1))
                            on:change=move |ev| { let on = event_target_checked(&ev); let t = t2.clone(); tags.update(|x| if on { x.push(t) } else { x.retain(|y| *y != t) }); }/>{t.clone()}</label> }
                    }).collect_view()}
                </div>
                <div class="grid2">
                    <label>"Stop when"
                        <select on:change=move |ev| stop_condition.set(event_target_value(&ev))>
                            {[("None", "Never (just run)"), ("MetadataReceived", "The file list arrives"), ("FilesChecked", "Files are checked")].into_iter().map(|(v, l)| view! { <option value=v selected=move || stop_condition.get() == v>{l}</option> }).collect_view()}
                        </select>
                    </label>
                    <label>"Content layout"
                        <select on:change=move |ev| layout.set(event_target_value(&ev))>
                            {[("Original", "As the torrent has it"), ("Subfolder", "Always in a subfolder"), ("NoSubfolder", "Never in a subfolder")].into_iter().map(|(v, l)| view! { <option value=v selected=move || layout.get() == v>{l}</option> }).collect_view()}
                        </select>
                    </label>
                </div>
                <div class="row wrap">
                    <label class="check"><input type="checkbox" prop:checked=move || top.get() on:change=move |ev| top.set(event_target_checked(&ev))/>"Top of the queue"</label>
                    <label class="check" title="Only when you already have the complete files"><input type="checkbox" prop:checked=move || skip_check.get() on:change=move |ev| skip_check.set(event_target_checked(&ev))/>"Skip checking the files"</label>
                </div>
                <div class="grid2">
                    <SpeedInput label="Download limit" kib=dl_limit/>
                    <SpeedInput label="Upload limit" kib=up_limit/>
                </div>
                <div class="grid2">
                    <label>"Ratio limit"<input type="number" step="0.1" min="0" placeholder="Global" prop:value=move || ratio_limit.get() on:input=move |ev| ratio_limit.set(event_target_value(&ev))/></label>
                    <label>"Seeding time limit (minutes)"<input type="number" min="0" placeholder="Global" prop:value=move || seed_limit.get() on:input=move |ev| seed_limit.set(event_target_value(&ev))/></label>
                </div>
            </div>
        })}
        <div class="row dialog-buttons">
            <button type="button" class="ghost" on:click=move |_| ui.dialog.set(None)>"Cancel"</button>
            <button class="primary" disabled=move || busy.get() on:click=submit>{move || if busy.get() { "Adding…" } else { "Add" }}</button>
        </div>
    }
}
