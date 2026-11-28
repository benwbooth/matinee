use std::path::PathBuf;

/// Settings from `MATINEE_*` environment variables.
#[derive(Debug, Clone)]
pub struct Config {
    /// Address to listen on (plain HTTP; TLS comes from the reverse proxy).
    pub listen: String,
    pub db_url: String,
    /// The built web UI. Defaults to `../share/matinee/web` next to the executable.
    pub web_dir: Option<PathBuf>,
}

impl Config {
    pub fn from_env() -> Config {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let web_dir = var("MATINEE_WEB_DIR").map(PathBuf::from).or_else(|| {
            let exe = std::env::current_exe().ok()?;
            let dir = exe.parent()?.parent()?.join("share/matinee/web");
            dir.join("index.html").exists().then_some(dir)
        });
        Config {
            listen: var("MATINEE_LISTEN").unwrap_or_else(|| "0.0.0.0:8797".into()),
            db_url: var("MATINEE_DB").unwrap_or_else(|| "sqlite://matinee.db".into()),
            web_dir,
        }
    }
}
