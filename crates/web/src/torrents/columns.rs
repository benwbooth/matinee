//! Every column qBittorrent's list has, with how to show and sort it. Which
//! ones are shown, their order and widths are kept per browser.

use super::format::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Right,
}

pub struct Column {
    pub id: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
    pub width: u32,
    pub align: Align,
    pub shown: bool,
}

const fn col(id: &'static str, label: &'static str, tip: &'static str, width: u32, align: Align, shown: bool) -> Column {
    Column { id, label, tip, width, align, shown }
}

use Align::{Left, Right};

pub const COLUMNS: &[Column] = &[
    col("priority", "#", "Queue position (when queueing is on)", 44, Right, false),
    col("name", "Name", "Torrent name", 380, Left, true),
    col("size", "Size", "Size of the files selected for download", 90, Right, true),
    col("total_size", "Total size", "Size of every file in the torrent", 90, Right, false),
    col("progress", "Progress", "How much is downloaded", 150, Left, true),
    col("state", "Status", "What it's doing", 140, Left, true),
    col("num_seeds", "Seeds", "Seeds connected (in the swarm)", 80, Right, true),
    col("num_leechs", "Peers", "Peers connected (in the swarm)", 80, Right, true),
    col("dlspeed", "Down", "Download speed", 95, Right, true),
    col("upspeed", "Up", "Upload speed", 95, Right, true),
    col("eta", "ETA", "Time left to finish", 80, Right, true),
    col("ratio", "Ratio", "Uploaded ÷ downloaded", 64, Right, true),
    col("popularity", "Popularity", "Ratio per month seeded", 80, Right, false),
    col("category", "Category", "Category", 110, Left, true),
    col("tags", "Tags", "Tags", 120, Left, true),
    col("added_on", "Added", "When it was added", 150, Left, true),
    col("completion_on", "Completed", "When it finished downloading", 150, Left, false),
    col("tracker", "Tracker", "The tracker currently working", 160, Left, false),
    col("dl_limit", "Down limit", "Download speed limit", 90, Right, false),
    col("up_limit", "Up limit", "Upload speed limit", 90, Right, false),
    col("downloaded", "Downloaded", "Downloaded in total", 95, Right, false),
    col("uploaded", "Uploaded", "Uploaded in total", 95, Right, false),
    col("downloaded_session", "Session down", "Downloaded since qBittorrent started", 100, Right, false),
    col("uploaded_session", "Session up", "Uploaded since qBittorrent started", 100, Right, false),
    col("amount_left", "Remaining", "Still to download", 95, Right, false),
    col("time_active", "Time active", "How long it has been running", 100, Right, false),
    col("seeding_time", "Seeding time", "How long it has seeded", 100, Right, false),
    col("save_path", "Save path", "Where it's saved", 220, Left, false),
    col("download_path", "Incomplete path", "Where it downloads before moving", 220, Left, false),
    col("completed", "Completed size", "Bytes completed", 100, Right, false),
    col("max_ratio", "Ratio limit", "Share ratio limit", 80, Right, false),
    col("seen_complete", "Last seen complete", "Last time a full copy was in the swarm", 150, Left, false),
    col("last_activity", "Last activity", "Last time data moved", 150, Left, false),
    col("availability", "Availability", "Copies of the torrent in the swarm", 90, Right, false),
    col("infohash_v1", "Info hash v1", "SHA-1 info hash", 320, Left, false),
    col("infohash_v2", "Info hash v2", "SHA-256 info hash", 320, Left, false),
    col("reannounce", "Reannounce in", "Time to the next tracker announce", 100, Right, false),
    col("private", "Private", "Private torrent (no DHT/PeX)", 70, Left, false),
];

pub fn column(id: &str) -> Option<&'static Column> {
    COLUMNS.iter().find(|c| c.id == id)
}

/// The text a cell shows.
pub fn text(id: &str, t: &T) -> String {
    match id {
        "priority" => match i(t, "priority") {
            p if p > 0 => p.to_string(),
            _ => "*".into(),
        },
        "name" => s(t, "name"),
        "size" | "total_size" | "downloaded" | "uploaded" | "downloaded_session" | "uploaded_session" | "amount_left" | "completed" => bytes(f(t, id)),
        "progress" => percent(f(t, "progress")),
        "state" => state(&s(t, "state")).0.to_owned(),
        "num_seeds" => format!("{} ({})", i(t, "num_seeds"), i(t, "num_complete")),
        "num_leechs" => format!("{} ({})", i(t, "num_leechs"), i(t, "num_incomplete")),
        "dlspeed" | "upspeed" => speed(f(t, id)),
        "dl_limit" | "up_limit" => limit(f(t, id)),
        "eta" => {
            if is_completed(t) { "—".into() } else { duration(i(t, "eta")) }
        }
        "ratio" | "popularity" => ratio(f(t, id)),
        "max_ratio" => match f(t, "max_ratio") {
            r if r < 0.0 => "∞".into(),
            r => format!("{r:.2}"),
        },
        "category" => s(t, "category"),
        "tags" => tags(t).join(", "),
        "added_on" | "completion_on" | "seen_complete" | "last_activity" => date(i(t, id)),
        "tracker" => host(&s(t, "tracker")),
        "time_active" | "seeding_time" | "reannounce" => duration(i(t, id)),
        "save_path" | "download_path" | "infohash_v1" | "infohash_v2" => s(t, id),
        "availability" => match f(t, "availability") {
            a if a < 0.0 => "—".into(),
            a => format!("{a:.3}"),
        },
        "private" => if b(t, "private") { "Yes".into() } else { "No".into() },
        _ => String::new(),
    }
}

/// What a column sorts by.
#[derive(PartialEq, PartialOrd)]
pub enum Key {
    Num(f64),
    Text(String),
}

pub fn key(id: &str, t: &T) -> Key {
    match id {
        "name" | "category" | "tags" | "save_path" | "download_path" | "infohash_v1" | "infohash_v2" => Key::Text(text(id, t).to_lowercase()),
        "tracker" => Key::Text(host(&s(t, "tracker"))),
        "state" => Key::Text(s(t, "state")),
        "priority" => Key::Num(match i(t, "priority") {
            p if p > 0 => p as f64,
            _ => f64::MAX,
        }),
        "num_seeds" => Key::Num(f(t, "num_seeds") * 1e6 + f(t, "num_complete")),
        "num_leechs" => Key::Num(f(t, "num_leechs") * 1e6 + f(t, "num_incomplete")),
        "eta" => Key::Num(if is_completed(t) { f64::MAX } else { f(t, "eta") }),
        "private" => Key::Num(if b(t, "private") { 1.0 } else { 0.0 }),
        other => Key::Num(f(t, other)),
    }
}
