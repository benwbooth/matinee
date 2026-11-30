//! The owner's Downloads section: torrents (qBittorrent), and soon the
//! debrid service, search, RSS, statistics and options.

use crate::torrents::TorrentsPage;
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Torrents,
}

#[component]
pub fn Downloads() -> impl IntoView {
    let tab = RwSignal::new(Tab::Torrents);
    view! {
        <div class="downloads">
            {move || match tab.get() {
                Tab::Torrents => view! { <TorrentsPage/> }.into_any(),
            }}
        </div>
    }
}
