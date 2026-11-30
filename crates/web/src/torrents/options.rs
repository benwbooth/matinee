//! qBittorrent's Options: every preference, described once here and edited
//! by one form. Keys not described still appear under "Other", so a newer
//! qBittorrent never hides a setting.

use super::qapi;
use crate::ctx;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Map, Value, json};

#[derive(Clone, Copy)]
enum Kind {
    Bool,
    /// Whole number with limits and unit.
    Int(i64, i64, &'static str),
    /// Bytes per second shown as KiB/s.
    Speed,
    /// Bytes shown as MiB.
    Mib,
    Float,
    Text,
    Password,
    Path,
    /// One entry per line (stored with \n).
    Lines,
    /// Number stored, chosen from labels.
    NumChoice(&'static [(i64, &'static str)]),
    /// Text stored, chosen from labels.
    TextChoice(&'static [(&'static str, &'static str)]),
    /// Network interface (filled from qBittorrent).
    Interface,
    /// Read-only.
    Info,
}

struct Field {
    key: &'static str,
    label: &'static str,
    help: &'static str,
    kind: Kind,
    /// Shown only while this boolean preference is on.
    when: Option<&'static str>,
}

const fn f(key: &'static str, label: &'static str, kind: Kind) -> Field {
    Field { key, label, help: "", kind, when: None }
}
const fn fh(key: &'static str, label: &'static str, help: &'static str, kind: Kind) -> Field {
    Field { key, label, help, kind, when: None }
}
const fn fw(key: &'static str, label: &'static str, kind: Kind, when: &'static str) -> Field {
    Field { key, label, help: "", kind, when: Some(when) }
}

use Kind::*;

const N: i64 = i64::MAX;
const DAYS: &[(i64, &str)] = &[(0, "Every day"), (1, "Weekdays"), (2, "Weekends"), (3, "Monday"), (4, "Tuesday"), (5, "Wednesday"), (6, "Thursday"), (7, "Friday"), (8, "Saturday"), (9, "Sunday")];

const SECTIONS: &[(&str, &[Field])] = &[
    ("Downloads", &[
        fh("torrent_content_layout", "Content layout", "How files are placed when a torrent is added", TextChoice(&[("Original", "As the torrent has it"), ("Subfolder", "Always in a subfolder"), ("NoSubfolder", "Never in a subfolder")])),
        f("add_to_top_of_queue", "Add to the top of the queue", Bool),
        f("add_stopped_enabled", "Add torrents stopped", Bool),
        fh("torrent_stop_condition", "Stop when", "Stop new torrents automatically at this point", TextChoice(&[("None", "Never"), ("MetadataReceived", "The file list arrives"), ("FilesChecked", "Files are checked")])),
        fh("merge_trackers", "Merge trackers of duplicates", "Adding a torrent you already have adds its trackers to the existing one", Bool),
        f("auto_delete_mode", "Delete .torrent files afterwards", NumChoice(&[(0, "Never"), (1, "If added"), (2, "Always")])),
        f("preallocate_all", "Reserve disk space for all files", Bool),
        f("incomplete_files_ext", "Add .!qB to incomplete files", Bool),
        f("use_unwanted_folder", "Keep skipped files in an .unwanted folder", Bool),
        fh("auto_tmm_enabled", "Default torrent management", "Automatic: the category decides where files go", NumChoice(&[(0, "Manual"), (1, "Automatic")])),
        fh("torrent_changed_tmm_enabled", "When a torrent's category changes", "", NumChoice(&[(1, "Move its files"), (0, "Switch it to manual")])),
        fh("save_path_changed_tmm_enabled", "When the default save path changes", "", NumChoice(&[(1, "Move affected torrents"), (0, "Switch them to manual")])),
        fh("category_changed_tmm_enabled", "When a category's save path changes", "", NumChoice(&[(1, "Move affected torrents"), (0, "Switch them to manual")])),
        f("use_category_paths_in_manual_mode", "Use subcategory folders in manual mode", Bool),
        f("save_path", "Default save path", Path),
        f("temp_path_enabled", "Keep incomplete torrents elsewhere", Bool),
        fw("temp_path", "Incomplete torrents folder", Path, "temp_path_enabled"),
        fh("export_dir", "Copy .torrent files to", "Empty: don't", Path),
        fh("export_dir_fin", "Copy .torrent files of finished downloads to", "Empty: don't", Path),
        fh("scan_dirs", "Watched folders", "One per line: folder => where to save (\"default\" for the default save path). Torrent files dropped there are added.", Lines),
        f("excluded_file_names_enabled", "Skip files by name", Bool),
        Field { key: "excluded_file_names", label: "File names to skip", help: "One pattern per line, e.g. *.exe or sample.*", kind: Lines, when: Some("excluded_file_names_enabled") },
        f("mail_notification_enabled", "Email when a download finishes", Bool),
        fw("mail_notification_sender", "From", Text, "mail_notification_enabled"),
        fw("mail_notification_email", "To", Text, "mail_notification_enabled"),
        fw("mail_notification_smtp", "SMTP server", Text, "mail_notification_enabled"),
        fw("mail_notification_ssl_enabled", "Use SSL", Bool, "mail_notification_enabled"),
        fw("mail_notification_auth_enabled", "Server needs a login", Bool, "mail_notification_enabled"),
        fw("mail_notification_username", "SMTP user name", Text, "mail_notification_auth_enabled"),
        fw("mail_notification_password", "SMTP password", Password, "mail_notification_auth_enabled"),
        f("autorun_on_torrent_added_enabled", "Run a program when a torrent is added", Bool),
        Field { key: "autorun_on_torrent_added_program", label: "Program", help: "%N name, %L category, %G tags, %F content path, %R root, %D save path, %C files, %Z size, %T tracker, %I hash v1, %J hash v2, %K ID", kind: Text, when: Some("autorun_on_torrent_added_enabled") },
        f("autorun_enabled", "Run a program when a torrent finishes", Bool),
        Field { key: "autorun_program", label: "Program", help: "Same placeholders as above", kind: Text, when: Some("autorun_enabled") },
    ]),
    ("Connection", &[
        f("bittorrent_protocol", "Peer protocol", NumChoice(&[(0, "TCP and µTP"), (1, "TCP"), (2, "µTP")])),
        fh("listen_port", "Listening port", "Kept equal to the VPN's forwarded port by the port updater; changes here are overwritten.", Int(0, 65535, "")),
        f("random_port", "Pick a random port at each start", Bool),
        fh("upnp", "UPnP / NAT-PMP port forwarding", "Not useful inside the VPN", Bool),
        f("ssl_enabled", "SSL torrents", Bool),
        fw("ssl_listen_port", "SSL port", Int(0, 65535, ""), "ssl_enabled"),
        fh("max_connec", "Connections in total", "-1 for no limit", Int(-1, N, "")),
        fh("max_connec_per_torrent", "Connections per torrent", "-1 for no limit", Int(-1, N, "")),
        fh("max_uploads", "Upload slots in total", "-1 for no limit", Int(-1, N, "")),
        fh("max_uploads_per_torrent", "Upload slots per torrent", "-1 for no limit", Int(-1, N, "")),
        f("i2p_enabled", "I2P (experimental)", Bool),
        fw("i2p_address", "I2P host", Text, "i2p_enabled"),
        fw("i2p_port", "I2P port", Int(0, 65535, ""), "i2p_enabled"),
        fw("i2p_mixed_mode", "Mixed mode", Bool, "i2p_enabled"),
        fw("i2p_inbound_quantity", "Inbound tunnels", Int(1, 16, ""), "i2p_enabled"),
        fw("i2p_outbound_quantity", "Outbound tunnels", Int(1, 16, ""), "i2p_enabled"),
        fw("i2p_inbound_length", "Inbound tunnel length", Int(0, 7, ""), "i2p_enabled"),
        fw("i2p_outbound_length", "Outbound tunnel length", Int(0, 7, ""), "i2p_enabled"),
        fh("proxy_type", "Proxy", "qBittorrent is already inside the VPN; a proxy is rarely needed", TextChoice(&[("None", "None"), ("SOCKS4", "SOCKS4"), ("SOCKS5", "SOCKS5"), ("HTTP", "HTTP")])),
        f("proxy_ip", "Proxy host", Text),
        f("proxy_port", "Proxy port", Int(0, 65535, "")),
        f("proxy_auth_enabled", "Proxy needs a login", Bool),
        fw("proxy_username", "Proxy user name", Text, "proxy_auth_enabled"),
        fw("proxy_password", "Proxy password", Password, "proxy_auth_enabled"),
        f("proxy_hostname_lookup", "Look up host names through the proxy", Bool),
        f("proxy_bittorrent", "Use the proxy for BitTorrent", Bool),
        f("proxy_peer_connections", "Use the proxy for peer connections", Bool),
        f("proxy_rss", "Use the proxy for RSS", Bool),
        f("proxy_misc", "Use the proxy for everything else", Bool),
        f("ip_filter_enabled", "IP filter", Bool),
        fw("ip_filter_path", "Filter file (.dat, .p2p, .p2b)", Path, "ip_filter_enabled"),
        fw("ip_filter_trackers", "Apply to trackers", Bool, "ip_filter_enabled"),
        fh("banned_IPs", "Banned addresses", "One per line", Lines),
    ]),
    ("Speed", &[
        fh("dl_limit", "Download limit", "0 for no limit", Speed),
        fh("up_limit", "Upload limit", "0 for no limit", Speed),
        fh("alt_dl_limit", "Alternative download limit", "Used while the turtle is on", Speed),
        fh("alt_up_limit", "Alternative upload limit", "Used while the turtle is on", Speed),
        f("limit_utp_rate", "Apply limits to µTP", Bool),
        f("limit_tcp_overhead", "Count protocol overhead in limits", Bool),
        f("limit_lan_peers", "Apply limits to the local network", Bool),
        fh("scheduler_enabled", "Use the alternative limits on a schedule", "Matinee's download windows replace this once you set them", Bool),
        fw("schedule_from_hour", "From hour", Int(0, 23, ""), "scheduler_enabled"),
        fw("schedule_from_min", "From minute", Int(0, 59, ""), "scheduler_enabled"),
        fw("schedule_to_hour", "To hour", Int(0, 23, ""), "scheduler_enabled"),
        fw("schedule_to_min", "To minute", Int(0, 59, ""), "scheduler_enabled"),
        fw("scheduler_days", "On", NumChoice(DAYS), "scheduler_enabled"),
    ]),
    ("BitTorrent", &[
        f("dht", "DHT (find peers without trackers)", Bool),
        f("pex", "Peer exchange", Bool),
        f("lsd", "Local peer discovery", Bool),
        f("encryption", "Encryption", NumChoice(&[(0, "Allow"), (1, "Require"), (2, "Disable")])),
        f("anonymous_mode", "Anonymous mode", Bool),
        f("max_active_checking_torrents", "Torrents checking at once", Int(1, N, "")),
        f("queueing_enabled", "Queue torrents", Bool),
        fw("max_active_downloads", "Active downloads", Int(-1, N, ""), "queueing_enabled"),
        fw("max_active_uploads", "Active uploads", Int(-1, N, ""), "queueing_enabled"),
        fw("max_active_torrents", "Active torrents", Int(-1, N, ""), "queueing_enabled"),
        fw("dont_count_slow_torrents", "Don't count slow torrents", Bool, "queueing_enabled"),
        fw("slow_torrent_dl_rate_threshold", "Slow download below (KiB/s)", Int(0, N, "KiB/s"), "dont_count_slow_torrents"),
        fw("slow_torrent_ul_rate_threshold", "Slow upload below (KiB/s)", Int(0, N, "KiB/s"), "dont_count_slow_torrents"),
        fw("slow_torrent_inactive_timer", "After (seconds)", Int(0, N, "s"), "dont_count_slow_torrents"),
        f("max_ratio_enabled", "Stop seeding at ratio", Bool),
        fw("max_ratio", "Ratio", Float, "max_ratio_enabled"),
        f("max_seeding_time_enabled", "Stop seeding after", Bool),
        fw("max_seeding_time", "Minutes", Int(0, N, "min"), "max_seeding_time_enabled"),
        f("max_inactive_seeding_time_enabled", "Stop seeding after being inactive for", Bool),
        fw("max_inactive_seeding_time", "Minutes", Int(0, N, "min"), "max_inactive_seeding_time_enabled"),
        fh("max_ratio_act", "Then", "Keep it on Stop: Matinee's cleanup decides what gets deleted", NumChoice(&[(0, "Stop the torrent"), (1, "Remove the torrent"), (2, "Super seed"), (3, "Remove the torrent and its files")])),
        f("add_trackers_enabled", "Add these trackers to new torrents", Bool),
        fw("add_trackers", "Trackers", Lines, "add_trackers_enabled"),
        f("add_trackers_from_url_enabled", "Add trackers from a list online", Bool),
        fw("add_trackers_url", "List URL", Text, "add_trackers_from_url_enabled"),
        fw("add_trackers_url_list", "Fetched list", Info, "add_trackers_from_url_enabled"),
    ]),
    ("RSS", &[
        f("rss_processing_enabled", "Fetch RSS feeds", Bool),
        fw("rss_refresh_interval", "Refresh every", Int(1, N, "min"), "rss_processing_enabled"),
        fw("rss_fetch_delay", "Wait between feeds on one site", Int(0, N, "s"), "rss_processing_enabled"),
        fw("rss_max_articles_per_feed", "Articles kept per feed", Int(1, N, ""), "rss_processing_enabled"),
        f("rss_auto_downloading_enabled", "Download automatically with rules", Bool),
        f("rss_download_repack_proper_episodes", "Download REPACK/PROPER episodes again", Bool),
        fh("rss_smart_episode_filters", "Smart episode filters", "Regular expressions, one per line", Lines),
    ]),
    ("Web UI", &[
        Field { key: "web_ui_max_auth_fail_count", label: "Ban after this many failed logins", help: "", kind: Int(1, N, ""), when: None },
        f("web_ui_ban_duration", "Ban for", Int(1, N, "s")),
        f("web_ui_session_timeout", "Session timeout", Int(1, N, "s")),
        f("web_ui_clickjacking_protection_enabled", "Clickjacking protection", Bool),
        f("web_ui_csrf_protection_enabled", "CSRF protection", Bool),
        f("web_ui_secure_cookie_enabled", "Secure cookie", Bool),
        f("web_ui_host_header_validation_enabled", "Check the Host header", Bool),
        fw("web_ui_domain_list", "Allowed domains", Text, "web_ui_host_header_validation_enabled"),
        f("web_ui_use_custom_http_headers_enabled", "Extra HTTP headers", Bool),
        fw("web_ui_custom_http_headers", "Headers", Lines, "web_ui_use_custom_http_headers_enabled"),
        f("web_ui_reverse_proxy_enabled", "Behind a reverse proxy", Bool),
        fw("web_ui_reverse_proxies_list", "Trusted proxies", Text, "web_ui_reverse_proxy_enabled"),
        f("alternative_webui_enabled", "Alternative web UI", Bool),
        fw("alternative_webui_path", "Its folder", Path, "alternative_webui_enabled"),
        f("dyndns_enabled", "Update a dynamic DNS name", Bool),
        fw("dyndns_service", "Service", NumChoice(&[(0, "DynDNS"), (1, "No-IP")]), "dyndns_enabled"),
        fw("dyndns_domain", "Domain", Text, "dyndns_enabled"),
        fw("dyndns_username", "User name", Text, "dyndns_enabled"),
        fw("dyndns_password", "Password", Password, "dyndns_enabled"),
    ]),
    ("Logging and behavior", &[
        f("file_log_enabled", "Write a log file", Bool),
        fw("file_log_path", "Log folder", Path, "file_log_enabled"),
        fw("file_log_backup_enabled", "Start a new file after", Bool, "file_log_enabled"),
        fw("file_log_max_size", "Size (KiB)", Int(1, N, "KiB"), "file_log_backup_enabled"),
        fw("file_log_delete_old", "Delete old logs", Bool, "file_log_enabled"),
        fw("file_log_age", "Older than", Int(1, N, ""), "file_log_delete_old"),
        fw("file_log_age_type", "Unit", NumChoice(&[(0, "Days"), (1, "Months"), (2, "Years")]), "file_log_delete_old"),
        f("performance_warning", "Log performance warnings", Bool),
        f("confirm_torrent_recheck", "Ask before rechecking", Bool),
        f("confirm_torrent_deletion", "Ask before removing", Bool),
        f("delete_torrent_content_files", "Also delete files by default when removing", Bool),
        f("status_bar_external_ip", "Show the external IP (qBittorrent's own UI)", Bool),
        fh("locale", "qBittorrent's language", "For qBittorrent's own UI and logs", Text),
    ]),
    ("Advanced", &[
        f("resume_data_storage_type", "Resume data storage", TextChoice(&[("Legacy", "Fastresume files"), ("SQLite", "SQLite database (experimental)")])),
        f("torrent_content_remove_option", "Removing files", TextChoice(&[("Delete", "Delete them"), ("MoveToTrash", "Move them to the trash")])),
        f("memory_working_set_limit", "Memory limit", Int(1, N, "MiB")),
        fh("current_network_interface", "Network interface", "Must stay tun0 (the VPN) so a dropped tunnel stops traffic; Matinee's status page warns otherwise", Interface),
        f("current_interface_address", "Address to bind (empty: all)", Text),
        f("save_resume_data_interval", "Save resume data every", Int(0, N, "min")),
        f("save_statistics_interval", "Save statistics every", Int(0, N, "min")),
        f("torrent_file_size_limit", ".torrent file size limit", Mib),
        f("recheck_completed_torrents", "Recheck torrents when they finish", Bool),
        f("app_instance_name", "Instance name", Text),
        fh("refresh_interval", "Refresh every", "How often the torrent list updates (ms)", Int(500, N, "ms")),
        f("resolve_peer_countries", "Show peer countries", Bool),
        f("resolve_peer_host_names", "Resolve peer host names", Bool),
        f("reannounce_when_address_changed", "Reannounce when the address changes", Bool),
        f("enable_embedded_tracker", "Embedded tracker", Bool),
        fw("embedded_tracker_port", "Tracker port", Int(0, 65535, ""), "enable_embedded_tracker"),
        fw("embedded_tracker_port_forwarding", "Forward its port", Bool, "enable_embedded_tracker"),
        f("mark_of_the_web", "Mark downloaded files (Windows/macOS)", Bool),
        f("ignore_ssl_errors", "Ignore SSL errors", Bool),
        f("python_executable_path", "Python (for search plugins)", Path),
        f("bdecode_depth_limit", "Bdecode depth limit", Int(0, N, "")),
        f("bdecode_token_limit", "Bdecode token limit", Int(0, N, "")),
        f("async_io_threads", "Async I/O threads", Int(1, 1024, "")),
        f("hashing_threads", "Hashing threads", Int(1, 1024, "")),
        f("file_pool_size", "File pool size", Int(1, N, "")),
        f("checking_memory_use", "Memory for checking", Int(1, 1024, "MiB")),
        fh("disk_cache", "Disk cache", "-1 automatic, 0 off", Int(-1, N, "MiB")),
        f("disk_cache_ttl", "Disk cache expiry", Int(1, N, "s")),
        f("disk_queue_size", "Disk queue size", Int(1, N, "bytes")),
        f("disk_io_type", "Disk I/O", NumChoice(&[(0, "Default"), (1, "Memory-mapped"), (2, "POSIX")])),
        f("disk_io_read_mode", "Disk reads", NumChoice(&[(0, "Through the OS cache"), (1, "Bypass the OS cache")])),
        f("disk_io_write_mode", "Disk writes", NumChoice(&[(0, "Through the OS cache"), (1, "Bypass the OS cache"), (2, "Write-through")])),
        f("enable_coalesce_read_write", "Coalesce reads and writes", Bool),
        f("enable_piece_extent_affinity", "Piece extent affinity", Bool),
        f("enable_upload_suggestions", "Send upload piece suggestions", Bool),
        f("send_buffer_watermark", "Send buffer watermark", Int(1, N, "KiB")),
        f("send_buffer_low_watermark", "Send buffer low watermark", Int(1, N, "KiB")),
        f("send_buffer_watermark_factor", "Send buffer watermark factor", Int(1, N, "%")),
        f("connection_speed", "Outgoing connections per second", Int(0, N, "")),
        f("socket_send_buffer_size", "Socket send buffer", Int(0, N, "KiB")),
        f("socket_receive_buffer_size", "Socket receive buffer", Int(0, N, "KiB")),
        f("socket_backlog_size", "Socket backlog", Int(1, N, "")),
        f("outgoing_ports_min", "Outgoing ports from", Int(0, 65535, "")),
        f("outgoing_ports_max", "Outgoing ports to", Int(0, 65535, "")),
        f("upnp_lease_duration", "UPnP lease (0 = permanent)", Int(0, N, "s")),
        f("peer_tos", "Type of service (ToS) for peers", Int(0, 255, "")),
        f("utp_tcp_mixed_mode", "µTP–TCP mixed mode", NumChoice(&[(0, "Prefer TCP"), (1, "Peer proportional")])),
        f("idn_support_enabled", "Internationalized domain names", Bool),
        f("enable_multi_connections_from_same_ip", "Allow several connections from one address", Bool),
        f("validate_https_tracker_certificate", "Check HTTPS tracker certificates", Bool),
        f("ssrf_mitigation", "Server-side request forgery protection", Bool),
        f("block_peers_on_privileged_ports", "Block peers on ports below 1024", Bool),
        f("upload_slots_behavior", "Upload slots", NumChoice(&[(0, "Fixed"), (1, "By upload rate")])),
        f("upload_choking_algorithm", "Upload choking", NumChoice(&[(0, "Round-robin"), (1, "Fastest upload"), (2, "Anti-leech")])),
        f("announce_to_all_trackers", "Announce to every tracker in a tier", Bool),
        f("announce_to_all_tiers", "Announce to every tier", Bool),
        f("announce_ip", "Announce this IP", Text),
        f("announce_port", "Announce this port (0 = listening port)", Int(0, 65535, "")),
        f("max_concurrent_http_announces", "HTTP announces at once", Int(1, N, "")),
        f("stop_tracker_timeout", "Stop-announce timeout", Int(0, N, "s")),
        f("peer_turnover", "Peer turnover", Int(0, 100, "%")),
        f("peer_turnover_cutoff", "Peer turnover cutoff", Int(0, 100, "%")),
        f("peer_turnover_interval", "Peer turnover interval", Int(0, N, "s")),
        f("request_queue_size", "Outstanding requests per peer", Int(1, N, "")),
        f("hostname_cache_ttl", "Host name cache", Int(0, N, "s")),
        fh("dht_bootstrap_nodes", "DHT bootstrap nodes", "Comma separated host:port", Text),
    ]),
];

/// Set by Matinee or by home-services; not changeable here.
const LOCKED: &[(&str, &str)] = &[
    ("web_ui_username", "Matinee signs in with this; change it in home-services' .env and Matinee's settings together."),
    ("web_ui_password", "Matinee signs in with this; change it in home-services' .env and Matinee's settings together."),
    ("web_ui_port", "Matinee and the port forwards reach qBittorrent on this port."),
    ("web_ui_address", "Matinee reaches qBittorrent on this address."),
    ("use_https", "Matinee talks to qBittorrent over plain HTTP inside Docker; HTTPS would cut it off."),
    ("web_ui_https_cert_path", "Only with HTTPS, which Matinee doesn't use for qBittorrent."),
    ("web_ui_https_key_path", "Only with HTTPS, which Matinee doesn't use for qBittorrent."),
    ("web_ui_api_key", "Matinee manages access."),
    ("bypass_local_auth", "Would let anything on the VPN network control qBittorrent."),
    ("bypass_auth_subnet_whitelist_enabled", "Would let other addresses skip the login."),
    ("bypass_auth_subnet_whitelist", "Would let other addresses skip the login."),
    ("web_ui_upnp", "Not useful inside the VPN."),
    ("current_interface_name", "Follows the network interface setting."),
];

fn known(key: &str) -> bool {
    SECTIONS.iter().any(|(_, fs)| fs.iter().any(|f| f.key == key)) || LOCKED.iter().any(|(k, _)| *k == key)
}

#[component]
pub fn Options() -> impl IntoView {
    let ctx = ctx();
    let original = RwSignal::new(None::<Map<String, Value>>);
    let edits = RwSignal::new(Map::new());
    let interfaces = RwSignal::new(Vec::<(String, String)>::new());
    let section = RwSignal::new(SECTIONS[0].0.to_owned());
    let load = move || {
        spawn_local(async move {
            match qapi::get("app/preferences").await {
                Ok(Value::Object(p)) => original.set(Some(p)),
                Ok(_) => {}
                Err(e) => ctx.fail(e),
            }
            if let Ok(Value::Array(list)) = qapi::get("app/networkInterfaceList").await {
                interfaces.set(list.iter().map(|v| (v.get("value").and_then(Value::as_str).unwrap_or_default().to_owned(), v.get("name").and_then(Value::as_str).unwrap_or_default().to_owned())).collect());
            }
        })
    };
    load();
    let value = move |key: &str| -> Value {
        edits.with(|e| e.get(key).cloned()).or_else(|| original.with(|o| o.as_ref().and_then(|o| o.get(key).cloned()))).unwrap_or(Value::Null)
    };
    let save = move |_| {
        let changes = edits.get_untracked();
        spawn_local(async move {
            let mut out = Map::new();
            for (k, v) in changes {
                out.insert(k.clone(), encode(&k, v));
            }
            match qapi::set_prefs(&Value::Object(out)).await {
                Ok(()) => {
                    edits.set(Map::new());
                    ctx.say("Saved.", true);
                    load();
                }
                Err(e) => ctx.fail(e),
            }
        })
    };
    let other = move || {
        original.with(|o| {
            let mut keys: Vec<String> = o.as_ref().map(|o| o.keys().filter(|k| !known(k)).cloned().collect()).unwrap_or_default();
            keys.sort();
            keys
        })
    };
    view! {
        <div class="options">
            <nav class="options-nav">
                {SECTIONS.iter().map(|(name, _)| view! {
                    <button class="filter-item" class:active=move || section.get() == *name on:click=move |_| section.set((*name).to_owned())>{*name}</button>
                }).collect_view()}
                <button class="filter-item" class:active=move || section.get() == "Other" on:click=move |_| section.set("Other".into())>"Other"</button>
                <button class="filter-item" class:active=move || section.get() == "Locked" on:click=move |_| section.set("Locked".into())>"Managed by Matinee"</button>
            </nav>
            <div class="options-body">
                {move || original.get().is_none().then(|| view! { <p class="muted">"Loading qBittorrent's options…"</p> })}
                {move || original.get().map(|_| {
                    let name = section.get();
                    if name == "Locked" {
                        return view! {
                            <p class="hint">"These keep Matinee connected to qBittorrent safely, so they're read-only here."</p>
                            {LOCKED.iter().map(|(k, why)| view! { <div class="setting"><label>{*k}</label><p class="hint">{*why}</p><code>{value(k).to_string()}</code></div> }).collect_view()}
                        }.into_any();
                    }
                    if name == "Other" {
                        return view! {
                            <p class="hint">"Options this qBittorrent has that Matinee doesn't describe yet."</p>
                            {other().into_iter().map(|k| view! { <GenericField key=k edits=edits original=original/> }).collect_view()}
                        }.into_any();
                    }
                    let fields = SECTIONS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f).unwrap_or(&[]);
                    fields.iter().map(|field| {
                        let shown = move || field.when.is_none_or(|w| value(w).as_bool().unwrap_or(false) || value(w).as_i64().unwrap_or(0) != 0);
                        view! { {move || shown().then(|| view! { <FieldRow field=field edits=edits original=original interfaces=interfaces/> })} }
                    }).collect_view().into_any()
                })}
            </div>
        </div>
        <div class="save-bar" class:shown=move || !edits.with(|e| e.is_empty())>
            <span>{move || { let n = edits.with(|e| e.len()); format!("{n} unsaved change{}", if n == 1 { "" } else { "s" }) }}</span>
            <button class="ghost" on:click=move |_| edits.set(Map::new())>"Discard"</button>
            <button class="primary" on:click=save>"Save"</button>
        </div>
    }
}

/// Turn the form's value back into what qBittorrent stores.
fn encode(key: &str, v: Value) -> Value {
    let kind = SECTIONS.iter().flat_map(|(_, fs)| fs.iter()).find(|f| f.key == key).map(|f| f.kind);
    match (kind, v) {
        (Some(Speed), Value::Number(n)) => json!(n.as_i64().unwrap_or(0) * 1024),
        (Some(Mib), Value::Number(n)) => json!(n.as_i64().unwrap_or(0) * 1024 * 1024),
        (Some(Lines), Value::String(s)) if key == "scan_dirs" => {
            let mut m = Map::new();
            for line in s.lines().map(str::trim).filter(|l| !l.is_empty()) {
                let (dir, target) = line.split_once("=>").map(|(a, b)| (a.trim(), b.trim())).unwrap_or((line, "default"));
                m.insert(dir.to_owned(), match target { "default" | "" => json!(1), "watched" => json!(0), t => json!(t) });
            }
            Value::Object(m)
        }
        (Some(Lines), Value::String(s)) if key == "banned_IPs" || key == "excluded_file_names" || key == "add_trackers" || key == "rss_smart_episode_filters" || key == "web_ui_custom_http_headers" => Value::String(s),
        (_, v) => v,
    }
}

fn shown_value(field: &Field, v: &Value) -> Value {
    match field.kind {
        Speed => json!(v.as_i64().unwrap_or(0) / 1024),
        Mib => json!(v.as_i64().unwrap_or(0) / 1024 / 1024),
        Lines if field.key == "scan_dirs" => Value::String(
            v.as_object()
                .map(|m| m.iter().map(|(dir, t)| format!("{dir} => {}", match t { Value::Number(n) if n.as_i64() == Some(1) => "default".to_owned(), Value::Number(_) => "watched".into(), Value::String(s) => s.clone(), _ => "default".into() })).collect::<Vec<_>>().join("\n"))
                .unwrap_or_default(),
        ),
        _ => v.clone(),
    }
}

#[component]
fn FieldRow(field: &'static Field, edits: RwSignal<Map<String, Value>>, original: RwSignal<Option<Map<String, Value>>>, interfaces: RwSignal<Vec<(String, String)>>) -> impl IntoView {
    let key = field.key;
    let orig = move || original.with(|o| o.as_ref().and_then(|o| o.get(key).cloned()).map(|v| shown_value(field, &v)).unwrap_or(Value::Null));
    let current = move || edits.with(|e| e.get(key).cloned()).unwrap_or_else(orig);
    let set = move |v: Value| edits.update(|e| if v == orig() { e.remove(key); } else { e.insert(key.to_owned(), v); });
    let changed = move || edits.with(|e| e.contains_key(key));
    let id = format!("opt-{key}");
    let input = match field.kind {
        Bool => view! { <label class="check"><input type="checkbox" id=id.clone() prop:checked=move || current().as_bool().unwrap_or(false) on:change=move |ev| set(json!(event_target_checked(&ev)))/>{field.label}</label> }.into_any(),
        Int(min, max, unit) => view! { <div class="number-input"><input type="number" id=id.clone() min=min.to_string() max=if max == N { String::new() } else { max.to_string() } prop:value=move || current().to_string() on:input=move |ev| { if let Ok(n) = event_target_value(&ev).parse::<i64>() { set(json!(n.clamp(min, max))) } }/><span class="muted">{unit}</span></div> }.into_any(),
        Speed | Mib => view! { <div class="number-input"><input type="number" id=id.clone() min="0" prop:value=move || current().to_string() on:input=move |ev| { if let Ok(n) = event_target_value(&ev).parse::<i64>() { set(json!(n.max(0))) } }/><span class="muted">{if matches!(field.kind, Speed) { "KiB/s" } else { "MiB" }}</span></div> }.into_any(),
        Float => view! { <input type="number" step="0.1" id=id.clone() prop:value=move || current().to_string() on:input=move |ev| { if let Ok(n) = event_target_value(&ev).parse::<f64>() { set(json!(n)) } }/> }.into_any(),
        Text | Path => view! { <input id=id.clone() prop:value=move || current().as_str().unwrap_or_default().to_owned() on:input=move |ev| set(json!(event_target_value(&ev)))/> }.into_any(),
        Password => view! { <input type="password" id=id.clone() autocomplete="off" placeholder="Unchanged" prop:value=move || edits.with(|e| e.get(key).and_then(|v| v.as_str().map(str::to_owned))).unwrap_or_default() on:input=move |ev| set(json!(event_target_value(&ev)))/> }.into_any(),
        Lines => view! { <textarea id=id.clone() rows="4" prop:value=move || current().as_str().unwrap_or_default().to_owned() on:input=move |ev| set(json!(event_target_value(&ev)))></textarea> }.into_any(),
        NumChoice(options) => view! {
            <select id=id.clone() on:change=move |ev| { if let Ok(n) = event_target_value(&ev).parse::<i64>() {
                // qBittorrent stores some of these as booleans.
                let as_bool = orig().is_boolean();
                set(if as_bool { json!(n != 0) } else { json!(n) })
            } }>
                {options.iter().map(|(v, l)| view! { <option value=v.to_string() selected=move || { let c = current(); c.as_i64() == Some(*v) || c.as_bool() == Some(*v != 0) }>{*l}</option> }).collect_view()}
            </select>
        }.into_any(),
        TextChoice(options) => view! {
            <select id=id.clone() on:change=move |ev| set(json!(event_target_value(&ev)))>
                {options.iter().map(|(v, l)| view! { <option value=*v selected=move || current().as_str() == Some(*v)>{*l}</option> }).collect_view()}
            </select>
        }.into_any(),
        Interface => view! {
            <select id=id.clone() on:change=move |ev| set(json!(event_target_value(&ev)))>
                <option value="" selected=move || current().as_str() == Some("")>"Any interface"</option>
                {move || interfaces.get().into_iter().map(|(v, n)| { let v2 = v.clone(); view! { <option value=v selected=move || current().as_str() == Some(v2.as_str())>{n}</option> } }).collect_view()}
            </select>
            {move || (current().as_str() != Some("tun0")).then(|| view! { <p class="error">"Not tun0: if the VPN drops, torrent traffic could leave with your home address."</p> })}
        }.into_any(),
        Info => view! { <pre class="selectable wrap small">{move || current().as_str().unwrap_or_default().to_owned()}</pre> }.into_any(),
    };
    let is_bool = matches!(field.kind, Bool);
    view! {
        <div class="setting" class:changed=changed>
            {(!is_bool).then(|| view! { <label for=format!("opt-{key}")>{field.label}</label> })}
            {input}
            {(!field.help.is_empty()).then(|| view! { <p class="hint">{field.help}</p> })}
        </div>
    }
}

/// An option Matinee doesn't describe, edited by its JSON type.
#[component]
fn GenericField(key: String, edits: RwSignal<Map<String, Value>>, original: RwSignal<Option<Map<String, Value>>>) -> impl IntoView {
    let k = key.clone();
    let orig = move || original.with(|o| o.as_ref().and_then(|o| o.get(&k).cloned())).unwrap_or(Value::Null);
    let k2 = key.clone();
    let current = { let orig = orig.clone(); move || edits.with(|e| e.get(&k2).cloned()).unwrap_or_else(orig.clone()) };
    let k3 = key.clone();
    let set = { let orig = orig.clone(); move |v: Value| { let o = orig(); edits.update(|e| if v == o { e.remove(&k3); } else { e.insert(k3.clone(), v); }); } };
    let input = match orig() {
        Value::Bool(_) => { let (c, s) = (current.clone(), set.clone()); view! { <input type="checkbox" prop:checked=move || c().as_bool().unwrap_or(false) on:change=move |ev| s(json!(event_target_checked(&ev)))/> }.into_any() }
        Value::Number(_) => { let (c, s) = (current.clone(), set.clone()); view! { <input type="number" prop:value=move || c().to_string() on:input=move |ev| { if let Ok(n) = event_target_value(&ev).parse::<f64>() { s(if n.fract() == 0.0 { json!(n as i64) } else { json!(n) }) } }/> }.into_any() }
        Value::String(_) => { let (c, s) = (current.clone(), set.clone()); view! { <input prop:value=move || c().as_str().unwrap_or_default().to_owned() on:input=move |ev| s(json!(event_target_value(&ev)))/> }.into_any() }
        other => view! { <code>{other.to_string()}</code> }.into_any(),
    };
    view! { <div class="setting"><label>{key}</label>{input}</div> }
}
