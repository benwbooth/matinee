use std::path::PathBuf;

/// Settings from `MATINEE_*` environment variables.
#[derive(Debug, Clone)]
pub struct Config {
    /// Address to listen on (plain HTTP; TLS comes from the reverse proxy).
    pub listen: String,
    pub db_url: String,
    /// Backups and other files Matinee keeps (`MATINEE_DATA_DIR`, default: the
    /// database's folder).
    pub data_dir: PathBuf,
    /// The built web UI. Defaults to `../share/matinee/web` next to the executable.
    pub web_dir: Option<PathBuf>,
    /// Memory-only folder (tmpfs) for debrid streams (`MATINEE_RAM_DIR`,
    /// default /dev/shm): nothing of them ever goes on a disk.
    pub ram_dir: PathBuf,
}

impl Config {
    pub fn from_env() -> Config {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let web_dir = var("MATINEE_WEB_DIR").map(PathBuf::from).or_else(|| {
            let exe = std::env::current_exe().ok()?;
            let dir = exe.parent()?.parent()?.join("share/matinee/web");
            dir.join("index.html").exists().then_some(dir)
        });
        let db_url = var("MATINEE_DB").unwrap_or_else(|| "sqlite://matinee.db".into());
        let data_dir = var("MATINEE_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| {
            db_file(&db_url).and_then(|f| f.parent().map(PathBuf::from)).filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| ".".into())
        });
        let ram_dir = var("MATINEE_RAM_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/dev/shm/matinee"));
        Config { listen: var("MATINEE_LISTEN").unwrap_or_else(|| "0.0.0.0:8797".into()), db_url, data_dir, web_dir, ram_dir }
    }
}

/// The database file in a `sqlite://path?options` URL.
pub fn db_file(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("sqlite://").or_else(|| url.strip_prefix("sqlite:"))?;
    let path = rest.split('?').next()?;
    (!path.is_empty() && path != ":memory:").then(|| PathBuf::from(path))
}
