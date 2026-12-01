//! Switch over: points Sonarr's, Radarr's and Sportarr's indexers at Matinee's
//! own Torznab feeds instead of Prowlarr / Jackett (through debrid-cache-proxy),
//! adds the Matinee indexers they lack, and can switch them back.

use super::{feed_base, feed_key};
use crate::auth::Owner;
use crate::error::{bad, AppResult};
use crate::events::EventInput;
use crate::library::import::Arr;
use crate::AppState;
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use matinee_core::{ArrSwitch, Level};
use serde_json::{json, Value};
use sqlx::Row;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/indexers/arrs", get(preview))
        .route("/api/indexers/arrs/switch", post(switch))
        .route("/api/indexers/arrs/switch-back", post(switch_back))
}

const APPS: [(&str, &str, u32); 3] = [("sonarr", "Sonarr", 5000), ("radarr", "Radarr", 2000), ("sportarr", "Sportarr", 5000)];

/// "Jackett - The Pirate Bay (Prowlarr)" → "thepiratebay".
fn squash(name: &str) -> String {
    let n = name.trim();
    let n = n.strip_prefix("Jackett - ").unwrap_or(n);
    let n = n.trim_end_matches(" (Prowlarr)").trim_end_matches(" (Matinee)");
    n.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn field<'a>(ix: &'a Value, name: &str) -> Option<&'a Value> {
    ix.get("fields")?.as_array()?.iter().find(|f| f.get("name").and_then(Value::as_str) == Some(name))?.get("value")
}

fn set_field(ix: &mut Value, name: &str, value: Value) {
    if let Some(fields) = ix.get_mut("fields").and_then(Value::as_array_mut) {
        match fields.iter_mut().find(|f| f.get("name").and_then(Value::as_str) == Some(name)) {
            Some(f) => f["value"] = value,
            None => fields.push(json!({ "name": name, "value": value })),
        }
    }
}

fn feed_url_of(state: &AppState, id: i64) -> String {
    format!("{}/torznab/{id}/", feed_base(state))
}

/// Which Matinee indexer a feed in the app already points at, if any.
fn matinee_id_in(state: &AppState, ix: &Value) -> Option<i64> {
    let base = field(ix, "baseUrl")?.as_str()?;
    let prefix = format!("{}/torznab/", feed_base(state));
    base.strip_prefix(&prefix)?.trim_end_matches('/').parse().ok()
}

struct Mine {
    id: i64,
    name: String,
    cats: Vec<u32>,
    /// Its last search worked (only working ones are added to the apps).
    working: bool,
}

async fn mine(state: &AppState) -> AppResult<Vec<Mine>> {
    let rows = sqlx::query("SELECT id, name, definition, last_error IS NULL AS working FROM indexers WHERE enabled = 1").fetch_all(&state.db).await?;
    Ok(rows
        .iter()
        .map(|r| Mine {
            id: r.get("id"),
            name: r.get("name"),
            cats: state.indexers.get(&r.get::<String, _>("definition")).map(|d| d.top_categories()).unwrap_or_default(),
            working: r.get("working"),
        })
        .collect())
}

/// Plans (and with `apply`, makes) the change for one app.
async fn plan(state: &AppState, app: &str, label: &str, want_cat: u32, apply: bool) -> ArrSwitch {
    let mut out = ArrSwitch { app: label.into(), ..Default::default() };
    let arr = match Arr::new(state, app) {
        Ok(Some(a)) => a,
        Ok(None) => {
            out.error = Some(format!("{label} isn't set up in Matinee (System › Settings › Library)"));
            return out;
        }
        Err(e) => {
            out.error = Some(format!("{e:#}"));
            return out;
        }
    };
    let list = match arr.get("indexer").await {
        Ok(Value::Array(a)) => a,
        Ok(_) => Vec::new(),
        Err(e) => {
            out.error = Some(format!("{e:#}"));
            return out;
        }
    };
    let mine = match mine(state).await {
        Ok(m) => m,
        Err(_) => Vec::new(),
    };
    let key = feed_key(state);
    let mut covered: Vec<i64> = Vec::new();
    let mut template: Option<Value> = None;
    for ix in &list {
        let name = ix.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
        if ix.get("implementation").and_then(Value::as_str) != Some("Torznab") {
            out.left.push(format!("{name} (not a Torznab feed)"));
            continue;
        }
        template.get_or_insert_with(|| ix.clone());
        if let Some(mid) = matinee_id_in(state, ix) {
            covered.push(mid);
            continue; // already Matinee's
        }
        let Some(m) = mine.iter().find(|m| squash(&m.name) == squash(&name)) else {
            out.left.push(format!("{name} (no Matinee indexer by that name)"));
            continue;
        };
        covered.push(m.id);
        out.changed.push(format!("{name} → {} (Matinee)", m.name));
        if apply {
            let arr_id = ix.get("id").and_then(Value::as_i64).unwrap_or(0);
            let mut new = ix.clone();
            set_field(&mut new, "baseUrl", json!(feed_url_of(state, m.id)));
            set_field(&mut new, "apiPath", json!("/api"));
            set_field(&mut new, "apiKey", json!(key));
            new["name"] = json!(format!("{} (Matinee)", m.name));
            let saved = sqlx::query("INSERT INTO arr_switch (app, arr_indexer_id, before, matinee_indexer_id, added) VALUES (?, ?, ?, ?, 0) ON CONFLICT (app, arr_indexer_id) DO NOTHING")
                .bind(app)
                .bind(arr_id)
                .bind(ix.to_string())
                .bind(m.id)
                .execute(&state.db)
                .await;
            if let Err(e) = saved {
                out.error = Some(e.to_string());
                return out;
            }
            if let Err(e) = arr.put(&format!("indexer/{arr_id}?forceSave=true"), &new).await {
                out.error = Some(format!("{name}: {e:#}"));
                return out;
            }
        }
    }
    // Matinee indexers the app doesn't have yet (with the categories it uses).
    if let Some(t) = &template {
        for m in mine.iter().filter(|m| !covered.contains(&m.id) && (m.cats.is_empty() || m.cats.contains(&want_cat))) {
            if !m.working {
                out.left.push(format!("{} (not added: its last search failed)", m.name));
                continue;
            }
            out.added.push(format!("{} (Matinee)", m.name));
            if apply {
                let mut new = t.clone();
                if let Some(o) = new.as_object_mut() {
                    o.remove("id");
                }
                new["name"] = json!(format!("{} (Matinee)", m.name));
                set_field(&mut new, "baseUrl", json!(feed_url_of(state, m.id)));
                set_field(&mut new, "apiPath", json!("/api"));
                set_field(&mut new, "apiKey", json!(key));
                match arr.post("indexer?forceSave=true", &new).await {
                    Ok(v) => {
                        let arr_id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                        let _ = sqlx::query("INSERT OR REPLACE INTO arr_switch (app, arr_indexer_id, before, matinee_indexer_id, added) VALUES (?, ?, '{}', ?, 1)").bind(app).bind(arr_id).bind(m.id).execute(&state.db).await;
                    }
                    Err(e) => {
                        // The app checks a new feed itself (Radarr refuses one whose
                        // newest releases have no movies): leave that one out.
                        out.added.retain(|a| *a != format!("{} (Matinee)", m.name));
                        let why = e.to_string();
                        let why = why.split("\"errorMessage\": \"").nth(1).and_then(|x| x.split('"').next()).unwrap_or(&why).to_owned();
                        out.left.push(format!("{} (the app refused it: {why})", m.name));
                    }
                }
            }
        }
    }
    out
}

async fn preview(State(state): State<AppState>, _: Owner) -> AppResult<Json<Vec<ArrSwitch>>> {
    Ok(Json(switch_over(&state, false, None).await))
}

async fn switch(State(state): State<AppState>, Owner(owner): Owner) -> AppResult<Json<Vec<ArrSwitch>>> {
    Ok(Json(switch_over(&state, true, Some(owner.id)).await))
}

/// Plans (`apply` false) or makes the switch-over in all three apps.
pub async fn switch_over(state: &AppState, apply: bool, by: Option<i64>) -> Vec<ArrSwitch> {
    let mut out = Vec::new();
    for (app, label, cat) in APPS {
        out.push(plan(state, app, label, cat, apply).await);
    }
    if apply {
        let n: usize = out.iter().map(|a| a.changed.len() + a.added.len()).sum();
        let mut ev = EventInput::new("indexers.switched", Level::Info, "indexers", format!("Pointed {n} Sonarr/Radarr/Sportarr indexers at Matinee"));
        if let Some(b) = by {
            ev = ev.by(b);
        }
        state.events.emit(ev).await;
    }
    out
}

async fn switch_back(State(state): State<AppState>, Owner(owner): Owner) -> AppResult<Json<Vec<ArrSwitch>>> {
    Ok(Json(switch_back_all(&state, Some(owner.id)).await?))
}

/// Puts the apps' indexers back the way they were (Prowlarr's key restored).
pub async fn switch_back_all(state: &AppState, by: Option<i64>) -> AppResult<Vec<ArrSwitch>> {
    let prowlarr_key = crate::library::import::arr_key(&format!("{}/config.xml", state.settings.text("indexers.prowlarr_dir").trim_end_matches('/'))).ok();
    let mut out = Vec::new();
    for (app, label, _) in APPS {
        let mut r = ArrSwitch { app: label.into(), ..Default::default() };
        let rows: Vec<(i64, i64, String, bool)> = sqlx::query_as("SELECT id, arr_indexer_id, before, added FROM arr_switch WHERE app = ?").bind(app).fetch_all(&state.db).await?;
        if rows.is_empty() {
            out.push(r);
            continue;
        }
        let Some(arr) = Arr::new(state, app).map_err(|e| bad(format!("{e:#}")))? else {
            out.push(r);
            continue;
        };
        for (row_id, arr_id, before, added) in rows {
            let res = if added {
                arr.delete(&format!("indexer/{arr_id}")).await.map(|_| format!("removed #{arr_id}"))
            } else {
                let mut v: Value = serde_json::from_str(&before).unwrap_or(Value::Null);
                if let Some(k) = &prowlarr_key {
                    set_field(&mut v, "apiKey", json!(k));
                }
                let name = v.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
                arr.put(&format!("indexer/{arr_id}?forceSave=true"), &v).await.map(|_| name)
            };
            match res {
                Ok(name) => {
                    r.changed.push(name);
                    sqlx::query("DELETE FROM arr_switch WHERE id = ?").bind(row_id).execute(&state.db).await?;
                }
                Err(e) => r.error = Some(format!("{e:#}")),
            }
        }
        out.push(r);
    }
    let mut ev = EventInput::new("indexers.switched_back", Level::Info, "indexers", "Pointed Sonarr/Radarr/Sportarr back at their old indexers");
    if let Some(b) = by {
        ev = ev.by(b);
    }
    state.events.emit(ev).await;
    Ok(out)
}
