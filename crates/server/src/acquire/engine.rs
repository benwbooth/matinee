//! The decision engine: one release against a quality profile. Custom formats
//! match the way Sonarr's do (conditions of one kind: any may match, but every
//! required one must; different kinds must all match), scores add up, and the
//! release is rejected for an unwanted quality, a size outside the limits, a
//! score under the minimum, release-profile terms, or looking like a program.

use super::quality;
use crate::indexers::release;
use matinee_core::*;
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Programs and archives posing as video ("... H264 FLUX 7z"): never wanted.
/// The separator before the extension may be a space, dot, underscore or dash.
pub const DANGEROUS_TITLE: &str = r"(?i)(?:^|[\s._-])(?:7z|arj|bat|cab|cmd|exe|lnk|lzh|ps1|rar|scr|sh|vbs|zip|zipx)(?:$|[\s._-])";
static DANGEROUS: LazyLock<Regex> = LazyLock::new(|| Regex::new(DANGEROUS_TITLE).unwrap());

/// One release as the engine sees it.
#[derive(Debug, Clone, Default)]
pub struct Candidate {
    pub title: String,
    pub size: u64,
    /// series or movie
    pub kind: String,
    /// Minutes per episode (or the movie).
    pub runtime: Option<i64>,
    /// Episodes the release covers (a season pack: the season's count).
    pub episodes: Option<i64>,
    pub cached: bool,
    pub in_library: bool,
    pub flags: Vec<String>,
    pub seeders: Option<i64>,
    pub min_seeders: Option<i64>,
}

/// The rules in force (qualities, formats, release profiles).
#[derive(Debug, Clone, Default)]
pub struct Rules {
    pub qualities: Vec<QualityDef>,
    pub formats: Vec<CustomFormat>,
    pub release_profiles: Vec<ReleaseProfile>,
    regex: HashMap<String, Option<Regex>>,
}

impl Rules {
    pub fn new(qualities: Vec<QualityDef>, formats: Vec<CustomFormat>, release_profiles: Vec<ReleaseProfile>) -> Rules {
        let mut regex = HashMap::new();
        let mut add = |p: &str| {
            regex.entry(p.to_owned()).or_insert_with(|| Regex::new(&if p.starts_with("(?") { p.to_owned() } else { format!("(?i){p}") }).ok());
        };
        for f in &formats {
            for c in &f.conditions {
                if matches!(c.kind.as_str(), "title" | "group") {
                    add(&c.value);
                }
            }
        }
        for p in &release_profiles {
            for t in p.required.iter().chain(&p.ignored) {
                if let Some(r) = term_regex(t) {
                    add(r);
                }
            }
        }
        Rules { qualities, formats, release_profiles, regex }
    }

    fn re(&self, p: &str) -> Option<&Regex> {
        self.regex.get(p).and_then(|r| r.as_ref())
    }
}

/// "/regex/" (Sonarr's form for a release-profile regex term).
fn term_regex(t: &str) -> Option<&str> {
    let t = t.trim();
    (t.len() > 2 && t.starts_with('/') && t.rfind('/').is_some_and(|i| i > 0)).then(|| &t[1..t.rfind('/').unwrap()])
}

/// What's read from the title once.
struct Facts {
    quality: quality::Parsed,
    rel: release::Parsed,
    release_type: &'static str,
}

fn facts(c: &Candidate) -> Facts {
    let rel = release::parse(&c.title);
    let release_type = if rel.pack || rel.season_to.is_some() {
        "pack"
    } else if rel.episodes.len() > 1 {
        "multi"
    } else {
        "single"
    };
    Facts { quality: quality::parse_for(&c.title, &c.kind), rel, release_type }
}

fn condition_matches(rules: &Rules, cond: &FormatCondition, c: &Candidate, f: &Facts) -> bool {
    let v = cond.value.trim();
    let hit = match cond.kind.as_str() {
        "title" => rules.re(v).is_some_and(|r| r.is_match(&c.title)),
        "group" => rules.re(v).is_some_and(|r| r.is_match(&f.rel.group)),
        "language" => {
            let langs = &f.rel.languages;
            if langs.is_empty() { v.eq_ignore_ascii_case("english") } else { langs.iter().any(|l| l.eq_ignore_ascii_case(v)) }
        }
        "source" => f.quality.source.eq_ignore_ascii_case(v),
        // The resolution the title gives (Radarr's rule; the same as the quality's otherwise).
        "resolution" => v.trim_end_matches(['p', 'P']).parse::<u32>().is_ok_and(|r| r == if f.quality.title_resolution > 0 && f.quality.modifier != "brdisk" { f.quality.title_resolution } else { f.quality.resolution }),
        "modifier" => f.quality.modifier.eq_ignore_ascii_case(v),
        "size" => {
            let gb = c.size as f64 / 1_073_741_824.0;
            cond.min.is_none_or(|m| gb > m) && cond.max.is_none_or(|m| gb <= m)
        }
        "release_type" => f.release_type.eq_ignore_ascii_case(v),
        "flag" => c.flags.iter().any(|x| x.eq_ignore_ascii_case(v)),
        "cached" => c.cached,
        "library" => c.in_library,
        "kind" => c.kind.eq_ignore_ascii_case(v),
        _ => false,
    };
    hit != cond.negate
}

/// Does a custom format match? (Sonarr's rule, per kind of condition.)
pub fn format_matches(rules: &Rules, format: &CustomFormat, c: &Candidate) -> bool {
    format_matches_facts(rules, format, c, &facts(c))
}

fn format_matches_facts(rules: &Rules, format: &CustomFormat, c: &Candidate, f: &Facts) -> bool {
    if format.conditions.is_empty() {
        return false;
    }
    let mut groups: HashMap<&str, Vec<(bool, bool)>> = HashMap::new();
    for cond in &format.conditions {
        groups.entry(cond.kind.as_str()).or_default().push((cond.required, condition_matches(rules, cond, c, f)));
    }
    groups.values().all(|g| !(g.iter().any(|(req, m)| *req && !*m) || g.iter().all(|(_, m)| !*m)))
}

/// The profile rung a quality sits on (-1: not allowed).
pub fn rank(profile: &QualityProfile, quality: &str) -> i64 {
    profile.items.iter().position(|i| i.allowed && (i.name == quality || i.qualities.iter().any(|q| q == quality))).map(|p| p as i64).unwrap_or(-1)
}

pub fn cutoff_rank(profile: &QualityProfile) -> i64 {
    profile.items.iter().position(|i| i.name == profile.cutoff || i.qualities.iter().any(|q| *q == profile.cutoff)).map(|p| p as i64).unwrap_or(i64::MAX)
}

/// Good enough: no upgrade wanted after this.
pub fn meets_cutoff(profile: &QualityProfile, d: &ReleaseDecision) -> bool {
    d.rank >= cutoff_rank(profile) && d.score >= profile.cutoff_format_score
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1_048_576.0
}

/// Decides about one release. `existing`: the file on disk, if any (upgrade check).
pub fn decide(rules: &Rules, profile: &QualityProfile, c: &Candidate, existing: Option<&ReleaseDecision>) -> ReleaseDecision {
    let f = facts(c);
    let mut d = ReleaseDecision {
        quality: f.quality.name.clone(),
        resolution: f.quality.resolution,
        source: f.quality.source.clone(),
        languages: f.rel.languages.clone(),
        group: f.rel.group.clone(),
        release_type: f.release_type.into(),
        ..Default::default()
    };
    let scores: HashMap<i64, i64> = profile.scores.iter().copied().collect();
    for format in &rules.formats {
        if format_matches_facts(rules, format, c, &f) {
            d.formats.push(format.name.clone());
            d.score += scores.get(&format.id).copied().unwrap_or(0);
        }
    }
    d.rank = rank(profile, &d.quality);
    d.meets_cutoff = meets_cutoff(profile, &d);

    let r = &mut d.rejections;
    if DANGEROUS.is_match(&c.title) {
        r.push("Looks like a program or an archive, not a video".into());
    }
    if d.rank < 0 {
        r.push(format!("{} isn't wanted by {}", d.quality, profile.name));
    }
    if d.score < profile.min_format_score {
        r.push(format!("Custom format score {} is below the minimum {}", d.score, profile.min_format_score));
    }
    // Size per minute of running time.
    if let (Some(runtime), Some(def)) = (c.runtime.filter(|r| *r > 0), rules.qualities.iter().find(|q| q.name == d.quality))
        && c.size > 0 {
            let minutes = runtime as f64 * c.episodes.unwrap_or(1).max(1) as f64;
            let per_min = mb(c.size) / minutes;
            if def.min_mb_min > 0.0 && per_min < def.min_mb_min {
                r.push(format!("{:.0} MB is too small for {} ({:.1} MB/min, at least {} wanted)", mb(c.size), d.quality, per_min, def.min_mb_min));
            }
            if let Some(max) = def.max_mb_min.filter(|m| *m > 0.0)
                && per_min > max {
                    r.push(format!("{:.0} MB is too big for {} ({:.1} MB/min, at most {max})", mb(c.size), d.quality, per_min));
                }
        }
    // Release profiles: must contain / must not contain.
    let title_l = c.title.to_lowercase();
    let term_hit = |t: &str| match term_regex(t) {
        Some(p) => rules.re(p).is_some_and(|re| re.is_match(&c.title)),
        None => title_l.contains(&t.trim().to_lowercase()),
    };
    for p in rules.release_profiles.iter().filter(|p| p.enabled) {
        if !p.required.is_empty() && !p.required.iter().any(|t| term_hit(t)) {
            r.push(format!("Doesn't contain a term {} requires", p.name));
        }
        if let Some(t) = p.ignored.iter().find(|t| term_hit(t)) {
            r.push(match term_regex(t) {
                Some(_) => format!("Refused by the rule {}", p.name),
                None => format!("Contains \"{}\", which {} refuses", t.trim(), p.name),
            });
        }
    }
    if let (Some(s), Some(min)) = (c.seeders, c.min_seeders)
        && s < min {
            r.push(format!("{s} seeders, {min} wanted"));
        }
    if let Some(ex) = existing {
        if !profile.upgrade_allowed {
            r.push("Already have it, and upgrades are off".into());
        } else if ex.meets_cutoff {
            r.push("The file on disk already meets the cutoff".into());
        } else if !(d.rank > ex.rank || (d.rank == ex.rank && d.score >= ex.score + profile.min_upgrade_format_score.max(1))) {
            r.push("Not an upgrade for the file on disk".into());
        }
    }
    d.accepted = d.rejections.is_empty();
    d
}

/// Which of two accepted releases to take: better quality rung, then custom
/// format score, then more seeders, then the smaller download.
pub fn better(a: (&ReleaseDecision, &Candidate), b: (&ReleaseDecision, &Candidate)) -> std::cmp::Ordering {
    a.0.rank
        .cmp(&b.0.rank)
        .then(a.0.score.cmp(&b.0.score))
        .then(a.1.seeders.unwrap_or(0).min(100).cmp(&b.1.seeders.unwrap_or(0).min(100)))
        .then(b.1.size.cmp(&a.1.size))
}
