//! Cardigann definition files (the YAML format Prowlarr and Jackett share).
//! Parsed leniently: unknown keys are ignored, and fields keep their order
//! (later fields may use earlier ones through `.Result`).

use serde::Deserialize;
use serde_yaml::Value as Y;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Definition {
    pub id: String,
    pub name: String,
    pub description: String,
    pub language: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub encoding: String,
    pub links: Vec<String>,
    pub legacylinks: Vec<String>,
    pub caps: Caps,
    pub settings: Vec<Setting>,
    pub login: Option<Y>,
    /// Seconds to wait between requests to the site.
    #[serde(rename = "requestDelay")]
    pub request_delay: Option<f64>,
    pub search: Search,
    pub download: Option<Download>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Caps {
    pub categorymappings: Vec<CategoryMapping>,
    /// Older shape: site id → category name.
    pub categories: HashMap<String, String>,
    pub modes: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct CategoryMapping {
    #[serde(deserialize_with = "any_string")]
    pub id: String,
    pub cat: String,
    pub desc: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Setting {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub label: String,
    pub default: Y,
    pub options: Y,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Search {
    pub path: Option<String>,
    pub paths: Vec<SearchPath>,
    pub inputs: serde_yaml::Mapping,
    pub keywordsfilters: Vec<Filter>,
    pub headers: serde_yaml::Mapping,
    pub rows: Rows,
    pub fields: serde_yaml::Mapping,
    pub error: Vec<Y>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SearchPath {
    pub path: String,
    pub method: String,
    pub inputs: serde_yaml::Mapping,
    pub inheritinputs: bool,
    #[serde(deserialize_with = "string_list")]
    pub categories: Vec<String>,
    pub response: Response,
    pub followredirect: bool,
}

impl Default for SearchPath {
    fn default() -> Self {
        SearchPath { path: String::new(), method: String::new(), inputs: Default::default(), inheritinputs: true, categories: Vec::new(), response: Response::default(), followredirect: false }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Response {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(rename = "noResultsMessage")]
    pub no_results_message: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Rows {
    pub selector: String,
    pub after: i64,
    pub remove: String,
    pub dateheaders: Option<Y>,
    pub filters: Vec<Filter>,
    pub attribute: String,
    pub multiple: bool,
    #[serde(rename = "missingAttributeEqualsNoResults")]
    pub missing_attribute_equals_no_results: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Filter {
    pub name: String,
    pub args: Y,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Field {
    pub selector: Option<String>,
    pub attribute: Option<String>,
    pub text: Option<Y>,
    pub filters: Vec<Filter>,
    pub optional: bool,
    pub default: Option<Y>,
    pub remove: Option<String>,
    pub case: Option<serde_yaml::Mapping>,
}

/// How to sign in to a site (Cardigann's `login:` block).
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Login {
    pub path: String,
    pub submitpath: String,
    /// post, form, get, cookie or oneurl (no method: form).
    pub method: String,
    pub form: String,
    pub inputs: serde_yaml::Mapping,
    pub selectorinputs: HashMap<String, Field>,
    pub getselectorinputs: HashMap<String, Field>,
    #[serde(deserialize_with = "string_list")]
    pub cookies: Vec<String>,
    pub headers: serde_yaml::Mapping,
    pub error: Vec<LoginError>,
    pub test: LoginTest,
    pub captcha: Option<Y>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct LoginError {
    pub selector: String,
    pub message: Option<Field>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct LoginTest {
    pub path: String,
    pub selector: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Download {
    pub selectors: Vec<Field>,
    pub method: String,
    pub before: Option<Y>,
    pub infohash: Option<Y>,
}

fn any_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(super::filters::scalar(&Y::deserialize(d)?))
}

fn string_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(super::filters::args(&Y::deserialize(d)?))
}

impl Definition {
    pub fn parse(yaml: &str) -> anyhow::Result<Definition> {
        Ok(serde_yaml::from_str(yaml.trim_start_matches('\u{feff}'))?)
    }

    /// The sign-in block, if the site has one.
    pub fn login_block(&self) -> Option<Login> {
        let mut l: Login = serde_yaml::from_value(self.login.clone()?).ok()?;
        if l.method.is_empty() {
            l.method = "form".into();
        }
        Some(l)
    }

    /// Matinee signs in itself (user name and password), rather than taking a pasted cookie.
    pub fn signs_in(&self) -> bool {
        self.login_block().is_some_and(|l| l.method != "cookie" && l.captcha.is_none())
    }

    /// Top-level Newznab categories the site has (2000, 5000, ...).
    pub fn top_categories(&self) -> Vec<u32> {
        let mut out: Vec<u32> = self.category_map().iter().filter_map(|(_, name)| newznab_id(name)).map(|c| c / 1000 * 1000).collect();
        out.sort();
        out.dedup();
        out
    }

    /// Search paths, including the old single `path:` form.
    pub fn paths(&self) -> Vec<SearchPath> {
        if !self.search.paths.is_empty() {
            return self.search.paths.clone();
        }
        vec![SearchPath { path: self.search.path.clone().unwrap_or_default(), ..Default::default() }]
    }

    /// Fields in file order, with any `|modifier` stripped from the name.
    pub fn fields(&self) -> Vec<(String, Field)> {
        fields_of(&self.search.fields)
    }

    /// Site category id → Newznab category names.
    pub fn category_map(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self.caps.categorymappings.iter().map(|m| (m.id.clone(), m.cat.clone())).collect();
        out.extend(self.caps.categories.iter().map(|(k, v)| (k.clone(), v.clone())));
        out
    }

    /// Whether a search mode takes a parameter ("tv-search", "season").
    pub fn supports(&self, mode: &str, param: &str) -> bool {
        self.caps.modes.get(mode).is_some_and(|p| p.iter().any(|x| x == param))
    }

    /// Default values of the settings.
    pub fn defaults(&self) -> HashMap<String, String> {
        let mut out = HashMap::new();
        for s in &self.settings {
            let v = match (&s.default, s.kind.as_str()) {
                (Y::Null, "checkbox") => "false".into(),
                (Y::Null, "select") => match &s.options {
                    Y::Mapping(m) => m.keys().next().map(super::filters::scalar).unwrap_or_default(),
                    _ => String::new(),
                },
                (v, _) => super::filters::scalar(v),
            };
            out.insert(s.name.clone(), v);
        }
        out
    }
}

pub fn fields_of(m: &serde_yaml::Mapping) -> Vec<(String, Field)> {
    m.iter()
        .filter_map(|(k, v)| {
            let name = super::filters::scalar(k);
            let name = name.split('|').next().unwrap_or("").to_owned();
            let field: Field = serde_yaml::from_value(v.clone()).ok()?;
            Some((name, field))
        })
        .collect()
}

/// Newznab category ids for a category name ("Movies/HD" → 2040).
pub fn newznab_id(name: &str) -> Option<u32> {
    Some(match name {
        "Console" => 1000,
        "Movies" => 2000,
        "Movies/Foreign" => 2010,
        "Movies/Other" => 2020,
        "Movies/SD" => 2030,
        "Movies/HD" => 2040,
        "Movies/UHD" => 2045,
        "Movies/BluRay" => 2050,
        "Movies/3D" => 2060,
        "Movies/DVD" => 2070,
        "Movies/WEB-DL" => 2080,
        "Movies/x265" => 2090,
        "Audio" => 3000,
        "PC" => 4000,
        "TV" => 5000,
        "TV/WEB-DL" => 5010,
        "TV/Foreign" => 5020,
        "TV/SD" => 5030,
        "TV/HD" => 5040,
        "TV/UHD" => 5045,
        "TV/Other" => 5050,
        "TV/Sport" => 5060,
        "TV/Anime" => 5070,
        "TV/Documentary" => 5080,
        "TV/x265" => 5090,
        "XXX" => 6000,
        "Books" => 7000,
        "Other" => 8000,
        n if n.starts_with("Console") => 1000,
        n if n.starts_with("Audio") => 3000,
        n if n.starts_with("PC") => 4000,
        n if n.starts_with("XXX") => 6000,
        n if n.starts_with("Books") => 7000,
        n if n.starts_with("Other") => 8000,
        _ => return None,
    })
}
