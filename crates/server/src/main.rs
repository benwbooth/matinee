use anyhow::{Context, Result};
use matinee_server::{AppState, accounts, backup, config, config::Config, logs::Logs, open_db, router, tasks::Scheduler};
use std::io::{BufRead, IsTerminal};

const USAGE: &str = "usage:
  matinee-server [serve]              run the server (configured by MATINEE_* variables)
  matinee-server reset-password USER  set an account's password (read from the terminal or stdin)
  matinee-server indexer-test DEF.yml QUERY [movie|tv SEASON EPISODE]
                                      run one search with a definition file (proxy: MATINEE_TEST_PROXY)
  matinee-server check-definitions DIR
                                      parse every definition file in DIR and report failures
  matinee-server indexers ACTION      import-jackett, import-prowlarr, test-all,
                                      preview-arrs, switch-arrs, switch-back
                                      (the System › Indexers buttons, run against the database)
  matinee-server acquire takeover-radarr
                                      Matinee takes over movies from Radarr (needs Radarr's queue empty)
  matinee-server acquire takeover-sonarr
                                      Matinee takes over shows from Sonarr (needs Sonarr's queue empty)
  matinee-server acquire takeover-sportarr
                                      Matinee takes over sports from Sportarr (needs Sportarr's queue empty)
  matinee-server cleanup import-legacy
                                      Reads which download each old file came from, and the keep tags
  matinee-server cleanup run          One clean-up pass now (Practice run unless switched off)";

#[tokio::main]
async fn main() -> Result<()> {
    let logs = Logs::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | ["serve"] => serve(logs).await,
        ["reset-password", user] => {
            let password = if std::io::stdin().is_terminal() {
                let p = rpassword::prompt_password("New password: ")?;
                if p != rpassword::prompt_password("Again: ")? {
                    anyhow::bail!("passwords don't match");
                }
                p
            } else {
                std::io::stdin().lock().lines().next().context("no password on stdin")??
            };
            let pool = open_db(&Config::from_env().db_url).await?;
            accounts::reset_password(&pool, user, &password).await?;
            println!("{user}: password set; their devices are signed out");
            Ok(())
        }
        ["indexer-test", def, query, rest @ ..] => indexer_test(def, query, rest).await,
        ["indexers", action] => indexers_cli(logs, action).await,
        ["cleanup", which @ ("import-legacy" | "run")] => {
            let config = Config::from_env();
            let pool = open_db(&config.db_url).await?;
            let state = AppState::new(pool, config, logs).await?;
            let done = if *which == "run" { matinee_server::retention::run(&state).await? } else { matinee_server::retention::legacy::import(&state).await? };
            println!("{done}");
            Ok(())
        }
        ["acquire", which @ ("takeover-radarr" | "takeover-sonarr" | "takeover-sportarr")] => {
            let config = Config::from_env();
            let pool = open_db(&config.db_url).await?;
            let state = AppState::new(pool, config, logs).await?;
            let done = match *which {
                "takeover-radarr" => matinee_server::acquire::movies::takeover_radarr(&state).await?,
                "takeover-sonarr" => matinee_server::acquire::series::takeover_sonarr(&state).await?,
                _ => matinee_server::acquire::leagues::takeover_sportarr(&state).await?,
            };
            println!("{done}");
            println!("Restart Matinee so the running server picks up the change.");
            Ok(())
        }
        ["check-definitions", dir] => {
            let (mut ok, mut bad) = (0, 0);
            for e in std::fs::read_dir(dir)? {
                let path = e?.path();
                if path.extension().is_some_and(|x| x == "yml") {
                    match matinee_server::indexers::definition::Definition::parse(&std::fs::read_to_string(&path)?) {
                        Ok(_) => ok += 1,
                        Err(e) => {
                            bad += 1;
                            println!("{}: {e}", path.display());
                        }
                    }
                }
            }
            println!("{ok} parsed, {bad} failed");
            Ok(())
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}

async fn serve(logs: Logs) -> Result<()> {
    let config = Config::from_env();
    if let Some(file) = config::db_file(&config.db_url) {
        std::fs::create_dir_all(&config.data_dir).ok();
        backup::apply_pending_restore(&config.data_dir, &file)?;
    }
    let pool = open_db(&config.db_url).await.with_context(|| format!("opening {}", config.db_url))?;
    let listener = tokio::net::TcpListener::bind(&config.listen).await.with_context(|| format!("listening on {}", config.listen))?;
    tracing::info!("matinee listening on http://{}", config.listen);
    let state = AppState::new(pool, config, logs).await?;
    Scheduler::start(state.clone()).await?;
    matinee_server::qbit::Qbit::start(state.clone());
    matinee_server::debrid::Debrid::start(state.clone());
    // Debrid streams' memory folder starts empty (nothing left from before).
    let _ = std::fs::remove_dir_all(&state.config.ram_dir);
    let _ = std::fs::create_dir_all(&state.config.ram_dir);
    state.sessions.start_reaper();
    matinee_server::indexers::Indexers::start(state.clone());
    matinee_server::acquire::start(&state).await;
    matinee_server::notify::follow_replies(state.clone());
    let app = router(state);
    axum::serve(listener, app).with_graceful_shutdown(shutdown()).await?;
    Ok(())
}

async fn shutdown() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}

/// The owner's indexer buttons, from the command line (works before any account exists).
async fn indexers_cli(logs: Logs, action: &str) -> Result<()> {
    use matinee_server::indexers::{self, arrs};
    let config = Config::from_env();
    let pool = open_db(&config.db_url).await?;
    let state = AppState::new(pool, config, logs).await?;
    state.indexers.load(&state);
    indexers::seal_existing(&state).await;
    let show = |list: Vec<matinee_core::ArrSwitch>| {
        for a in list {
            println!("{}:", a.app);
            for (label, items) in [("  moves", &a.changed), ("  adds", &a.added), ("  leaves", &a.left)] {
                for i in items {
                    println!("{label}: {i}");
                }
            }
            if let Some(e) = a.error {
                println!("  ERROR: {e}");
            }
        }
    };
    match action {
        "import-jackett" => println!("imported {} from Jackett", indexers::import_jackett(&state).await?),
        "import-prowlarr" => println!("{}", indexers::import_prowlarr(&state).await?),
        "test-all" => {
            let ids: Vec<(i64, String)> = sqlx::query_as("SELECT id, name FROM indexers WHERE enabled = 1 ORDER BY name").fetch_all(&state.db).await?;
            for (id, name) in ids {
                match indexers::test_one(&state, id).await {
                    Ok(m) => println!("ok   {name}: {m}"),
                    Err(e) => println!("FAIL {name}: {e}"),
                }
            }
        }
        "preview-arrs" => show(arrs::switch_over(&state, false, None).await),
        "switch-arrs" => show(arrs::switch_over(&state, true, None).await),
        "switch-back" => show(arrs::switch_back_all(&state, None).await.map_err(|e| anyhow::anyhow!("{e:?}"))?),
        _ => anyhow::bail!("unknown action {action}\n{USAGE}"),
    }
    Ok(())
}

async fn indexer_test(def: &str, query: &str, rest: &[&str]) -> Result<()> {
    use matinee_server::indexers::{definition::Definition, engine};
    let def = Definition::parse(&std::fs::read_to_string(def)?)?;
    let settings = def.defaults();
    let ix = engine::Indexer { id: 0, name: def.name.clone(), def, settings, session: None, pace: None, debug: true, flare: None, clearance: Default::default() };
    let mut b = reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).user_agent(matinee_server::indexers::USER_AGENT);
    if let Ok(p) = std::env::var("MATINEE_TEST_PROXY") {
        b = b.proxy(reqwest::Proxy::all(p)?);
    }
    let http = b.build()?;
    let mut q = engine::Query { keywords: query.to_owned(), mode: "search".into(), ..Default::default() };
    match rest {
        ["movie", ..] => {
            q.mode = "movie-search".into();
            q.categories = vec![2000];
        }
        ["tv", s, e, ..] => {
            q.mode = "tv-search".into();
            q.categories = vec![5000];
            q.season = s.parse().ok();
            q.episode = e.parse().ok();
        }
        _ => {}
    }
    let t = std::time::Instant::now();
    let rows = engine::search(&http, &ix, &q).await?;
    println!("{} results in {:?}", rows.len(), t.elapsed());
    for r in rows.iter().take(8) {
        println!("  {} | {} B | S{:?} | hash {:?} | cats {:?} | dl {:?} | resolve {}", r.title, r.size, r.seeders, r.infohash, r.categories, r.download, r.needs_resolve);
    }
    if let Some(r) = rows.iter().find(|r| r.needs_resolve) {
        match engine::resolve(&http, &ix, r).await {
            Ok(x) => println!("resolved: magnet {:?} download {:?}", x.magnet.map(|m| m.chars().take(70).collect::<String>()), x.download),
            Err(e) => println!("resolve failed: {e}"),
        }
    }
    Ok(())
}
