//! Premiumize's API (https://www.premiumize.me/api).

use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Clone)]
pub struct Premiumize {
    http: reqwest::Client,
    base: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Account {
    pub customer_id: Option<Value>,
    /// Unix time the subscription ends.
    pub premium_until: Option<f64>,
    /// Fair-use points used, 0..1.
    pub limit_used: Option<f64>,
    pub space_used: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Transfer {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub message: Option<String>,
    /// waiting, queued, running, finished, seeding, error, deleted, banned, timeout
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub progress: Option<f64>,
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub file_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub size: Option<f64>,
    #[serde(default)]
    pub link: Option<String>,
}

/// A file to fetch: its path inside the download and a direct link.
#[derive(Debug, Clone, PartialEq, serde::Serialize, Deserialize)]
pub struct RemoteFile {
    pub path: String,
    pub size: u64,
    pub link: String,
}

#[derive(Debug)]
pub enum PmError {
    /// The key is wrong or the account isn't premium.
    Auth(String),
    RateLimited,
    Other(String),
}

impl std::fmt::Display for PmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PmError::Auth(m) => write!(f, "Premiumize refused the API key: {m}"),
            PmError::RateLimited => write!(f, "Premiumize is rate limiting Matinee"),
            PmError::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for PmError {}

type R<T> = Result<T, PmError>;

impl Premiumize {
    pub fn new(base: &str) -> Premiumize {
        Premiumize {
            http: reqwest::Client::builder().timeout(Duration::from_secs(40)).build().expect("HTTP client"),
            base: base.trim_end_matches('/').to_owned(),
        }
    }

    async fn call(&self, key: &str, method: reqwest::Method, path: &str, query: &[(&str, &str)], form: &[(&str, &str)]) -> R<Value> {
        if key.is_empty() {
            return Err(PmError::Auth("no API key set".into()));
        }
        let mut req = self.http.request(method, format!("{}/{path}", self.base)).query(&[("apikey", key)]).query(query);
        if !form.is_empty() {
            req = req.form(form);
        }
        let res = req.send().await.map_err(|e| PmError::Other(format!("can't reach Premiumize ({})", e.without_url())))?;
        let status = res.status();
        if status.as_u16() == 429 {
            return Err(PmError::RateLimited);
        }
        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err(PmError::Auth(format!("HTTP {}", status.as_u16())));
        }
        let body: Value = res.json().await.map_err(|e| PmError::Other(format!("unexpected reply from Premiumize: {e}")))?;
        if body.get("status").and_then(Value::as_str) == Some("error") {
            let msg = body.get("message").and_then(Value::as_str).unwrap_or("error").to_owned();
            let lower = msg.to_lowercase();
            if lower.contains("customer_id") || lower.contains("api key") || lower.contains("not logged in") || lower.contains("premium") && lower.contains("expired") {
                return Err(PmError::Auth(msg));
            }
            if lower.contains("too many") || lower.contains("rate") {
                return Err(PmError::RateLimited);
            }
            return Err(PmError::Other(msg));
        }
        Ok(body)
    }

    pub async fn account(&self, key: &str) -> R<Account> {
        let v = self.call(key, reqwest::Method::GET, "account/info", &[], &[]).await?;
        serde_json::from_value(v).map_err(|e| PmError::Other(e.to_string()))
    }

    /// Which hashes Premiumize already has, in batches of 50.
    pub async fn cached(&self, key: &str, hashes: &[String]) -> R<Vec<bool>> {
        let mut out = Vec::with_capacity(hashes.len());
        for chunk in hashes.chunks(50) {
            let items: Vec<(&str, &str)> = chunk.iter().map(|h| ("items[]", h.as_str())).collect();
            let v = self.call(key, reqwest::Method::GET, "cache/check", &items, &[]).await?;
            let list = v.get("response").and_then(Value::as_array).cloned().unwrap_or_default();
            out.extend((0..chunk.len()).map(|i| list.get(i).and_then(Value::as_bool).unwrap_or(false)));
        }
        Ok(out)
    }

    pub async fn create(&self, key: &str, src: &str) -> R<(String, String)> {
        let v = self.call(key, reqwest::Method::POST, "transfer/create", &[], &[("src", src)]).await?;
        let id = v.get("id").and_then(Value::as_str).ok_or_else(|| PmError::Other("Premiumize didn't return a transfer".into()))?;
        Ok((id.to_owned(), v.get("name").and_then(Value::as_str).unwrap_or_default().to_owned()))
    }

    /// The files of a cached torrent with direct links, without creating a transfer.
    pub async fn directdl(&self, key: &str, src: &str) -> R<Vec<RemoteFile>> {
        let v = self.call(key, reqwest::Method::POST, "transfer/directdl", &[], &[("src", src)]).await?;
        let list = v.get("content").and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(list
            .iter()
            .filter_map(|f| {
                Some(RemoteFile {
                    path: f.get("path")?.as_str()?.to_owned(),
                    size: f.get("size").and_then(|s| s.as_u64().or_else(|| s.as_str().and_then(|x| x.parse().ok()))).unwrap_or(0),
                    link: f.get("link")?.as_str()?.to_owned(),
                })
            })
            .collect())
    }

    pub async fn transfers(&self, key: &str) -> R<Vec<Transfer>> {
        let v = self.call(key, reqwest::Method::GET, "transfer/list", &[], &[]).await?;
        serde_json::from_value(v.get("transfers").cloned().unwrap_or(Value::Array(vec![]))).map_err(|e| PmError::Other(e.to_string()))
    }

    pub async fn delete_transfer(&self, key: &str, id: &str) -> R<()> {
        self.call(key, reqwest::Method::POST, "transfer/delete", &[], &[("id", id)]).await.map(drop)
    }

    pub async fn delete_folder(&self, key: &str, id: &str) -> R<()> {
        self.call(key, reqwest::Method::POST, "folder/delete", &[], &[("id", id)]).await.map(drop)
    }

    pub async fn delete_item(&self, key: &str, id: &str) -> R<()> {
        self.call(key, reqwest::Method::POST, "item/delete", &[], &[("id", id)]).await.map(drop)
    }

    async fn list_folder(&self, key: &str, id: &str) -> R<Vec<Item>> {
        let v = self.call(key, reqwest::Method::GET, "folder/list", &[("id", id)], &[]).await?;
        serde_json::from_value(v.get("content").cloned().unwrap_or(Value::Array(vec![]))).map_err(|e| PmError::Other(e.to_string()))
    }

    /// Every file of a finished transfer, with direct links.
    pub async fn files(&self, key: &str, t: &Transfer) -> R<Vec<RemoteFile>> {
        let mut out = Vec::new();
        if let Some(folder) = t.folder_id.as_deref().filter(|f| !f.is_empty()) {
            let mut stack = vec![(folder.to_owned(), String::new())];
            while let Some((id, prefix)) = stack.pop() {
                for item in self.list_folder(key, &id).await? {
                    let path = if prefix.is_empty() { item.name.clone() } else { format!("{prefix}/{}", item.name) };
                    if item.kind == "folder" {
                        stack.push((item.id, path));
                    } else if let Some(link) = item.link {
                        out.push(RemoteFile { path, size: item.size.unwrap_or(0.0) as u64, link });
                    }
                }
            }
        } else if let Some(file) = t.file_id.as_deref().filter(|f| !f.is_empty()) {
            let v = self.call(key, reqwest::Method::GET, "item/details", &[("id", file)], &[]).await?;
            if let Some(link) = v.get("link").and_then(Value::as_str) {
                out.push(RemoteFile {
                    path: v.get("name").and_then(Value::as_str).unwrap_or(&t.name).to_owned(),
                    size: v.get("size").and_then(Value::as_f64).unwrap_or(0.0) as u64,
                    link: link.to_owned(),
                });
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }
}

/// The info hash in a magnet link, lowercase hex (base32 ones converted).
pub fn magnet_hash(magnet: &str) -> Option<String> {
    let lower = magnet.to_lowercase();
    let start = lower.find("xt=urn:btih:")? + "xt=urn:btih:".len();
    let rest = &magnet[start..];
    let hash: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    match hash.len() {
        40 if hash.chars().all(|c| c.is_ascii_hexdigit()) => Some(hash.to_lowercase()),
        32 => base32_to_hex(&hash),
        _ => None,
    }
}

fn base32_to_hex(s: &str) -> Option<String> {
    let mut bits: u64 = 0;
    let mut n = 0;
    let mut out = Vec::new();
    for c in s.to_uppercase().chars() {
        let v = match c {
            'A'..='Z' => c as u64 - 'A' as u64,
            '2'..='7' => c as u64 - '2' as u64 + 26,
            _ => return None,
        };
        bits = (bits << 5) | v;
        n += 5;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    (out.len() == 20).then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_from_magnets() {
        assert_eq!(magnet_hash("magnet:?xt=urn:btih:ABCDEF0123456789ABCDEF0123456789ABCDEF01&dn=x").as_deref(), Some("abcdef0123456789abcdef0123456789abcdef01"));
        // base32 form of the same 20 bytes
        assert_eq!(magnet_hash("magnet:?xt=urn:btih:VPG66AJDIVTYTK6N54ASGRLHRGV433YB").as_deref(), Some("abcdef0123456789abcdef0123456789abcdef01"));
        assert_eq!(magnet_hash("https://example.org/x.torrent"), None);
    }
}
