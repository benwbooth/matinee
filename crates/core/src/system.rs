//! Types for the System pages: settings, tags, history, tasks, health,
//! backups, logs and access tokens.

use serde::{Deserialize, Serialize};

/// How serious something is. Ordered so the worst of several wins with `max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warning,
    Error,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }

    pub fn parse(s: &str) -> Option<Level> {
        match s {
            "info" => Some(Level::Info),
            "warning" => Some(Level::Warning),
            "error" => Some(Level::Error),
            _ => None,
        }
    }
}

/// The kind of value a setting holds, with its limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SettingKind {
    Text,
    Number { min: i64, max: i64, unit: String },
    Toggle,
    Choice { options: Vec<(String, String)> },
    /// One entry per line.
    List,
    /// A password or key: never sent back; `value` is "set" or "".
    Secret,
}

/// A setting with its explanation and current value (`GET /api/settings`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub key: String,
    pub section: String,
    pub label: String,
    pub help: String,
    pub kind: SettingKind,
    pub default: serde_json::Value,
    pub value: serde_json::Value,
}

/// `PATCH /api/settings`: key → new value (`null` restores the default).
pub type SettingsUpdate = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub color: String,
}

/// `POST /api/tags`, `PATCH /api/tags/{id}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagInput {
    pub name: String,
    #[serde(default)]
    pub color: String,
}

/// One entry in the history log, also pushed live over `/api/events`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: i64,
    pub at: String,
    /// Dotted kind, e.g. `user.login`, `task.failed`, `health.changed`.
    pub kind: String,
    pub level: Level,
    /// The part of Matinee it came from: accounts, tasks, health, backups, settings...
    pub source: String,
    pub message: String,
    pub user_id: Option<i64>,
    pub user_name: Option<String>,
    #[serde(default)]
    pub data: serde_json::Value,
}

/// `GET /api/history` answer: newest first; pass `before` = last id for more.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryPage {
    pub events: Vec<Event>,
    pub more: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    Idle,
    Queued,
    Running,
}

/// A scheduled job (`GET /api/tasks`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskInfo {
    pub name: String,
    pub label: String,
    pub help: String,
    /// Seconds between runs; 0 = only when asked.
    pub interval_secs: u64,
    pub state: TaskState,
    pub started_at: Option<String>,
    pub last_finished_at: Option<String>,
    /// "ok", "failed" or "cancelled".
    pub last_result: Option<String>,
    pub last_message: Option<String>,
    pub last_duration_ms: Option<i64>,
    pub next_run_at: Option<String>,
}

/// One health check (`GET /api/health`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealthCheck {
    pub name: String,
    pub label: String,
    /// `info` means fine.
    pub level: Level,
    pub message: String,
    /// When it last changed level.
    pub since: String,
    pub checked_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealthReport {
    /// The worst level of all checks.
    pub level: Level,
    pub checks: Vec<HealthCheck>,
    /// Disks Matinee watches.
    pub disks: Vec<DiskUsage>,
    pub containers: Vec<ContainerState>,
    pub vpn: Option<VpnStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiskUsage {
    pub label: String,
    pub path: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerState {
    pub name: String,
    /// Docker's state: running, exited, restarting...
    pub state: String,
    /// Docker's status text, e.g. "Up 2 hours (healthy)".
    pub status: String,
}

/// What `pia-vpn` reports in its status file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VpnStatus {
    /// connecting, connected or down.
    pub state: String,
    pub server: Option<String>,
    pub region: Option<String>,
    pub port: Option<u16>,
    pub kill_switch_verified_at: Option<String>,
    pub updated_at: Option<String>,
    /// The address the VPN proxy reaches the internet from, when checked.
    pub exit_ip: Option<String>,
}

/// Is torrent traffic protected? `GET /api/health/vpn` (owner): the VPN,
/// its kill switch and forwarded port, and qBittorrent's side of it, each a
/// plain fact plus a headline and explanation for the indicator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TorrentVpn {
    /// Info = all good, Warning = protected but slower, Error = not protected
    /// or nothing downloads.
    pub level: Level,
    /// Short words for the indicator, e.g. "VPN on · port open".
    pub headline: String,
    /// A sentence or two in plain words for the tooltip.
    pub explanation: String,
    /// The tunnel is connected (and pia-vpn's status is fresh).
    pub vpn_up: bool,
    /// connecting, connected, down, or unknown.
    pub vpn_state: String,
    pub region: Option<String>,
    pub server: Option<String>,
    /// What the internet sees for torrent traffic (checked through the VPN).
    pub exit_ip: Option<String>,
    /// Two-letter country of the exit address, e.g. "CH".
    pub exit_country: Option<String>,
    pub exit_city: Option<String>,
    /// The exit address isn't this home's own address.
    pub ip_differs_from_home: Option<bool>,
    /// pia-vpn proved at connect that traffic outside the tunnel is blocked.
    pub kill_switch: bool,
    pub kill_switch_checked_at: Option<String>,
    /// The port PIA forwards to us.
    pub forwarded_port: Option<u16>,
    /// The port qBittorrent listens on.
    pub listen_port: Option<u16>,
    pub port_matches: bool,
    /// qBittorrent is bound to the VPN interface (tun0) only.
    pub bound_to_vpn: bool,
    /// qBittorrent's own word: connected (peers reach it), firewalled, disconnected.
    pub qbit_status: Option<String>,
    /// Peers can connect in (qBittorrent says "connected").
    pub connectable: bool,
    pub checked_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupFile {
    pub name: String,
    pub size_bytes: u64,
    pub created_at: String,
    /// scheduled, manual, uploaded or before-restore.
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    pub at: String,
    pub level: String,
    pub target: String,
    pub message: String,
}

/// An access token for scripts and widgets (the value is shown only once).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccessToken {
    pub id: i64,
    pub name: String,
    pub created_at: String,
    pub last_used: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewAccessToken {
    pub name: String,
}

/// `POST /api/me/tokens` answer: the only time the token itself is shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatedToken {
    pub token: AccessToken,
    pub secret: String,
}
