//! Matinee's web UI: a Leptos single-page app over the server's JSON API, with
//! a desktop layout (sidebar) and a mobile one (bottom tabs), chosen by width
//! or forced per device.

mod alldownloads;
mod api;
mod calendar;
mod cleanup;
mod discover;
mod downloads;
mod family;
mod indexers;
mod library;
mod player;
mod quality;
mod requests;
mod sources;
mod subtitles;
mod system;
mod torrents;
mod wanted;

use api::ApiError;
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

/// Narrower than this, "Automatic" picks the mobile layout.
const MOBILE_MAX_WIDTH: f64 = 760.0;
const LAYOUT_KEY: &str = "matinee.layout";

/// What a phone's bottom bar shows (in this order) when there are too many pages.
const PHONE_BAR: [Page; 5] = [Page::Home, Page::Search, Page::Discover, Page::Requests, Page::Calendar];

/// Where the sign-in page is shown (see the Effect in App).
const LOGIN_PATH: &str = "/matinee/login";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Checking,
    Setup,
    SignedOut,
    SignedIn,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Search,
    Discover,
    Calendar,
    Requests,
    Downloads,
    Account,
    System,
}

impl Page {
    fn label(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::Search => "Library",
            Page::Discover => "Discover",
            Page::Calendar => "Calendar",
            Page::Requests => "Requests",
            Page::Downloads => "Downloads",
            Page::Account => "Profile",
            Page::System => "System",
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Page::Home => "Continue watching, up next and what's new",
            Page::Search => "Movies, shows and sports: browse and search",
            Page::Discover => "Popular, coming soon and well rated, here or not: request or ask for it",
            Page::Calendar => "Upcoming episodes, movie releases and events",
            Page::Requests => "Ask for something to watch, and answer requests",
            Page::Downloads => "What's downloading and what's kept on disk",
            Page::Account => "Your name, picture, password, PIN and devices",
            Page::System => "Status, family accounts, tasks, history, backups and settings",
        }
    }

    /// SVG path data (24x24, stroked).
    fn icon(self) -> &'static str {
        match self {
            Page::Home => "M3 11l9-7 9 7v9a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z",
            Page::Search => "M4 5h4v14H4zM10 5h4v14h-4zM16.5 5.5l3.8-1 3.4 13.5-3.8 1z",
            Page::Discover => "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM15.5 8.5l-2 5-5 2 2-5z",
            Page::Calendar => "M4 6h16v14H4zM4 10h16M8 3v5M16 3v5",
            Page::Requests => "M4 5h16v11H4zM4 16l3 4h10l3-4M8 9h8M8 12h5",
            Page::Downloads => "M12 4v11M7 10l5 5 5-5M5 20h14",
            Page::Account => "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0",
            Page::System => "M4 5h16v6H4zM4 13h16v6H4zM8 8h.01M8 16h.01M12 8h5M12 16h5",
        }
    }

    fn for_role(role: Role) -> Vec<Page> {
        let mut pages = vec![Page::Home, Page::Search];
        if role != Role::Guest {
            pages.push(Page::Discover);
        }
        pages.push(Page::Calendar);
        if role != Role::Guest {
            pages.push(Page::Requests);
        }
        if role == Role::Owner {
            pages.push(Page::Downloads);
        }
        pages.push(Page::Account);
        if role == Role::Owner {
            pages.push(Page::System);
        }
        pages
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayoutPref {
    Auto,
    Desktop,
    Mobile,
}

impl LayoutPref {
    fn key(self) -> &'static str {
        match self {
            LayoutPref::Auto => "auto",
            LayoutPref::Desktop => "desktop",
            LayoutPref::Mobile => "mobile",
        }
    }

    fn load() -> LayoutPref {
        match storage().and_then(|s| s.get_item(LAYOUT_KEY).ok().flatten()).as_deref() {
            Some("desktop") => LayoutPref::Desktop,
            Some("mobile") => LayoutPref::Mobile,
            _ => LayoutPref::Auto,
        }
    }

    fn save(self) {
        if let Some(s) = storage() {
            let _ = s.set_item(LAYOUT_KEY, self.key());
        }
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn window_width() -> f64 {
    web_sys::window().and_then(|w| w.inner_width().ok()).and_then(|v| v.as_f64()).unwrap_or(1024.0)
}

/// "Firefox on Linux", for the account's device list.
fn device_label() -> String {
    let ua = web_sys::window().and_then(|w| w.navigator().user_agent().ok()).unwrap_or_default();
    let browser = if ua.contains("Firefox/") {
        "Firefox"
    } else if ua.contains("Edg/") {
        "Edge"
    } else if ua.contains("Chrome/") {
        "Chrome"
    } else if ua.contains("Safari/") {
        "Safari"
    } else {
        "Browser"
    };
    let os = if ua.contains("iPhone") {
        "iPhone"
    } else if ua.contains("iPad") {
        "iPad"
    } else if ua.contains("Android") {
        "Android"
    } else if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("Mac OS") {
        "Mac"
    } else if ua.contains("Linux") {
        "Linux"
    } else {
        "unknown system"
    };
    format!("{browser} on {os}")
}

fn avatar_emoji(name: &str) -> &'static str {
    match name {
        "ticket" => "🎟️",
        "reel" => "🎞️",
        "star" => "⭐",
        "rocket" => "🚀",
        "cat" => "🐱",
        "dog" => "🐶",
        "fox" => "🦊",
        "owl" => "🦉",
        "whale" => "🐳",
        "dino" => "🦖",
        "robot" => "🤖",
        _ => "🍿",
    }
}

/// "2026-11-28T10:00:00+00:00" as "Nov 28, 10:00" in the browser's time zone.
pub(crate) fn when(iso: &str) -> String {
    let date = js_sys_date(iso);
    date.unwrap_or_else(|| iso.to_owned())
}

fn js_sys_date(iso: &str) -> Option<String> {
    let d = js_sys::Date::new(&JsValue::from_str(iso));
    if d.get_time().is_nan() {
        return None;
    }
    let opts = js_sys::Object::new();
    for (k, v) in [("month", "short"), ("day", "numeric"), ("hour", "numeric"), ("minute", "2-digit")] {
        let _ = js_sys::Reflect::set(&opts, &k.into(), &v.into());
    }
    Some(d.to_locale_string("default", &opts).as_string()?)
}

/// App-wide state, provided as context.
#[derive(Clone, Copy)]
pub(crate) struct Ctx {
    stage: RwSignal<Stage>,
    me: RwSignal<Option<Me>>,
    page: RwSignal<Page>,
    layout: RwSignal<LayoutPref>,
    narrow: RwSignal<bool>,
    toast: RwSignal<Option<(String, bool)>>,
    picker: RwSignal<bool>,
    /// The newest event from the server's live feed (owners only); pages
    /// showing related data reload when it changes.
    live: RwSignal<Option<Event>>,
    /// What the full-screen player is playing, if open.
    pub(crate) player: RwSignal<Option<player::Target>>,
    /// Bumped whenever this person's resume points or watched marks change
    /// (on any device): Home and title pages reload on it.
    pub(crate) watch_rev: RwSignal<u64>,
}

impl Ctx {
    pub(crate) fn say(self, text: impl Into<String>, ok: bool) {
        let text = text.into();
        self.toast.set(Some((text.clone(), ok)));
        set_timeout(
            move || {
                if self.toast.get_untracked().is_some_and(|(t, _)| t == text) {
                    self.toast.set(None);
                }
            },
            std::time::Duration::from_secs(4),
        );
    }

    fn signed_in(self, me: Me) {
        let pages = Page::for_role(me.role);
        if !pages.contains(&self.page.get_untracked()) || self.page.get_untracked() == Page::Downloads && !pages.contains(&Page::Downloads) {
            self.page.set(Page::Home);
        }
        let owner = me.role == Role::Owner;
        self.me.set(Some(me));
        self.stage.set(Stage::SignedIn);
        follow_watch(self);
        if owner {
            system::connect_live(self);
        }
    }

    fn signed_out(self) {
        self.me.set(None);
        self.picker.set(false);
        self.stage.set(Stage::SignedOut);
    }

    /// An API error: sign-in screen when the session ended, a toast otherwise.
    pub(crate) fn fail(self, e: ApiError) {
        match e {
            ApiError::Unauthorized => self.signed_out(),
            e => self.say(e.to_string(), false),
        }
    }

    pub(crate) fn is_kid(self) -> bool {
        self.me.with_untracked(|m| m.as_ref().is_some_and(|m| m.role == Role::Kid))
    }

    pub(crate) fn is_owner(self) -> bool {
        self.me.with_untracked(|m| m.as_ref().is_some_and(|m| m.role == Role::Owner))
    }

    pub(crate) fn mobile(self) -> bool {
        match self.layout.get() {
            LayoutPref::Auto => self.narrow.get(),
            LayoutPref::Desktop => false,
            LayoutPref::Mobile => true,
        }
    }
}

/// Keeps a long poll open on /api/watch/changes while signed in, so what's
/// watched on another device shows here within a second. Started once.
fn follow_watch(ctx: Ctx) {
    thread_local!(static RUNNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if RUNNING.with(|r| r.replace(true)) {
        return;
    }
    spawn_local(async move {
        let mut since: Option<u64> = None;
        loop {
            if ctx.stage.get_untracked() != Stage::SignedIn {
                torrents::store::sleep(2000).await;
                since = None;
                continue;
            }
            let url = match since { Some(r) => format!("/api/watch/changes?since={r}"), None => "/api/watch/changes".to_owned() };
            match api::get::<serde_json::Value>(&url).await.ok().and_then(|v| v["rev"].as_u64()) {
                Some(rev) => {
                    if since.is_some_and(|s| s != rev) {
                        ctx.watch_rev.update(|n| *n += 1);
                    }
                    since = Some(rev);
                }
                // Server away, or asleep tab: try again shortly.
                None => torrents::store::sleep(5000).await,
            }
        }
    });
}

pub(crate) fn ctx() -> Ctx {
    expect_context()
}

#[component]
fn App() -> impl IntoView {
    let ctx = Ctx {
        stage: RwSignal::new(Stage::Checking),
        me: RwSignal::new(None),
        page: RwSignal::new(Page::Home),
        layout: RwSignal::new(LayoutPref::load()),
        narrow: RwSignal::new(window_width() < MOBILE_MAX_WIDTH),
        toast: RwSignal::new(None),
        picker: RwSignal::new(false),
        live: RwSignal::new(None),
        player: RwSignal::new(None),
        watch_rev: RwSignal::new(0),
    };
    provide_context(ctx);
    let _resize = window_event_listener(leptos::ev::resize, move |_| {
        let narrow = window_width() < MOBILE_MAX_WIDTH;
        if ctx.narrow.get_untracked() != narrow {
            ctx.narrow.set(narrow);
        }
    });
    if web_sys::window().and_then(|w| w.location().pathname().ok()).as_deref() == Some("/add") {
        ctx.page.set(Page::Downloads);
    }
    spawn_local(async move {
        match api::setup_state().await {
            Ok(s) if s.needs_setup => ctx.stage.set(Stage::Setup),
            Ok(_) => match api::me().await {
                Ok(me) => ctx.signed_in(me),
                Err(ApiError::Unauthorized) => ctx.signed_out(),
                Err(e) => {
                    ctx.signed_out();
                    ctx.say(e.to_string(), false);
                }
            },
            Err(e) => {
                ctx.signed_out();
                ctx.say(e.to_string(), false);
            }
        }
    });
    // Sign-in lives at /matinee/login. KeePassium treats every
    // *.benwbooth-nixos.duckdns.org service as one site and ranks logins by path, so
    // each home service signs in at its own /<service>/login and their logins never
    // tie. The /add?link=… magnet address is left alone until it has been read.
    Effect::new(move |_| {
        let stage = ctx.stage.get();
        let Some(w) = web_sys::window() else { return };
        let loc = w.location();
        let path = loc.pathname().unwrap_or_default();
        let target = match stage {
            Stage::SignedOut if path != LOGIN_PATH && path != "/add" => LOGIN_PATH,
            Stage::SignedIn | Stage::Setup if path == LOGIN_PATH => "/",
            _ => return,
        };
        let url = format!("{target}{}", loc.hash().unwrap_or_default());
        if let Ok(h) = w.history() {
            let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&url));
        }
    });
    view! {
        {move || match ctx.stage.get() {
            Stage::Checking => view! { <div class="splash"><Logo big=true/></div> }.into_any(),
            Stage::Setup => view! { <Setup/> }.into_any(),
            Stage::SignedOut => view! { <Login/> }.into_any(),
            Stage::SignedIn => view! { <Shell/> }.into_any(),
        }}
        {move || ctx.toast.get().map(|(text, ok)| view! {
            <div class=if ok { "toast ok" } else { "toast bad" } role="status">{text}</div>
        })}
    }
}

#[component]
fn Logo(#[prop(optional)] big: bool) -> impl IntoView {
    view! {
        <svg class=if big { "logo big" } else { "logo" } viewBox="0 0 48 48" aria-hidden="true">
            <rect x="4" y="10" width="40" height="28" rx="5" fill="var(--accent)"/>
            <g fill="var(--bg)">
                <circle cx="8" cy="16" r="2"/><circle cx="16" cy="16" r="2"/><circle cx="24" cy="16" r="2"/><circle cx="32" cy="16" r="2"/><circle cx="40" cy="16" r="2"/><circle cx="8" cy="32" r="2"/><circle cx="16" cy="32" r="2"/><circle cx="24" cy="32" r="2"/><circle cx="32" cy="32" r="2"/><circle cx="40" cy="32" r="2"/>
                <path d="M21.5 20.5v7l6-3.5z"/>
            </g>
        </svg>
    }
}

#[component]
pub(crate) fn Icon(path: &'static str) -> impl IntoView {
    view! {
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <path d=path/>
        </svg>
    }
}

#[component]
fn Setup() -> impl IntoView {
    let ctx = ctx();
    let display_name = RwSignal::new(String::new());
    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let again = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if password.get_untracked() != again.get_untracked() {
            error.set(Some("The two passwords don't match.".into()));
            return;
        }
        busy.set(true);
        error.set(None);
        let req = SetupRequest {
            username: username.get_untracked(),
            display_name: display_name.get_untracked(),
            password: password.get_untracked(),
        };
        spawn_local(async move {
            match api::setup(&req).await {
                Ok(me) => ctx.signed_in(me),
                Err(e) => error.set(Some(e.to_string())),
            }
            busy.set(false);
        });
    };
    // Suggest a user name from the display name until one is typed.
    let typed_username = RwSignal::new(false);
    view! {
        <main class="center">
            <form class="card narrow-card" on:submit=submit>
                <Logo big=true/>
                <h1>"Welcome to Matinee"</h1>
                <p class="muted">
                    "Make the owner account first. The owner adds the rest of the family, "
                    "approves kids' requests and changes settings."
                </p>
                <label for="dn">"Your name"</label>
                <input id="dn" autocomplete="name" required placeholder="Ben"
                    prop:value=move || display_name.get()
                    on:input=move |ev| {
                        let v = event_target_value(&ev);
                        if !typed_username.get_untracked() {
                            username.set(v.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect());
                        }
                        display_name.set(v);
                    }/>
                <label for="un">"User name"</label>
                <input id="un" autocomplete="username" required autocapitalize="none" spellcheck="false"
                    title="Lowercase letters, digits, '.', '-' and '_'. You sign in with it."
                    prop:value=move || username.get()
                    on:input=move |ev| {
                        typed_username.set(true);
                        username.set(event_target_value(&ev));
                    }/>
                <label for="pw">"Password"</label>
                <input id="pw" type="password" autocomplete="new-password" required
                    minlength=MIN_PASSWORD_CHARS.to_string()
                    prop:value=move || password.get() on:input=move |ev| password.set(event_target_value(&ev))/>
                <label for="pw2">"Password again"</label>
                <input id="pw2" type="password" autocomplete="new-password" required
                    prop:value=move || again.get() on:input=move |ev| again.set(event_target_value(&ev))/>
                <p class="hint">{format!("At least {MIN_PASSWORD_CHARS} characters.")}</p>
                {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
                <button class="primary" disabled=move || busy.get()>
                    {move || if busy.get() { "Creating…" } else { "Create owner account" }}
                </button>
            </form>
        </main>
    }
}

#[component]
fn Login() -> impl IntoView {
    let ctx = ctx();
    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        busy.set(true);
        error.set(None);
        let req = LoginRequest {
            username: username.get_untracked(),
            password: password.get_untracked(),
            device: device_label(),
        };
        spawn_local(async move {
            match api::login(&req).await {
                Ok(me) => {
                    password.set(String::new());
                    ctx.signed_in(me);
                }
                Err(e) => error.set(Some(e.to_string())),
            }
            busy.set(false);
        });
    };
    view! {
        <main class="center">
            <form class="card narrow-card" method="post" action="/api/login" on:submit=submit>
                <Logo big=true/>
                <h1>"Matinee"</h1>
                <p class="muted">"Sign in once on this device. After that, everyone in the family can pick their own profile."</p>
                <label for="un">"User name"</label>
                <input id="un" name="username" autocomplete="username" required autocapitalize="none" spellcheck="false"
                    prop:value=move || username.get() on:input=move |ev| username.set(event_target_value(&ev))/>
                <label for="pw">"Password"</label>
                <input id="pw" name="password" type="password" autocomplete="current-password" required
                    prop:value=move || password.get() on:input=move |ev| password.set(event_target_value(&ev))/>
                {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
                <button class="primary" disabled=move || busy.get()>
                    {move || if busy.get() { "Signing in…" } else { "Sign in" }}
                </button>
            </form>
        </main>
    }
}

#[component]
fn Shell() -> impl IntoView {
    let ctx = ctx();
    let grown = ctx.me.with_untracked(|m| m.as_ref().is_some_and(|m| !matches!(m.role, Role::Kid | Role::Guest)));
    let title = RwSignal::new(library::title_from_hash());
    let open_hash_page = move || {
        if matches!(web_sys::window().and_then(|w| w.location().hash().ok()).as_deref(), Some("#requests" | "#issues")) {
            ctx.page.set(Page::Requests);
        }
    };
    open_hash_page();
    let _hash = window_event_listener(leptos::ev::hashchange, move |_| {
        title.set(library::title_from_hash());
        open_hash_page();
    });
    let pages = move || ctx.me.with(|m| m.as_ref().map(|m| Page::for_role(m.role)).unwrap_or_default());
    // Waiting requests + open problem reports, for approvers.
    let badge = RwSignal::new(0i64);
    let refresh_badge = move || {
        spawn_local(async move {
            if let Ok(b) = api::badges().await {
                badge.set(b.pending_requests + b.open_issues);
            }
        })
    };
    refresh_badge();
    let badge_timer = set_interval_with_handle(refresh_badge, std::time::Duration::from_secs(60)).ok();
    on_cleanup(move || {
        if let Some(t) = badge_timer {
            t.clear();
        }
    });
    Effect::new(move |_| {
        ctx.page.track();
        refresh_badge();
    });
    let _badges = window_event_listener(leptos::ev::Custom::<web_sys::Event>::new("matinee-badges"), move |_| refresh_badge());
    // Phones get five slots: the first four pages and More (a sheet with the rest).
    let more_open = RwSignal::new(false);
    let shown = move || {
        let all = pages();
        if ctx.mobile() && all.len() > 5 { PHONE_BAR.into_iter().filter(|p| all.contains(p)).take(4).collect() } else { all }
    };
    let overflow = move || {
        let all = pages();
        if ctx.mobile() && all.len() > 5 { all.into_iter().filter(|p| !shown().contains(p)).collect() } else { Vec::new() }
    };
    let go = move |p: Page| {
        more_open.set(false);
        ctx.page.set(p);
        if title.get_untracked().is_some() {
            if let Some(w) = web_sys::window() { let _ = w.location().set_hash(""); }
        }
    };
    let nav = move || {
        shown()
            .into_iter()
            .map(|p| {
                view! {
                    <button class="nav-item" class:active=move || ctx.page.get() == p title=p.tip()
                        aria-current=move || (ctx.page.get() == p).then_some("page")
                        on:click=move |_| go(p)>
                        <Icon path=p.icon()/>
                        <span>{p.label()}</span>
                        {(p == Page::Requests).then(|| view! { {move || (badge.get() > 0).then(|| view! { <span class="nav-badge" title="Waiting for you">{badge.get()}</span> })} })}
                    </button>
                }
            })
            .collect_view()
    };
    let more_button = move || {
        let rest = overflow();
        (!rest.is_empty()).then(|| {
            let in_rest = rest.clone();
            let rest_badge = rest.contains(&Page::Requests);
            view! {
                <button class="nav-item" class:active=move || in_rest.contains(&ctx.page.get()) title="More sections"
                    aria-expanded=move || more_open.get().to_string() on:click=move |_| more_open.update(|o| *o = !*o)>
                    <Icon path="M5 12h.01M12 12h.01M19 12h.01"/>
                    <span>"More"</span>
                    {rest_badge.then(|| view! { {move || (badge.get() > 0).then(|| view! { <span class="nav-badge">{badge.get()}</span> })} })}
                </button>
            }
        })
    };
    let more_sheet = move || {
        more_open.get().then(|| view! {
            <div class="sheet-backdrop" on:click=move |_| more_open.set(false)>
                <div class="sources-sheet more-sheet" on:click=|ev| ev.stop_propagation()>
                    {overflow().into_iter().map(|p| view! {
                        <button class="more-item" class:active=move || ctx.page.get() == p on:click=move |_| go(p)>
                            <Icon path=p.icon()/>
                            <span class="grow">
                                <strong>{p.label()}</strong>
                                <span class="muted small">{p.tip()}</span>
                            </span>
                            {(p == Page::Requests).then(|| view! { {move || (badge.get() > 0).then(|| view! { <span class="nav-badge">{badge.get()}</span> })} })}
                        </button>
                    }).collect_view()}
                </div>
            </div>
        })
    };
    // Your name, top right: a menu with Incognito, your profile, switching
    // profile and signing out. While Incognito is on, a small red eye beside it.
    let menu_open = RwSignal::new(false);
    let set_private = move |on: bool| spawn_local(async move {
        match api::set_private(on).await {
            Ok(me) => { ctx.me.set(Some(me)); ctx.say(if on { "Incognito is on: nothing you watch here is saved." } else { "Incognito is off: watching is saved again." }, true) }
            Err(e) => ctx.fail(e),
        }
    });
    let me_button = move || {
        ctx.me.get().map(|me| {
            let on = me.private;
            let may = matches!(me.role, Role::Owner | Role::Adult);
            view! {
                {on.then(|| view! {
                    <button class="private-badge" title="Incognito is on: nothing you watch on this device goes into your history, resume points or Continue Watching. Click to turn it off."
                        on:click=move |_| set_private(false)>
                        <Icon path=EYE_OFF/>
                    </button>
                })}
                <div class="me-wrap">
                    <button class="me-button" class:open=move || menu_open.get() title="Your account: Incognito, profile, sign out" on:click=move |_| menu_open.update(|o| *o = !*o)>
                        <span class="avatar small">{avatar_emoji(&me.avatar)}</span>
                        <span class="me-name">{me.display_name.clone()}</span>
                    </button>
                    {move || menu_open.get().then(|| view! {
                        <div class="menu-catcher" on:click=move |_| menu_open.set(false)></div>
                        <div class="me-menu" role="menu" on:click=move |_| menu_open.set(false)>
                            {may.then(|| view! {
                                <button role="menuitemcheckbox" aria-checked=on.to_string() on:click=move |_| set_private(!on)
                                    title="Watch on this device without it going into your history, resume points or Continue Watching">
                                    <Icon path=EYE_OFF/><span class="grow">"Incognito"</span>{on.then(|| view! { <span class="check">"✓"</span> })}
                                </button>
                                <hr/>
                            })}
                            <button role="menuitem" on:click=move |_| ctx.page.set(Page::Account)>"Profile and devices"</button>
                            <button role="menuitem" on:click=move |_| ctx.picker.set(true)>"Switch profile"</button>
                            <hr/>
                            <button role="menuitem" class="danger" on:click=move |_| spawn_local(async move {
                                let _ = api::logout().await;
                                ctx.signed_out();
                            })>"Sign out"</button>
                        </div>
                    })}
                </div>
            }
        })
    };
    view! {
        <div class="shell" class:mobile=move || ctx.mobile() class:desktop=move || !ctx.mobile()>
            <header class="topbar">
                <div class="brand"><Logo/><span>"Matinee"</span></div>
                <div class="spacer"></div>
                {me_button}
            </header>
            <nav class="nav" aria-label="Sections">{nav}{more_button}</nav>
            {more_sheet}
            <main class="content">
                {move || title.get().filter(|_| grown || ctx.is_kid()).map(|id| view! { <library::TitlePage id=id/> })}
                {move || title.get().is_none().then(|| match ctx.page.get() {
                    Page::Home => view! { <Home/> }.into_any(),
                    Page::Search => view! { <library::Library/> }.into_any(),
                    Page::Calendar => view! { <calendar::Calendar/> }.into_any(),
                    Page::Requests => view! { <requests::Requests/> }.into_any(),
                    Page::Discover => view! { <discover::Discover/> }.into_any(),
                    Page::Downloads => view! { <downloads::Downloads/> }.into_any(),
                    Page::Account => view! { <Account/> }.into_any(),
                    Page::System => view! { <system::System/> }.into_any(),
                })}
            </main>
            {move || ctx.picker.get().then(|| view! { <ProfilePicker/> })}
            {move || ctx.player.get().map(|t| view! { <player::Player target=t/> })}
        </div>
    }
}

#[component]
fn Home() -> impl IntoView {
    let ctx = ctx();
    let name = move || ctx.me.with(|m| m.as_ref().map(|m| m.display_name.clone()).unwrap_or_default());
    let watcher = move || ctx.me.with(|m| m.as_ref().is_some_and(|m| m.role != Role::Guest));
    let kid = ctx.is_kid();
    view! {
        <h1>{move || format!("Hi, {}", name())}</h1>
        {move || watcher().then(|| view! { <library::HomeRows/> })}
        {kid.then(|| view! {
            <div class="card ask-hint">
                <p>"Want something that isn't here? Ask for it, and a grown-up gets a message."</p>
                <button class="primary" on:click=move |_| ctx.page.set(Page::Requests)>"Ask for something"</button>
            </div>
        })}
        {(!kid).then(|| view! {
        <h2>"Coming next"</h2>
        <div class="grid">
            <Plan title="Ready ahead of time" phase=7 text="Follow a show and new episodes download overnight, in the window you choose."/>
            <Plan title="Calendar" phase=9 text="What's coming this week, here and in Hearth's menu bar."/>
        </div>
        })}
    }
}

#[component]
fn Plan(title: &'static str, phase: u8, text: &'static str) -> impl IntoView {
    view! {
        <div class="card plan">
            <span class="pill">{format!("Phase {phase}")}</span>
            <h3>{title}</h3>
            <p class="muted">{text}</p>
        </div>
    }
}


/// Full-screen "Who's watching?" chooser.
#[component]
fn ProfilePicker() -> impl IntoView {
    let ctx = ctx();
    let profiles = RwSignal::new(None::<Vec<Profile>>);
    let asking = RwSignal::new(None::<Profile>);
    let secret = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    spawn_local(async move {
        match api::profiles().await {
            Ok(p) => profiles.set(Some(p)),
            Err(e) => ctx.fail(e),
        }
    });
    let current = move || ctx.me.with(|m| m.as_ref().map(|m| m.id));
    let switch_to = move |p: Profile, secret_value: String| {
        busy.set(true);
        error.set(None);
        spawn_local(async move {
            match api::switch(p.id, &secret_value).await {
                Ok(me) => {
                    ctx.picker.set(false);
                    ctx.signed_in(me);
                }
                Err(ApiError::Unauthorized) => ctx.signed_out(),
                Err(e) => error.set(Some(e.to_string())),
            }
            busy.set(false);
        });
    };
    let pick = move |p: Profile| {
        if Some(p.id) == current() {
            ctx.picker.set(false);
        } else if p.locked {
            secret.set(String::new());
            error.set(None);
            asking.set(Some(p));
        } else {
            switch_to(p, String::new());
        }
    };
    let sign_out = move |_| {
        spawn_local(async move {
            let _ = api::logout().await;
            ctx.signed_out();
        });
    };
    view! {
        <div class="overlay" on:keydown=move |ev| if ev.key() == "Escape" { ctx.picker.set(false) }>
            <div class="picker">
                {move || match asking.get() {
                    None => view! {
                        <h1>"Who's watching?"</h1>
                        <div class="profiles">
                            {move || profiles.get().map(|list| list.into_iter().map(|p| {
                                let q = p.clone();
                                view! {
                                    <button class="profile" class:current=move || Some(q.id) == current()
                                        title=if p.locked { "Asks for a PIN" } else { "" }
                                        on:click=move |_| pick(p.clone())>
                                        <span class="avatar">{avatar_emoji(&q.avatar)}</span>
                                        <span>{q.display_name.clone()}</span>
                                        {q.locked.then(|| view! { <span class="lock" aria-label="PIN">"🔒"</span> })}
                                    </button>
                                }
                            }).collect_view())}
                        </div>
                        <div class="row center-row">
                            <button class="ghost" on:click=move |_| ctx.picker.set(false)>"Cancel"</button>
                            <button class="ghost" title="Sign this device out completely" on:click=sign_out>"Sign out of this device"</button>
                        </div>
                    }.into_any(),
                    Some(p) => {
                        let target = p.clone();
                        // `autofocus` doesn't apply to inserted elements; focus it once it's in.
                        let field = NodeRef::<leptos::html::Input>::new();
                        Effect::new(move |_| {
                            if let Some(el) = field.get() {
                                let _ = el.focus();
                            }
                        });
                        view! {
                            <form class="pin-form" on:submit=move |ev| {
                                ev.prevent_default();
                                switch_to(target.clone(), secret.get_untracked());
                            }>
                                <span class="avatar">{avatar_emoji(&p.avatar)}</span>
                                <h2>{format!("Enter {}'s PIN", p.display_name)}</h2>
                                <p class="muted small">"Or their password, if they haven't set a PIN."</p>
                                <input type="password" autocomplete="off" node_ref=field aria-label="PIN or password"
                                    prop:value=move || secret.get() on:input=move |ev| secret.set(event_target_value(&ev))/>
                                {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
                                <div class="row center-row">
                                    <button type="button" class="ghost" on:click=move |_| asking.set(None)>"Back"</button>
                                    <button class="primary" disabled=move || busy.get()>"Switch"</button>
                                </div>
                            </form>
                        }.into_any()
                    }
                }}
            </div>
        </div>
    }
}

#[component]
fn AvatarChoice(selected: RwSignal<String>) -> impl IntoView {
    view! {
        <div class="avatars" role="radiogroup" aria-label="Picture">
            {AVATARS.iter().map(|&a| view! {
                <button type="button" class="avatar-choice" role="radio" title=a
                    aria-checked=move || (selected.get() == a).to_string()
                    class:selected=move || selected.get() == a
                    on:click=move |_| selected.set(a.to_owned())>
                    {avatar_emoji(a)}
                </button>
            }).collect_view()}
        </div>
    }
}

#[component]
fn HistoryCard(may_clear: bool) -> impl IntoView {
    let ctx = ctx();
    let list = RwSignal::new(None::<Vec<PlayRecord>>);
    let shown = RwSignal::new(20usize);
    let load = move || spawn_local(async move {
        match api::my_history().await {
            Ok(l) => list.set(Some(l)),
            Err(e) => ctx.fail(e),
        }
    });
    load();
    let forget = move |id: i64| spawn_local(async move {
        match api::forget_play(id).await {
            Ok(()) => list.update(|l| if let Some(l) = l { l.retain(|p| p.id != id) }),
            Err(e) => ctx.fail(e),
        }
    });
    let clear = move |_| {
        let ok = web_sys::window().and_then(|w| w.confirm_with_message("Clear your whole history? Continue Watching is emptied too; what you've marked as watched stays. This can't be undone.").ok()).unwrap_or(false);
        if !ok { return; }
        spawn_local(async move {
            match api::clear_history().await {
                Ok(()) => { list.set(Some(Vec::new())); ctx.say("History cleared.", true); }
                Err(e) => ctx.fail(e),
            }
        });
    };
    view! {
        <div class="card">
            <div class="row">
                <h3 class="grow">"Your history"</h3>
                {move || (may_clear && list.with(|l| l.as_ref().is_some_and(|l| !l.is_empty()))).then(|| view! {
                    <button class="danger" title="Remove everything here and empty Continue Watching (watched marks stay)" on:click=clear>"Clear history"</button>
                })}
            </div>
            <p class="muted small">"What you watched, newest first. Nothing watched in Incognito shows here."</p>
            {move || match list.get() {
                None => view! { <p class="muted small">"Loading\u{2026}"</p> }.into_any(),
                Some(l) if l.is_empty() => view! { <p class="muted small">"Nothing in your history."</p> }.into_any(),
                Some(l) => {
                    let total = l.len();
                    view! {
                        <ul class="activity-list">{l.into_iter().take(shown.get()).map(|p| { let id = p.id; let tid = p.title_id; view! {
                            <li>
                                <span class="activity-poster">{p.poster.clone().map(|i| view! { <img src=crate::library::img(&i, 100) alt="" loading="lazy"/> })}</span>
                                <span class="grow">
                                    {match tid {
                                        Some(t) => view! { <a href=format!("#title/{t}")>{p.title.clone()}</a> }.into_any(),
                                        None => view! { <span>{p.title.clone()}</span> }.into_any(),
                                    }}
                                    {p.episode.clone().map(|e| view! { <span class="muted small">{format!(" · {e}")}</span> })}
                                    <div class="muted small">{crate::when(&p.last_seen)}{(!p.device.is_empty()).then(|| format!(" · {}", p.device))}{(p.position > 0.0).then(|| format!(" · up to {} min", (p.position / 60.0).round() as i64))}</div>
                                </span>
                                {may_clear.then(|| view! { <button class="ghost mini" title="Remove from your history (and Continue Watching)" on:click=move |_| forget(id)>"×"</button> })}
                            </li>
                        } }).collect_view()}</ul>
                        {(total > shown.get()).then(|| view! { <div class="row center"><button class="ghost" on:click=move |_| shown.update(|n| *n += 50)>"Show more"</button></div> })}
                    }.into_any()
                }
            }}
        </div>
    }
}

#[component]
fn Account() -> impl IntoView {
    let ctx = ctx();
    let me = ctx.me.get_untracked().expect("signed in");
    let role = me.role;
    let name = RwSignal::new(me.display_name.clone());
    let avatar = RwSignal::new(me.avatar.clone());
    let save_profile = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let update = UserUpdate {
            display_name: Some(name.get_untracked()),
            avatar: Some(avatar.get_untracked()),
            ..Default::default()
        };
        spawn_local(async move {
            match api::update_me(&update).await {
                Ok(me) => {
                    ctx.me.set(Some(me));
                    ctx.say("Saved.", true);
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let can_manage_secrets = !matches!(role, Role::Kid | Role::Guest);
    view! {
        <h1>"Profile"</h1>
        <form class="card" on:submit=save_profile>
            <h3>"Name and picture"</h3>
            <label for="dn">"Name"</label>
            <input id="dn" prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/>
            <label>"Picture"</label>
            <AvatarChoice selected=avatar/>
            <div class="row"><button class="primary">"Save"</button></div>
        </form>
        {can_manage_secrets.then(|| view! { <PrivateCard/> })}
        <HistoryCard may_clear=matches!(role, Role::Owner | Role::Adult)/>
        <LayoutCard/>
        <family::NotificationsCard/>
        {can_manage_secrets.then(|| view! { <PasswordCard/><PinCard has_pin=me.has_pin/><system::TokensCard/> })}
        <SessionsCard/>
        <div class="card">
            <h3>"Sign out"</h3>
            <p class="muted">"Signs this device out completely. To hand it to someone else in the family, use Switch profile instead."</p>
            <div class="row">
                <button on:click=move |_| ctx.picker.set(true)>"Switch profile"</button>
                <button class="danger" on:click=move |_| spawn_local(async move {
                    let _ = api::logout().await;
                    ctx.signed_out();
                })>"Sign out"</button>
            </div>
        </div>
    }
}

const EYE_OFF: &str = "M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24M1 1l22 22";

/// Private mode for this device (owners and adults): nothing watched is saved.
#[component]
fn PrivateCard() -> impl IntoView {
    let ctx = ctx();
    let private = move || ctx.me.with(|m| m.as_ref().is_some_and(|m| m.private));
    let set = move |on: bool| {
        spawn_local(async move {
            match api::set_private(on).await {
                Ok(me) => {
                    ctx.me.set(Some(me));
                    ctx.say(if on { "Private mode on. Nothing you watch here is saved." } else { "Private mode off. Watching is saved again." }, true);
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    view! {
        <div class="card">
            <h3>"Private mode"</h3>
            <p class="muted">
                "While it's on, nothing you watch on this device is saved: no resume points, nothing marked watched, "
                "nothing in Continue watching, and nothing in the activity history. Playback works as usual. "
                "It stays on for this device until you turn it off, switch profile or sign out."
            </p>
            <div class="segmented">
                <button type="button" title="Save what you watch, as usual" class:selected=move || !private()
                    aria-pressed=move || (!private()).to_string() on:click=move |_| set(false)>"Save my watching"</button>
                <button type="button" title="Don't save anything you watch on this device" class:selected=private
                    aria-pressed=move || private().to_string() on:click=move |_| set(true)>"Private"</button>
            </div>
        </div>
    }
}

#[component]
fn LayoutCard() -> impl IntoView {
    let ctx = ctx();
    let option = move |pref: LayoutPref, label: &'static str, tip: &'static str| {
        view! {
            <button type="button" title=tip class:selected=move || ctx.layout.get() == pref
                aria-pressed=move || (ctx.layout.get() == pref).to_string()
                on:click=move |_| {
                    pref.save();
                    ctx.layout.set(pref);
                }>{label}</button>
        }
    };
    view! {
        <div class="card">
            <h3>"Layout on this device"</h3>
            <div class="segmented">
                {option(LayoutPref::Auto, "Automatic", "Phone layout on narrow screens, desktop layout on wide ones")}
                {option(LayoutPref::Desktop, "Desktop", "Sidebar on the left, more on screen")}
                {option(LayoutPref::Mobile, "Mobile", "Big touch targets and tabs at the bottom")}
            </div>
        </div>
    }
}

#[component]
fn PasswordCard() -> impl IntoView {
    let ctx = ctx();
    let current = RwSignal::new(String::new());
    let new = RwSignal::new(String::new());
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let change = PasswordChange { current: current.get_untracked(), new: new.get_untracked() };
        spawn_local(async move {
            match api::change_password(&change).await {
                Ok(()) => {
                    current.set(String::new());
                    new.set(String::new());
                    ctx.say("Password changed. Your other devices need to sign in again.", true);
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    view! {
        <form class="card" on:submit=submit>
            <h3>"Password"</h3>
            <input class="visually-hidden" autocomplete="username" readonly tabindex="-1" aria-hidden="true"
                prop:value=move || ctx.me.with(|m| m.as_ref().map(|m| m.username.clone()).unwrap_or_default())/>
            <label for="cur">"Current password"</label>
            <input id="cur" type="password" autocomplete="current-password"
                prop:value=move || current.get() on:input=move |ev| current.set(event_target_value(&ev))/>
            <label for="new">"New password"</label>
            <input id="new" type="password" autocomplete="new-password" minlength=MIN_PASSWORD_CHARS.to_string()
                prop:value=move || new.get() on:input=move |ev| new.set(event_target_value(&ev))/>
            <div class="row"><button class="primary">"Change password"</button></div>
        </form>
    }
}

#[component]
fn PinCard(has_pin: bool) -> impl IntoView {
    let ctx = ctx();
    let has = RwSignal::new(has_pin);
    let pin = RwSignal::new(String::new());
    let set_pin = move |value: String| {
        spawn_local(async move {
            match api::change_pin(&value).await {
                Ok(()) => {
                    has.set(!value.is_empty());
                    pin.set(String::new());
                    ctx.say(if value.is_empty() { "PIN removed." } else { "PIN set." }, true);
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    view! {
        <form class="card" on:submit=move |ev| {
            ev.prevent_default();
            set_pin(pin.get_untracked());
        }>
            <h3>"Profile PIN"</h3>
            <p class="muted">
                "Asked for when someone switches to your profile on a shared device, so the kids can't. "
                "Without a PIN your password is asked instead."
            </p>
            <label for="pin">{move || if has.get() { "New PIN" } else { "PIN (4 to 6 digits)" }}</label>
            <input id="pin" type="password" inputmode="numeric" autocomplete="off" pattern="[0-9]{4,6}"
                prop:value=move || pin.get() on:input=move |ev| pin.set(event_target_value(&ev))/>
            <div class="row">
                <button class="primary">{move || if has.get() { "Change PIN" } else { "Set PIN" }}</button>
                {move || has.get().then(|| view! {
                    <button type="button" class="danger" on:click=move |_| set_pin(String::new())>"Remove PIN"</button>
                })}
            </div>
        </form>
    }
}

#[component]
fn SessionsCard() -> impl IntoView {
    let ctx = ctx();
    let sessions = RwSignal::new(None::<Vec<SessionRow>>);
    let load = move || {
        spawn_local(async move {
            match api::sessions().await {
                Ok(s) => sessions.set(Some(s)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    load();
    view! {
        <div class="card">
            <h3>"Signed-in devices"</h3>
            <ul class="list">
                {move || sessions.get().map(|list| list.into_iter().map(|s| {
                    let id = s.id;
                    view! {
                        <li>
                            <div>
                                <div>{if s.device.is_empty() { "Unknown device".to_owned() } else { s.device.clone() }}
                                    {s.current.then(|| view! { <span class="pill">"This device"</span> })}</div>
                                <div class="muted small">{format!("Last used {}", when(&s.last_seen))}</div>
                            </div>
                            {(!s.current).then(|| view! {
                                <button class="ghost danger" title="Sign that device out"
                                    on:click=move |_| spawn_local(async move {
                                        match api::end_session(id).await {
                                            Ok(()) => load(),
                                            Err(e) => ctx.fail(e),
                                        }
                                    })>"Sign out"</button>
                            })}
                        </li>
                    }
                }).collect_view())}
            </ul>
        </div>
    }
}

#[component]
pub(crate) fn Accounts() -> impl IntoView {
    let ctx = ctx();
    let users = RwSignal::new(None::<Vec<UserRow>>);
    let editing = RwSignal::new(None::<i64>);
    let family = RwSignal::new(None::<i64>);
    let adding = RwSignal::new(false);
    let load = move || {
        spawn_local(async move {
            match api::users().await {
                Ok(u) => users.set(Some(u)),
                Err(e) => ctx.fail(e),
            }
        })
    };
    load();
    view! {
        <div class="title-row">
            <h2>"People"</h2>
            <button class="primary" title="Add someone in the family" on:click=move |_| adding.set(true)>"Add person"</button>
        </div>
        {move || adding.get().then(|| view! { <NewUserCard done=Callback::new(move |added: bool| {
            adding.set(false);
            if added { load() }
        })/> })}
        <div class="card">
            <ul class="list">
                {move || users.get().map(|list| list.into_iter().map(|u| {
                    let id = u.id;
                    let row = u.clone();
                    view! {
                        <li class:disabled=u.disabled>
                            <span class="avatar small">{avatar_emoji(&u.avatar)}</span>
                            <div class="grow">
                                <div>{u.display_name.clone()}" "<span class="muted small">{format!("@{}", u.username)}</span></div>
                                <div class="muted small">
                                    {u.role.label()}
                                    {u.disabled.then_some(" · disabled")}
                                    {(!u.has_password).then_some(" · profile picker only")}
                                    {u.has_pin.then_some(" · PIN")}
                                </div>
                            </div>
                            {(u.role != Role::Owner && u.role != Role::Guest).then(|| view! {
                                <button class="ghost" title=if u.role == Role::Kid { "What they can watch, when, approvals and what they watched" } else { "Requests: weekly limit, auto-approve, approving the kids'" }
                                    on:click=move |_| family.set(if family.get_untracked() == Some(id) { None } else { Some(id) })>
                                    {if u.role == Role::Kid { "Family rules" } else { "Requests" }}
                                </button>
                            })}
                            <button class="ghost" title="Change role, password, PIN, or remove"
                                on:click=move |_| editing.set(if editing.get_untracked() == Some(id) { None } else { Some(id) })>
                                "Edit"
                            </button>
                        </li>
                        {let (r, n) = (u.role, u.display_name.clone()); move || (family.get() == Some(id)).then(|| { let n = n.clone(); view! {
                            <li class="edit-row"><family::FamilyPanel user_id=id role=r name=n/></li>
                        } })}
                        {move || (editing.get() == Some(id)).then(|| view! {
                            <li class="edit-row"><EditUser user=row.clone() done=Callback::new(move |_: ()| {
                                editing.set(None);
                                load();
                            })/></li>
                        })}
                    }
                }).collect_view())}
            </ul>
        </div>
        <p class="muted small">
            "Kids see only titles you approve once family rules arrive (phase 3). "
            "A kid without a password can only be picked from Switch profile on a device someone already signed in to."
        </p>
    }
}

#[component]
fn RoleChoice(selected: RwSignal<Role>) -> impl IntoView {
    view! {
        <div class="segmented">
            {Role::ALL.into_iter().map(|r| view! {
                <button type="button" title=r.describe() class:selected=move || selected.get() == r
                    aria-pressed=move || (selected.get() == r).to_string()
                    on:click=move |_| selected.set(r)>{r.label()}</button>
            }).collect_view()}
        </div>
        <p class="hint">{move || selected.get().describe()}</p>
    }
}

#[component]
fn NewUserCard(done: Callback<bool>) -> impl IntoView {
    let ctx = ctx();
    let display_name = RwSignal::new(String::new());
    let username = RwSignal::new(String::new());
    let typed_username = RwSignal::new(false);
    let role = RwSignal::new(Role::Kid);
    let password = RwSignal::new(String::new());
    let pin = RwSignal::new(String::new());
    let avatar = RwSignal::new(AVATARS[5].to_owned());
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let user = NewUser {
            username: username.get_untracked(),
            display_name: display_name.get_untracked(),
            role: role.get_untracked(),
            password: password.get_untracked(),
            pin: pin.get_untracked(),
            avatar: avatar.get_untracked(),
        };
        spawn_local(async move {
            match api::create_user(&user).await {
                Ok(u) => {
                    ctx.say(format!("Added {}.", u.display_name), true);
                    done.run(true);
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    view! {
        <form class="card" on:submit=submit>
            <h3>"Add person"</h3>
            <label for="nd">"Name"</label>
            <input id="nd" required prop:value=move || display_name.get() on:input=move |ev| {
                let v = event_target_value(&ev);
                if !typed_username.get_untracked() {
                    username.set(v.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect());
                }
                display_name.set(v);
            }/>
            <label for="nu">"User name"</label>
            <input id="nu" required autocapitalize="none" spellcheck="false" autocomplete="off"
                prop:value=move || username.get() on:input=move |ev| {
                    typed_username.set(true);
                    username.set(event_target_value(&ev));
                }/>
            <label>"Role"</label>
            <RoleChoice selected=role/>
            <label for="np">{move || if role.get().needs_pin_to_switch() { "Password" } else { "Password (optional)" }}</label>
            <input id="np" type="password" autocomplete="new-password"
                required=move || role.get().needs_pin_to_switch()
                prop:value=move || password.get() on:input=move |ev| password.set(event_target_value(&ev))/>
            <p class="hint">"Lets them sign in on their own devices. Leave it empty for a young kid who only uses shared screens."</p>
            <label for="npin">"PIN (optional)"</label>
            <input id="npin" type="password" inputmode="numeric" pattern="[0-9]{4,6}" autocomplete="off"
                prop:value=move || pin.get() on:input=move |ev| pin.set(event_target_value(&ev))/>
            <p class="hint">"Asked for when switching to this profile."</p>
            <label>"Picture"</label>
            <AvatarChoice selected=avatar/>
            <div class="row">
                <button type="button" class="ghost" on:click=move |_| done.run(false)>"Cancel"</button>
                <button class="primary">"Add"</button>
            </div>
        </form>
    }
}

#[component]
fn EditUser(user: UserRow, done: Callback<()>) -> impl IntoView {
    let ctx = ctx();
    let id = user.id;
    let role = RwSignal::new(user.role);
    let display_name = RwSignal::new(user.display_name.clone());
    let password = RwSignal::new(String::new());
    let pin = RwSignal::new(String::new());
    let avatar = RwSignal::new(user.avatar.clone());
    let save = move |update: UserUpdate, message: String| {
        spawn_local(async move {
            match api::update_user(id, &update).await {
                Ok(_) => {
                    ctx.say(message, true);
                    done.run(());
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let name = user.display_name.clone();
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let p = password.get_untracked();
        let n = pin.get_untracked();
        save(
            UserUpdate {
                display_name: Some(display_name.get_untracked()),
                role: Some(role.get_untracked()),
                avatar: Some(avatar.get_untracked()),
                password: (!p.is_empty()).then_some(p),
                pin: (!n.is_empty()).then_some(n),
                disabled: None,
                ..Default::default()
            },
            "Saved.".into(),
        );
    };
    let disabled = user.disabled;
    let remove_name = name.clone();
    view! {
        <form class="edit" on:submit=submit>
            <label>"Name"</label>
            <input prop:value=move || display_name.get() on:input=move |ev| display_name.set(event_target_value(&ev))/>
            <label>"Role"</label>
            <RoleChoice selected=role/>
            <label>{if user.has_password { "New password" } else { "Set a password" }}</label>
            <input type="password" autocomplete="new-password" placeholder="Leave empty to keep"
                prop:value=move || password.get() on:input=move |ev| password.set(event_target_value(&ev))/>
            <label>{if user.has_pin { "New PIN" } else { "Set a PIN" }}</label>
            <input type="password" inputmode="numeric" autocomplete="off" placeholder="Leave empty to keep"
                prop:value=move || pin.get() on:input=move |ev| pin.set(event_target_value(&ev))/>
            <label>"Picture"</label>
            <AvatarChoice selected=avatar/>
            <div class="row wrap">
                <button class="primary">"Save"</button>
                {user.has_pin.then(|| view! {
                    <button type="button" on:click=move |_| save(
                        UserUpdate { pin: Some(String::new()), ..Default::default() }, "PIN removed.".into())>"Remove PIN"</button>
                })}
                <button type="button" title=if disabled { "Let them sign in again" } else { "Stop them signing in, keep their history" }
                    on:click=move |_| save(
                        UserUpdate { disabled: Some(!disabled), ..Default::default() },
                        if disabled { "Enabled." } else { "Disabled; their devices are signed out." }.into())>
                    {if disabled { "Enable" } else { "Disable" }}
                </button>
                <button type="button" class="danger" title="Delete the account and its history"
                    on:click=move |_| {
                        let ok = web_sys::window()
                            .and_then(|w| w.confirm_with_message(&format!("Delete {remove_name}'s account and history? This can't be undone.")).ok())
                            .unwrap_or(false);
                        if ok {
                            spawn_local(async move {
                                match api::delete_user(id).await {
                                    Ok(()) => {
                                        ctx.say("Deleted.", true);
                                        done.run(());
                                    }
                                    Err(e) => ctx.fail(e),
                                }
                            });
                        }
                    }>"Delete"</button>
            </div>
        </form>
    }
}
