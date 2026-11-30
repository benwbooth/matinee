use anyhow::{Context, Result};
use matinee_server::{AppState, accounts, backup, config, config::Config, logs::Logs, open_db, router, tasks::Scheduler};
use std::io::{BufRead, IsTerminal};

const USAGE: &str = "usage:
  matinee-server [serve]              run the server (configured by MATINEE_* variables)
  matinee-server reset-password USER  set an account's password (read from the terminal or stdin)";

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
    state.sessions.start_reaper();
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
