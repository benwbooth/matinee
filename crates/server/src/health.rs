//! Health checks, run every minute by the scheduler. Each check reports a
//! level and a plain-language message; a change of level goes into the
//! history log (and later notifications). The Status page and
//! `update-containers.py --check` read the same report.

use crate::AppState;
use crate::auth::User;
use crate::error::{AppError, AppResult};
use crate::events::EventInput;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, TimeDelta, Utc};
use matinee_core::{ContainerState, DiskUsage, HealthCheck, HealthReport, Level, Role, TorrentVpn, VpnStatus};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// How often the VPN proxy is tried (it makes a real request through the VPN).
const PROXY_EVERY: TimeDelta = TimeDelta::minutes(10);
/// pia-vpn rewrites its status at least every port bind (15 minutes).
const VPN_STATUS_STALE: TimeDelta = TimeDelta::minutes(20);

#[derive(Default)]
struct Inner {
    checks: Vec<HealthCheck>,
    disks: Vec<DiskUsage>,
    containers: Vec<ContainerState>,
    vpn: Option<VpnStatus>,
    proxy_checked: Option<(DateTime<Utc>, Result<ExitInfo, String>)>,
    /// This home's own public address (checked directly, with the proxy check).
    home_ip: Option<String>,
}

/// Where the VPN proxy (and so qBittorrent, in the same network namespace)
/// meets the internet.
#[derive(Clone, Debug, Default)]
struct ExitInfo {
    ip: String,
    country: Option<String>,
    city: Option<String>,
}

#[derive(Clone, Default)]
pub struct Health {
    inner: Arc<Mutex<Inner>>,
}

impl Health {
    pub fn report(&self) -> HealthReport {
        let inner = self.inner.lock().unwrap();
        HealthReport {
            level: inner.checks.iter().map(|c| c.level).max().unwrap_or(Level::Info),
            checks: inner.checks.clone(),
            disks: inner.disks.clone(),
            containers: inner.containers.clone(),
            vpn: inner.vpn.clone(),
        }
    }
}

struct Outcome {
    name: &'static str,
    label: &'static str,
    level: Level,
    message: String,
}

fn ok(name: &'static str, label: &'static str, message: impl Into<String>) -> Outcome {
    Outcome { name, label, level: Level::Info, message: message.into() }
}
fn warn(name: &'static str, label: &'static str, message: impl Into<String>) -> Outcome {
    Outcome { name, label, level: Level::Warning, message: message.into() }
}
fn err(name: &'static str, label: &'static str, message: impl Into<String>) -> Outcome {
    Outcome { name, label, level: Level::Error, message: message.into() }
}

pub fn human_bytes(n: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1000.0 && i < units.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 { format!("{n} B") } else { format!("{v:.1} {}", units[i]) }
}

fn disk(label: &str, path: &str) -> Option<DiskUsage> {
    let st = rustix::fs::statvfs(path).ok()?;
    Some(DiskUsage {
        label: label.into(),
        path: path.into(),
        total_bytes: st.f_blocks * st.f_frsize,
        free_bytes: st.f_bavail * st.f_frsize,
    })
}

/// Whether `path` is a mount point of its own (not just a folder on the root
/// file system, which is what a missing drive looks like).
pub fn is_mount_point(path: &str) -> bool {
    let trimmed = path.trim_end_matches('/');
    let path = if trimmed.is_empty() { "/" } else { trimmed };
    std::fs::read_to_string("/proc/self/mountinfo")
        .map(|info| info.lines().any(|l| l.split(' ').nth(4) == Some(path)))
        .unwrap_or(false)
}

fn check_media(state: &AppState, disks: &mut Vec<DiskUsage>) -> Vec<Outcome> {
    let path = state.settings.text("health.media_path");
    let mut out = Vec::new();
    let mounted = Path::new(&path).is_dir() && is_mount_point(&path);
    let has_files = std::fs::read_dir(&path).map(|mut d| d.next().is_some()).unwrap_or(false);
    if !mounted || !has_files {
        out.push(err(
            "media_mount",
            "Media drive",
            format!("{path} isn't mounted (or is empty). Nothing will be scanned or cleaned up until it's back."),
        ));
        return out;
    }
    out.push(ok("media_mount", "Media drive", format!("{path} is mounted")));
    if let Some(d) = disk("Media drive", &path) {
        let pct = if d.total_bytes > 0 { d.free_bytes as f64 * 100.0 / d.total_bytes as f64 } else { 0.0 };
        let min = state.settings.number("health.min_free_percent") as f64;
        let text = format!("{} free of {} ({pct:.0}%)", human_bytes(d.free_bytes), human_bytes(d.total_bytes));
        out.push(if pct < min / 2.0 {
            err("media_space", "Media free space", format!("{text}, below half the {min:.0}% floor"))
        } else if pct < min {
            warn("media_space", "Media free space", format!("{text}, below the {min:.0}% floor"))
        } else {
            ok("media_space", "Media free space", text)
        });
        disks.push(d);
    }
    out
}

fn check_data_dir(state: &AppState, disks: &mut Vec<DiskUsage>) -> Outcome {
    let dir = state.config.data_dir.to_string_lossy().into_owned();
    match disk("Matinee data", &dir) {
        Some(d) => {
            let text = format!("{} free", human_bytes(d.free_bytes));
            let out = if d.free_bytes < 1_000_000_000 {
                err("data_space", "Matinee data", format!("{text}; below 1 GB the database can't grow"))
            } else if d.free_bytes < 5_000_000_000 {
                warn("data_space", "Matinee data", format!("{text}; getting low"))
            } else {
                ok("data_space", "Matinee data", text)
            };
            disks.push(d);
            out
        }
        None => err("data_space", "Matinee data", format!("Can't read {dir}")),
    }
}

#[derive(Deserialize)]
struct StatusFile {
    state: String,
    server: Option<String>,
    region: Option<String>,
    port: Option<u16>,
    kill_switch_verified_at: Option<String>,
    updated_at: Option<String>,
}

fn read_vpn_status(dir: &str) -> Option<VpnStatus> {
    let file: StatusFile = serde_json::from_str(&std::fs::read_to_string(Path::new(dir).join("status.json")).ok()?).ok()?;
    Some(VpnStatus {
        state: file.state,
        server: file.server,
        region: file.region,
        port: file.port,
        kill_switch_verified_at: file.kill_switch_verified_at,
        updated_at: file.updated_at,
        exit_ip: None,
    })
}

fn age(ts: Option<&str>) -> Option<TimeDelta> {
    ts.and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| Utc::now() - t.with_timezone(&Utc))
}

fn check_vpn(state: &AppState) -> (Vec<Outcome>, Option<VpnStatus>) {
    let dir = state.settings.text("vpn.status_dir");
    let Some(status) = read_vpn_status(&dir) else {
        // Older pia-vpn images only write the forwarded port.
        let port = std::fs::read_to_string(Path::new(&dir).join("forwarded_port")).unwrap_or_default();
        let port = port.trim();
        return (
            vec![if port.is_empty() || port == "0" {
                err("vpn", "VPN", format!("No VPN status in {dir}: the tunnel is down or the folder isn't mounted"))
            } else {
                warn("vpn", "VPN", format!("Forwarded port {port}, but pia-vpn doesn't report its kill switch (update its image)"))
            }],
            None,
        );
    };
    let mut out = Vec::new();
    let stale = age(status.updated_at.as_deref()).is_none_or(|a| a > VPN_STATUS_STALE);
    out.push(match status.state.as_str() {
        _ if stale => err("vpn", "VPN", "pia-vpn hasn't updated its status for over 20 minutes"),
        "connected" => ok(
            "vpn",
            "VPN",
            format!(
                "Connected to {}{}",
                status.region.clone().unwrap_or_else(|| "PIA".into()),
                status.server.as_ref().map(|s| format!(" ({s})")).unwrap_or_default()
            ),
        ),
        "connecting" => warn("vpn", "VPN", "Connecting; downloads and indexers wait until it's up"),
        other => err("vpn", "VPN", format!("Tunnel is {other}; downloads and indexers are stopped by the kill switch")),
    });
    if !stale && status.state == "connected" {
        out.push(match &status.kill_switch_verified_at {
            Some(_) => ok("kill_switch", "Kill switch", "Traffic outside the tunnel is blocked (checked at connect)"),
            None => err("kill_switch", "Kill switch", "pia-vpn didn't confirm its kill switch"),
        });
        out.push(match status.port {
            Some(p) if p > 0 => ok("vpn_port", "Forwarded port", format!("Port {p} forwarded for incoming peers")),
            _ => warn("vpn_port", "Forwarded port", "No forwarded port yet; torrents connect more slowly"),
        });
    }
    (out, Some(status))
}

async fn check_proxy(state: &AppState) -> (Outcome, Option<String>) {
    let previous = state.health.inner.lock().unwrap().proxy_checked.clone();
    let result = match previous {
        Some((at, r)) if Utc::now() - at < PROXY_EVERY => r,
        _ => {
            let proxy = state.settings.text("vpn.proxy_url");
            let (r, home) = tokio::join!(proxy_exit(&proxy), home_ip());
            let mut inner = state.health.inner.lock().unwrap();
            inner.proxy_checked = Some((Utc::now(), r.clone()));
            if home.is_some() {
                inner.home_ip = home;
            }
            r
        }
    };
    let home = state.health.inner.lock().unwrap().home_ip.clone();
    match result {
        Ok(e) if home.as_deref() == Some(e.ip.as_str()) => (
            err("vpn_proxy", "VPN proxy", format!("Traffic through the VPN comes out at this home's own address {}: the VPN isn't hiding it", e.ip)),
            Some(e.ip),
        ),
        Ok(e) => {
            let place = match (&e.city, &e.country) {
                (Some(c), Some(k)) => format!(" ({c}, {k})"),
                (None, Some(k)) => format!(" ({k})"),
                _ => String::new(),
            };
            (ok("vpn_proxy", "VPN proxy", format!("Working; the internet sees {}{place}", e.ip)), Some(e.ip))
        }
        Err(e) => (err("vpn_proxy", "VPN proxy", format!("Not working: {e}. Indexer searches will fail")), None),
    }
}

/// Is the VPN proxy working right now? (Rechecked at most every 2 minutes.)
pub async fn proxy_works(state: &AppState) -> bool {
    let previous = state.health.inner.lock().unwrap().proxy_checked.clone();
    match previous {
        Some((at, r)) if Utc::now() - at < TimeDelta::minutes(2) => r.is_ok(),
        _ => {
            let r = proxy_exit(&state.settings.text("vpn.proxy_url")).await;
            let ok = r.is_ok();
            state.health.inner.lock().unwrap().proxy_checked = Some((Utc::now(), r));
            ok
        }
    }
}

/// Indexers: none on, some resting after failures, some failing for hours.
async fn check_indexers(state: &AppState) -> Vec<Outcome> {
    let rows: Vec<(String, bool, Option<String>, Option<String>, i64)> =
        sqlx::query_as("SELECT name, enabled, disabled_until, failing_since, long_fail_told FROM indexers ORDER BY name").fetch_all(&state.db).await.unwrap_or_default();
    let now = Utc::now();
    let on: Vec<_> = rows.iter().filter(|r| r.1).collect();
    let mut out = Vec::new();
    if on.is_empty() {
        out.push(err("indexers", "Indexers", "No indexers are switched on: nothing can be searched (System › Indexers)"));
        return out;
    }
    let since = |t: &Option<String>| t.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| now - t.with_timezone(&Utc));
    let long: Vec<&String> = on.iter().filter(|r| since(&r.3).is_some_and(|d| d > TimeDelta::hours(6))).map(|r| &r.0).collect();
    let resting: Vec<&String> = on.iter().filter(|r| r.2.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).is_some_and(|t| t.with_timezone(&Utc) > now)).map(|r| &r.0).collect();
    let join = |v: &[&String]| v.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
    out.push(if !long.is_empty() {
        err("indexers", "Indexers", format!("Not working for more than 6 hours: {}", join(&long)))
    } else if !resting.is_empty() {
        warn("indexers", "Indexers", format!("Resting after failures: {} ({} of {} working)", join(&resting), on.len() - resting.len(), on.len()))
    } else {
        ok("indexers", "Indexers", format!("{} switched on, all working", on.len()))
    });
    // Tell the owner once per long outage.
    for r in on.iter().filter(|r| r.4 == 0 && since(&r.3).is_some_and(|d| d > TimeDelta::hours(6))) {
        let _ = sqlx::query("UPDATE indexers SET long_fail_told = 1 WHERE name = ?").bind(&r.0).execute(&state.db).await;
        let owners: Vec<i64> = sqlx::query_scalar("SELECT id FROM users WHERE role = 'owner' AND disabled = 0").fetch_all(&state.db).await.unwrap_or_default();
        crate::notify::send(
            state,
            &owners,
            "health",
            &crate::notify::Payload { title: format!("{} isn't working", r.0), body: "It has failed for more than 6 hours. Matinee keeps trying; check it in System › Indexers.".into(), tag: Some(format!("indexer-{}", r.0)), ..Default::default() },
        )
        .await;
    }
    out
}

/// The exit address (and its place) through the VPN proxy: ipinfo.io, or
/// just the address from ipify when ipinfo doesn't answer.
async fn proxy_exit(proxy: &str) -> Result<ExitInfo, String> {
    let client = reqwest::Client::builder()
        .proxy(reqwest::Proxy::all(proxy).map_err(|e| e.to_string())?)
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let info: Option<Value> = async { client.get("https://ipinfo.io/json").send().await.ok()?.error_for_status().ok()?.json().await.ok() }.await;
    let field = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    if let Some(ip) = info.as_ref().and_then(|v| field(v, "ip")) {
        let v = info.as_ref().unwrap();
        return Ok(ExitInfo { ip, country: field(v, "country"), city: field(v, "city") });
    }
    let ip = client
        .get("https://api.ipify.org")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| if e.is_timeout() { "timed out".into() } else { e.without_url().to_string() })?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    Ok(ExitInfo { ip: ip.trim().to_owned(), ..Default::default() })
}

/// This home's own public address (directly, not through the VPN), to make
/// sure the VPN's exit isn't it.
async fn home_ip() -> Option<String> {
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).build().ok()?;
    let ip = client.get("https://api.ipify.org").send().await.ok()?.error_for_status().ok()?.text().await.ok()?;
    Some(ip.trim().to_owned()).filter(|s| !s.is_empty())
}

#[derive(Deserialize)]
struct DockerContainer {
    #[serde(rename = "Names")]
    names: Vec<String>,
    #[serde(rename = "State")]
    state: String,
    #[serde(rename = "Status")]
    status: String,
}

async fn check_containers(state: &AppState) -> (Outcome, Vec<ContainerState>) {
    let wanted = state.settings.list("health.containers");
    if wanted.is_empty() {
        return (ok("containers", "Containers", "None watched"), Vec::new());
    }
    let url = format!("{}/containers/json?all=1", state.settings.text("health.docker_url").trim_end_matches('/'));
    let found: Result<Vec<DockerContainer>, String> = async {
        reqwest::Client::new()
            .get(&url)
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.without_url().to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())
    }
    .await;
    let found = match found {
        Ok(f) => f,
        Err(e) => return (warn("containers", "Containers", format!("Can't ask Docker ({e})")), Vec::new()),
    };
    let mut states = Vec::new();
    let mut problems = Vec::new();
    for name in &wanted {
        let c = found.iter().find(|c| c.names.iter().any(|n| n.trim_start_matches('/') == name));
        let (st, status) = match c {
            Some(c) => (c.state.clone(), c.status.clone()),
            None => ("missing".to_owned(), "Not found".to_owned()),
        };
        if st != "running" || status.contains("unhealthy") || status.contains("Restarting") {
            problems.push(format!("{name}: {status}"));
        }
        states.push(ContainerState { name: name.clone(), state: st, status });
    }
    let outcome = if problems.is_empty() {
        ok("containers", "Containers", format!("All {} running", wanted.len()))
    } else {
        err("containers", "Containers", problems.join("; "))
    };
    (outcome, states)
}

fn check_qbit(state: &AppState, vpn_port: Option<u16>) -> Vec<Outcome> {
    use crate::qbit::{num, text};
    let snap = state.qbit.snapshot();
    if !snap.connected {
        return vec![err(
            "qbit",
            "qBittorrent",
            format!("Can't reach it: {}", snap.error.unwrap_or_else(|| "not connected yet".into())),
        )];
    }
    let mut out = Vec::new();
    let ss = &snap.server_state;
    let version = snap.version.clone().unwrap_or_default();
    out.push(match text(ss, "connection_status").as_str() {
        "connected" => ok("qbit", "qBittorrent", format!("Connected {version} · {} torrents · {} DHT nodes", snap.torrents.len(), num(ss, "dht_nodes"))),
        "firewalled" => warn("qbit", "qBittorrent", "Firewalled: peers can't connect in, so downloads are slower. Check the forwarded port."),
        other => err("qbit", "qBittorrent", format!("Not connected to the network ({other})")),
    });
    let prefs = &snap.preferences;
    if prefs.is_empty() {
        return out;
    }
    let listen = num(prefs, "listen_port") as u16;
    out.push(match vpn_port {
        Some(p) if p == listen => ok("qbit_port", "qBittorrent port", format!("Listening on the forwarded port {p}")),
        Some(p) => warn("qbit_port", "qBittorrent port", format!("Listening on {listen}, but the VPN forwards {p}; the port updater should fix this within a minute")),
        None => ok("qbit_port", "qBittorrent port", format!("Listening on {listen}")),
    });
    let iface = text(prefs, "current_network_interface");
    out.push(if iface == "tun0" {
        ok("qbit_bind", "qBittorrent VPN binding", "Bound to the VPN interface (tun0)")
    } else {
        err("qbit_bind", "qBittorrent VPN binding", format!("Bound to {}; it must be tun0 so a dropped tunnel stops it", if iface.is_empty() { "any interface" } else { &iface }))
    });
    let limits_on = prefs.get("max_ratio_enabled").and_then(Value::as_bool).unwrap_or(false)
        || prefs.get("max_seeding_time_enabled").and_then(Value::as_bool).unwrap_or(false)
        || prefs.get("max_inactive_seeding_time_enabled").and_then(Value::as_bool).unwrap_or(false);
    // 1 = remove torrent, 3 = remove torrent and its files.
    let action = num(prefs, "max_ratio_act") as i64;
    out.push(if limits_on && (action == 1 || action == 3) {
        warn("qbit_share", "qBittorrent seeding limits", "qBittorrent removes torrents itself when a seeding limit is reached; set the action to Stop so only Matinee's cleanup decides")
    } else {
        ok("qbit_share", "qBittorrent seeding limits", if limits_on { "Limits stop torrents; nothing is removed behind Matinee's back" } else { "No global seeding limits" })
    });
    out
}

async fn check_premiumize(state: &AppState) -> Option<Outcome> {
    let key = crate::debrid::key(state);
    if key.is_empty() {
        return None;
    }
    let cached = state.debrid.account.lock().unwrap().clone();
    let result = match cached {
        Some((at, r)) if at.elapsed() < std::time::Duration::from_secs(600) => r,
        _ => {
            let r = state.debrid.api.account(&key).await.map_err(|e| e.to_string());
            *state.debrid.account.lock().unwrap() = Some((std::time::Instant::now(), r.clone()));
            r
        }
    };
    Some(match result {
        Err(e) => err("premiumize", "Premiumize", e),
        Ok(a) => {
            let days = a.premium_until.map(|t| (t - Utc::now().timestamp() as f64) / 86400.0);
            let fair = a.limit_used.unwrap_or(0.0) * 100.0;
            match days {
                Some(d) if d < 0.0 => err("premiumize", "Premiumize", "The subscription has run out"),
                Some(d) if d < 7.0 => warn("premiumize", "Premiumize", format!("The subscription ends in {d:.0} days")),
                _ if fair > 90.0 => warn("premiumize", "Premiumize", format!("{fair:.0}% of the fair-use allowance used")),
                Some(d) => ok("premiumize", "Premiumize", format!("Premium for {d:.0} more days · {fair:.0}% fair use")),
                None => ok("premiumize", "Premiumize", "Signed in"),
            }
        }
    })
}

fn check_backups(state: &AppState) -> Outcome {
    let every = TimeDelta::hours(state.settings.number("backup.every_hours").max(1));
    match crate::backup::newest(state) {
        Some(at) if Utc::now() - at > every * 2 + TimeDelta::hours(1) => {
            warn("backups", "Backups", format!("Last backup was {}", at.format("%b %-d %H:%M UTC")))
        }
        Some(at) => ok("backups", "Backups", format!("Last backup {}", at.format("%b %-d %H:%M UTC"))),
        None => warn("backups", "Backups", "No backups yet"),
    }
}

/// The janitor's probe: the clean-up ran, worked, and isn't stuck (3 hours).
async fn check_cleanup(state: &AppState) -> Outcome {
    if !state.settings.bool("cleanup.enabled") && !state.settings.bool("cleanup.emergency") {
        return ok("cleanup", "Clean-up", "Off");
    }
    match crate::retention::latest(state).await {
        Ok(Some(r)) if !r.ok => err("cleanup", "Clean-up", format!("Last pass failed: {}", r.error.unwrap_or_default())),
        Ok(Some(r)) if r.short => err("cleanup", "Clean-up", "The media drive is below its free-space floor and nothing else may be deleted"),
        Ok(Some(r)) => {
            let at = r.finished_at.as_deref().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&Utc));
            match at {
                Some(at) if Utc::now() - at > TimeDelta::hours(3) => warn("cleanup", "Clean-up", format!("Hasn't run since {}", at.format("%b %-d %H:%M UTC"))),
                _ => ok("cleanup", "Clean-up", if r.dry_run { format!("Practice run: {} would go", r.queue.len()) } else { format!("Working; {} deleted last pass", r.deleted) }),
            }
        }
        Ok(None) => ok("cleanup", "Clean-up", "Hasn't run yet"),
        Err(e) => warn("cleanup", "Clean-up", e.to_string()),
    }
}

fn check_tasks(state: &AppState) -> Outcome {
    let failed: Vec<String> = state
        .scheduler
        .failures()
        .into_iter()
        .filter(|(label, _)| *label != "Check health")
        .map(|(label, msg)| format!("{label}: {msg}"))
        .collect();
    if failed.is_empty() { ok("tasks", "Tasks", "No failures") } else { warn("tasks", "Tasks", failed.join("; ")) }
}

/// Run every check and record the result. Called by the `health` task.
pub async fn run(state: &AppState) -> anyhow::Result<String> {
    let mut outcomes = Vec::new();
    let mut disks = Vec::new();
    outcomes.push(match sqlx::query("SELECT 1").execute(&state.db).await {
        Ok(_) => ok("database", "Database", "Working"),
        Err(e) => err("database", "Database", e.to_string()),
    });
    outcomes.extend(check_media(state, &mut disks));
    outcomes.push(check_data_dir(state, &mut disks));
    let (vpn_outcomes, mut vpn) = check_vpn(state);
    outcomes.extend(vpn_outcomes);
    let (proxy, exit_ip) = check_proxy(state).await;
    outcomes.push(proxy);
    if let Some(v) = vpn.as_mut() {
        v.exit_ip = exit_ip;
    }
    outcomes.extend(check_qbit(state, vpn.as_ref().and_then(|v| v.port)));
    let (containers_outcome, containers) = check_containers(state).await;
    outcomes.push(containers_outcome);
    outcomes.extend(check_premiumize(state).await);
    if let Some(g) = state.downloads.control.lock().unwrap().guard.clone() {
        outcomes.push(err("space_guard", "Downloads", g));
    }
    outcomes.extend(check_indexers(state).await);
    outcomes.push(match crate::notify::LAST_FAILURE.lock().unwrap().clone() {
        Some((at, why)) if Utc::now() - at < TimeDelta::days(1) => warn("notifications", "Notifications", format!("Sending failed at {}: {why}", at.format("%H:%M"))),
        _ => ok("notifications", "Notifications", "Working"),
    });
    outcomes.push(check_backups(state));
    outcomes.push(check_cleanup(state).await);
    outcomes.push(check_tasks(state));

    let now = Utc::now().to_rfc3339();
    let mut changes = Vec::new();
    let (worst, problems) = {
        let mut inner = state.health.inner.lock().unwrap();
        let checks: Vec<HealthCheck> = outcomes
            .into_iter()
            .map(|o| {
                let before = inner.checks.iter().find(|c| c.name == o.name);
                let since = match before {
                    Some(b) if b.level == o.level => b.since.clone(),
                    _ => now.clone(),
                };
                let first = before.is_none();
                // Report a change of level, and anything wrong at startup.
                if before.is_some_and(|b| b.level != o.level) || (first && o.level > Level::Info) {
                    changes.push((o.label, before.map(|b| b.level), o.level, o.message.clone(), o.name));
                }
                HealthCheck { name: o.name.into(), label: o.label.into(), level: o.level, message: o.message, since, checked_at: now.clone() }
            })
            .collect();
        let worst = checks.iter().map(|c| c.level).max().unwrap_or(Level::Info);
        let problems = checks.iter().filter(|c| c.level > Level::Info).count();
        inner.checks = checks;
        inner.disks = disks;
        inner.containers = containers;
        inner.vpn = vpn;
        (worst, problems)
    };
    {
        for (label, before, after, message, name) in changes {
            let text = match (before, after) {
                (_, Level::Info) => format!("{label} is fine again: {message}"),
                _ => format!("{label}: {message}"),
            };
            // Problems and their fixes reach the owner's devices (not the startup report of fine checks).
            if after >= Level::Error || (after == Level::Info && before.is_some_and(|b| b >= Level::Error)) {
                let owners: Vec<i64> = sqlx::query_scalar("SELECT id FROM users WHERE role = 'owner' AND disabled = 0").fetch_all(&state.db).await.unwrap_or_default();
                crate::notify::send(state, &owners, "health", &crate::notify::Payload { title: format!("Matinee: {label}"), body: text.clone(), tag: Some(format!("health-{name}")), ..Default::default() }).await;
            }
            state
                .events
                .emit(
                    EventInput::new("health.changed", if after == Level::Info { Level::Info } else { after }, "health", text)
                        .data(json!({ "check": name, "from": before.map(Level::as_str), "to": after.as_str() })),
                )
                .await;
        }
        Ok(match (worst, problems) {
            (Level::Info, _) => "Everything is fine".into(),
            (_, n) => format!("{n} problem{}", if n == 1 { "" } else { "s" }),
        })
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/health", get(report)).route("/api/health/summary", get(summary)).route("/api/health/vpn", get(torrent_vpn))
}

/// The full report: the owner, or an access token of the owner's (for the updater).
async fn report(State(state): State<AppState>, user: User) -> AppResult<Json<HealthReport>> {
    if user.role != Role::Owner {
        return Err(AppError::Forbidden);
    }
    Ok(Json(state.health.report()))
}

/// Is torrent traffic protected? The VPN's last status (from the health
/// run) and qBittorrent's side right now. Owner only, like Downloads.
async fn torrent_vpn(State(state): State<AppState>, user: User) -> AppResult<Json<TorrentVpn>> {
    if user.role != Role::Owner {
        return Err(AppError::Forbidden);
    }
    Ok(Json(torrent_vpn_now(&state)))
}

pub fn torrent_vpn_now(state: &AppState) -> TorrentVpn {
    use crate::qbit::{num, text};
    let (vpn, exit, home, checked_at) = {
        let inner = state.health.inner.lock().unwrap();
        let exit = inner.proxy_checked.as_ref().and_then(|(_, r)| r.as_ref().ok().cloned());
        let checked = inner.checks.iter().find(|c| c.name == "vpn").map(|c| c.checked_at.clone());
        (inner.vpn.clone(), exit, inner.home_ip.clone(), checked)
    };
    // Read the status file afresh too, so the indicator follows a dropped
    // tunnel within seconds rather than at the next health run.
    let vpn = read_vpn_status(&state.settings.text("vpn.status_dir")).or(vpn);
    let stale = vpn.as_ref().is_none_or(|v| age(v.updated_at.as_deref()).is_none_or(|a| a > VPN_STATUS_STALE));
    let vpn_state = vpn.as_ref().map(|v| v.state.clone()).unwrap_or_else(|| "unknown".into());
    let vpn_up = !stale && vpn_state == "connected";
    let kill_switch = vpn.as_ref().is_some_and(|v| v.kill_switch_verified_at.is_some()) && vpn_up;
    let forwarded_port = vpn.as_ref().and_then(|v| v.port).filter(|p| *p > 0).filter(|_| vpn_up);

    let snap = state.qbit.snapshot();
    let qbit_status = snap.connected.then(|| text(&snap.server_state, "connection_status")).filter(|s| !s.is_empty());
    let listen_port = (!snap.preferences.is_empty()).then(|| num(&snap.preferences, "listen_port") as u16).filter(|p| *p > 0);
    let bound_to_vpn = text(&snap.preferences, "current_network_interface") == "tun0";
    let port_matches = forwarded_port.is_some() && forwarded_port == listen_port;
    let connectable = qbit_status.as_deref() == Some("connected");
    let ip_differs_from_home = match (&exit, &home) {
        (Some(e), Some(h)) => Some(&e.ip != h),
        _ => None,
    };
    let place = exit.as_ref().and_then(|e| e.country.clone()).or_else(|| vpn.as_ref().and_then(|v| v.region.clone()));

    let (level, headline, explanation) = if !vpn_up {
        (
            Level::Error,
            match vpn_state.as_str() {
                "connecting" => "VPN connecting".to_owned(),
                _ => "VPN down".to_owned(),
            },
            "The VPN tunnel isn't up, so the kill switch is holding all torrent traffic back: nothing downloads or uploads until it reconnects (it retries by itself). Your home address is never used.".to_owned(),
        )
    } else if ip_differs_from_home == Some(false) {
        (Level::Error, "VPN not hiding you".into(), "Torrent traffic is coming out at this home's own internet address. Stop downloads and check the pia-vpn container.".into())
    } else if !kill_switch || !bound_to_vpn {
        (
            Level::Error,
            "Kill switch not confirmed".into(),
            if !kill_switch {
                "The VPN is up, but it didn't prove that traffic outside the tunnel is blocked. Restart the pia-vpn container.".into()
            } else {
                "qBittorrent isn't tied to the VPN connection (tun0). Set Options › Advanced › Network interface to tun0.".into()
            },
        )
    } else if forwarded_port.is_none() {
        (Level::Warning, "VPN on · no open port".into(), "Downloads are protected by the VPN, but no port is forwarded yet, so other people can't connect to you and torrents may be slower.".into())
    } else if !port_matches {
        (
            Level::Warning,
            "VPN on · port mismatch".into(),
            format!(
                "Downloads are protected, but qBittorrent listens on {} while the VPN forwards {}. The port updater fixes this within a minute.",
                listen_port.map(|p| p.to_string()).unwrap_or_else(|| "an unknown port".into()),
                forwarded_port.unwrap_or_default()
            ),
        )
    } else if !connectable {
        (
            Level::Warning,
            "VPN on · port not reachable".into(),
            format!("Downloads are protected and port {} is forwarded, but qBittorrent says it's {}: other people can't reach it yet.", forwarded_port.unwrap_or_default(), qbit_status.clone().unwrap_or_else(|| "not reachable".into())),
        )
    } else {
        (
            Level::Info,
            "VPN on · port open".into(),
            format!(
                "Every torrent goes through the VPN{}{}. If the VPN drops, the kill switch stops all torrent traffic. Port {} is forwarded, so other people can connect to you for faster downloads.",
                place.as_ref().map(|p| format!(" ({p})")).unwrap_or_default(),
                exit.as_ref().map(|e| format!(" and the internet sees {}, not your home", e.ip)).unwrap_or_default(),
                forwarded_port.unwrap_or_default()
            ),
        )
    };
    TorrentVpn {
        level,
        headline,
        explanation,
        vpn_up,
        vpn_state,
        region: vpn.as_ref().and_then(|v| v.region.clone()),
        server: vpn.as_ref().and_then(|v| v.server.clone()),
        exit_ip: exit.as_ref().map(|e| e.ip.clone()),
        exit_country: exit.as_ref().and_then(|e| e.country.clone()),
        exit_city: exit.as_ref().and_then(|e| e.city.clone()),
        ip_differs_from_home,
        kill_switch,
        kill_switch_checked_at: vpn.as_ref().and_then(|v| v.kill_switch_verified_at.clone()),
        forwarded_port,
        listen_port,
        port_matches,
        bound_to_vpn,
        qbit_status,
        connectable,
        checked_at,
    }
}

/// Just the overall level and which checks aren't fine; no details. For
/// container health checks and the Hearth widget before sign-in.
async fn summary(State(state): State<AppState>) -> Json<serde_json::Value> {
    let r = state.health.report();
    Json(json!({
        "level": r.level,
        "problems": r.checks.iter().filter(|c| c.level > Level::Info).map(|c| &c.name).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_read_well() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1_500_000), "1.5 MB");
        assert_eq!(human_bytes(18_200_000_000_000), "18.2 TB");
    }

    #[test]
    fn root_is_a_mount_point_and_a_plain_folder_is_not() {
        assert!(is_mount_point("/"));
        let dir = tempfile::tempdir().unwrap();
        // tmpfs may mount /tmp, but never a fresh folder inside it.
        assert!(!is_mount_point(&dir.path().join("x").to_string_lossy()));
    }
}
