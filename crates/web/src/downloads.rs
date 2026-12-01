//! The owner's Downloads section: qBittorrent (torrents, search, RSS,
//! statistics, log, torrent creator, cookies, options) and soon the debrid
//! service.

use crate::alldownloads::AllDownloads;
use crate::torrents::TorrentsPage;
use crate::torrents::extra::{AddRequest, Cookies, Creator, Log, Rss, Statistics};
use crate::torrents::options::Options;
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    All,
    Wanted,
    Queue,
    Shadow,
    Torrents,
    Search,
    Rss,
    Statistics,
    Log,
    Creator,
    Cookies,
    Options,
}

const TABS: [(Tab, &str, &str); 12] = [
    (Tab::All, "All", "qBittorrent and Premiumize together; add, speed and space"),
    (Tab::Wanted, "Wanted", "Missing episodes and movies, and files that could be better"),
    (Tab::Queue, "Queue", "Matinee's own downloads, from grab to library, and releases it won't take again"),
    (Tab::Shadow, "Shadow", "What Matinee would download, next to what Sonarr, Radarr and Sportarr did"),
    (Tab::Torrents, "Torrents", "Everything qBittorrent is downloading and seeding"),
    (Tab::Search, "Search", "Search every indexer and send a release to Premiumize or qBittorrent"),
    (Tab::Rss, "RSS", "Feeds, and rules that download from them automatically"),
    (Tab::Statistics, "Statistics", "All-time totals, cache and versions"),
    (Tab::Log, "Log", "qBittorrent's messages and blocked addresses"),
    (Tab::Creator, "Create", "Make a .torrent from files"),
    (Tab::Cookies, "Cookies", "Cookies for private trackers and feeds"),
    (Tab::Options, "Options", "Every qBittorrent setting"),
];

#[component]
pub fn Downloads() -> impl IntoView {
    // A magnet link opened in the browser arrives as /add?link=…
    let incoming = magnet_from_url();
    let tab = RwSignal::new(Tab::All);
    let add = AddRequest(RwSignal::new(None));
    provide_context(add);
    // Search and RSS ask for an add: show the Torrents tab, which opens its dialog.
    Effect::new(move |_| {
        if add.0.get().is_some() {
            tab.set(Tab::Torrents);
        }
    });
    view! {
        <div class="downloads">
            <div class="tabs downloads-tabs" role="tablist">
                {TABS.into_iter().map(|(t, label, tip)| view! {
                    <button role="tab" title=tip class:active=move || tab.get() == t on:click=move |_| tab.set(t)>{label}</button>
                }).collect_view()}
            </div>
            <div class="downloads-body">
                {move || match tab.get() {
                    Tab::All => view! { <AllDownloads prefill=incoming.clone().unwrap_or_default()/> }.into_any(),
                    Tab::Wanted => view! { <crate::wanted::Wanted/> }.into_any(),
                    Tab::Queue => view! { <crate::wanted::Queue/> }.into_any(),
                    Tab::Shadow => view! { <crate::wanted::Shadow/> }.into_any(),
                    Tab::Torrents => view! { <TorrentsPage/> }.into_any(),
                    Tab::Search => view! { <crate::indexers::SearchSites/> }.into_any(),
                    Tab::Rss => view! { <Rss/> }.into_any(),
                    Tab::Statistics => view! { <Statistics/> }.into_any(),
                    Tab::Log => view! { <Log/> }.into_any(),
                    Tab::Creator => view! { <Creator/> }.into_any(),
                    Tab::Cookies => view! { <Cookies/> }.into_any(),
                    Tab::Options => view! { <Options/> }.into_any(),
                }}
            </div>
        </div>
    }
}

/// The link from `/add?link=…` (the magnet handler), once; the address goes back to `/`.
fn magnet_from_url() -> Option<String> {
    let w = web_sys::window()?;
    let loc = w.location();
    if loc.pathname().ok()? != "/add" {
        return None;
    }
    let search = loc.search().ok()?;
    let link = search.trim_start_matches('?').split('&').find_map(|kv| kv.strip_prefix("link="))?;
    let link = js_sys::decode_uri_component(link).ok()?.as_string()?;
    if let Ok(h) = w.history() {
        let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some("/"));
    }
    Some(link)
}
