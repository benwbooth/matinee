//! The owner's Downloads section: qBittorrent (torrents, search, RSS,
//! statistics, log, torrent creator, cookies, options) and soon the debrid
//! service.

use crate::torrents::TorrentsPage;
use crate::torrents::extra::{AddRequest, Cookies, Creator, Log, Rss, Search, Statistics};
use crate::torrents::options::Options;
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Torrents,
    Search,
    Rss,
    Statistics,
    Log,
    Creator,
    Cookies,
    Options,
}

const TABS: [(Tab, &str, &str); 8] = [
    (Tab::Torrents, "Torrents", "Everything qBittorrent is downloading and seeding"),
    (Tab::Search, "Search", "Search torrent sites with qBittorrent's plugins"),
    (Tab::Rss, "RSS", "Feeds, and rules that download from them automatically"),
    (Tab::Statistics, "Statistics", "All-time totals, cache and versions"),
    (Tab::Log, "Log", "qBittorrent's messages and blocked addresses"),
    (Tab::Creator, "Create", "Make a .torrent from files"),
    (Tab::Cookies, "Cookies", "Cookies for private trackers and feeds"),
    (Tab::Options, "Options", "Every qBittorrent setting"),
];

#[component]
pub fn Downloads() -> impl IntoView {
    let tab = RwSignal::new(Tab::Torrents);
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
                    Tab::Torrents => view! { <TorrentsPage/> }.into_any(),
                    Tab::Search => view! { <Search/> }.into_any(),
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
