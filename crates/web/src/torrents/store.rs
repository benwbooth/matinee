//! The live torrent list: `sync/maindata` diffs applied to one signal per
//! torrent, so only the rows that changed redraw.

use super::format::{T, f};
use super::qapi;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Map, Value};
use std::collections::{HashMap, VecDeque};

/// Speed samples kept for the status bar graph.
pub const HISTORY: usize = 90;

#[derive(Clone, Copy)]
pub struct Store {
    pub torrents: RwSignal<HashMap<String, RwSignal<T>>>,
    /// Bumped on every update, for anything that depends on all torrents.
    pub tick: RwSignal<u64>,
    pub categories: RwSignal<Map<String, Value>>,
    pub tags: RwSignal<Vec<String>>,
    /// Tracker URL → torrent hashes.
    pub trackers: RwSignal<HashMap<String, Vec<String>>>,
    pub server: RwSignal<T>,
    pub error: RwSignal<Option<String>>,
    pub loaded: RwSignal<bool>,
    pub speeds: RwSignal<VecDeque<(f64, f64)>>,
    rid: StoredValue<i64>,
    alive: StoredValue<bool>,
}

pub async fn sleep(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

impl Store {
    pub fn new() -> Store {
        Store {
            torrents: RwSignal::new(HashMap::new()),
            tick: RwSignal::new(0),
            categories: RwSignal::new(Map::new()),
            tags: RwSignal::new(Vec::new()),
            trackers: RwSignal::new(HashMap::new()),
            server: RwSignal::new(Map::new()),
            error: RwSignal::new(None),
            loaded: RwSignal::new(false),
            speeds: RwSignal::new(VecDeque::new()),
            rid: StoredValue::new(0),
            alive: StoredValue::new(true),
        }
    }

    /// Poll while the page is open, at qBittorrent's own refresh interval.
    pub fn run(self) {
        on_cleanup(move || self.alive.set_value(false));
        spawn_local(async move {
            while self.alive.get_value() {
                let rid = self.rid.get_value();
                match qapi::get(&format!("sync/maindata?rid={rid}")).await {
                    Ok(data) => {
                        self.apply(&data);
                        self.error.set(None);
                    }
                    Err(e) => {
                        self.rid.set_value(0);
                        self.error.set(Some(e.to_string()));
                    }
                }
                let interval = self.server.with_untracked(|s| f(s, "refresh_interval")) as i32;
                sleep(if interval >= 500 { interval } else { 1500 }).await;
            }
        });
    }

    /// Ask for everything again on the next poll (after big changes).
    pub fn refresh(self) {
        self.rid.set_value(0);
    }

    fn apply(&self, data: &Value) {
        let full = data.get("full_update").and_then(Value::as_bool).unwrap_or(false);
        self.rid.set_value(data.get("rid").and_then(Value::as_i64).unwrap_or(0));
        let mut added = Vec::new();
        let mut removed: Vec<String> = data
            .get("torrents_removed")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        if let Some(torrents) = data.get("torrents").and_then(Value::as_object) {
            let existing = self.torrents.get_untracked();
            if full {
                removed.extend(existing.keys().filter(|h| !torrents.contains_key(*h)).cloned());
            }
            for (hash, delta) in torrents {
                let Some(delta) = delta.as_object() else { continue };
                match existing.get(hash) {
                    Some(sig) => sig.update(|t| {
                        if full {
                            *t = delta.clone();
                        } else {
                            for (k, v) in delta {
                                t.insert(k.clone(), v.clone());
                            }
                        }
                    }),
                    None => added.push((hash.clone(), delta.clone())),
                }
            }
        } else if full {
            removed.extend(self.torrents.with_untracked(|m| m.keys().cloned().collect::<Vec<_>>()));
        }
        if !added.is_empty() || !removed.is_empty() {
            self.torrents.update(|m| {
                for h in &removed {
                    m.remove(h);
                }
                for (h, t) in added {
                    m.insert(h, RwSignal::new(t));
                }
            });
        }
        if full {
            self.categories.set(Map::new());
            self.tags.set(Vec::new());
            self.trackers.set(HashMap::new());
        }
        if let Some(cats) = data.get("categories").and_then(Value::as_object) {
            self.categories.update(|c| {
                for (k, v) in cats {
                    let entry = c.entry(k.clone()).or_insert_with(|| Value::Object(Map::new()));
                    if let (Some(e), Some(d)) = (entry.as_object_mut(), v.as_object()) {
                        for (dk, dv) in d {
                            e.insert(dk.clone(), dv.clone());
                        }
                    }
                }
            });
        }
        if let Some(gone) = data.get("categories_removed").and_then(Value::as_array) {
            self.categories.update(|c| {
                for g in gone.iter().filter_map(Value::as_str) {
                    c.remove(g);
                }
            });
        }
        if let Some(tags) = data.get("tags").and_then(Value::as_array) {
            self.tags.update(|t| {
                for tag in tags.iter().filter_map(Value::as_str) {
                    if !t.iter().any(|x| x == tag) {
                        t.push(tag.to_owned());
                    }
                }
                t.sort_by_key(|x| x.to_lowercase());
            });
        }
        if let Some(gone) = data.get("tags_removed").and_then(Value::as_array) {
            self.tags.update(|t| t.retain(|x| !gone.iter().any(|g| g.as_str() == Some(x))));
        }
        if let Some(trackers) = data.get("trackers").and_then(Value::as_object) {
            self.trackers.update(|m| {
                for (url, hashes) in trackers {
                    let list = hashes.as_array().map(|a| a.iter().filter_map(|h| h.as_str().map(str::to_owned)).collect()).unwrap_or_default();
                    m.insert(url.clone(), list);
                }
            });
        }
        if let Some(gone) = data.get("trackers_removed").and_then(Value::as_array) {
            self.trackers.update(|m| {
                for g in gone.iter().filter_map(Value::as_str) {
                    m.remove(g);
                }
            });
        }
        if let Some(ss) = data.get("server_state").and_then(Value::as_object) {
            self.server.update(|s| {
                for (k, v) in ss {
                    s.insert(k.clone(), v.clone());
                }
            });
        }
        let (dl, ul) = self.server.with_untracked(|s| (f(s, "dl_info_speed"), f(s, "up_info_speed")));
        self.speeds.update(|q| {
            q.push_back((dl, ul));
            while q.len() > HISTORY {
                q.pop_front();
            }
        });
        self.loaded.set(true);
        self.tick.update(|t| *t += 1);
    }

    pub fn get(&self, hash: &str) -> Option<T> {
        self.torrents.with_untracked(|m| m.get(hash).map(|s| s.get_untracked()))
    }
}
