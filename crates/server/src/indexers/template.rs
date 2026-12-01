//! The subset of Go's text/template that Cardigann definitions use:
//! `{{ .Keywords }}`, `{{ .Config.x }}`, `{{ .Result.x }}`, `{{ .Query.x }}`,
//! `{{ .Categories }}`, `{{ .Today.Year }}`, `{{ . }}` inside range,
//! `if / else if / else / end`, `range / end`, and the functions
//! `and`, `or`, `not`, `eq`, `ne`, `join`, `re_replace`.

use regex::Regex;
use std::collections::HashMap;

/// A template value: text, or a list (categories).
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Str(String),
    List(Vec<String>),
}

impl Val {
    fn truthy(&self) -> bool {
        match self {
            Val::Str(s) => !s.is_empty() && s != "false" && s != "0",
            Val::List(l) => !l.is_empty(),
        }
    }
    fn text(&self) -> String {
        match self {
            Val::Str(s) => s.clone(),
            Val::List(l) => format!("[{}]", l.join(" ")),
        }
    }
}

/// Everything a template can look at.
#[derive(Default, Clone, Debug)]
pub struct Vars {
    pub keywords: String,
    pub categories: Vec<String>,
    pub config: HashMap<String, String>,
    pub result: HashMap<String, String>,
    pub query: HashMap<String, String>,
    pub year: String,
    /// `.` inside a range.
    pub dot: Option<String>,
}

impl Vars {
    fn lookup(&self, path: &str) -> Val {
        let s = |m: &HashMap<String, String>, k: &str| Val::Str(m.get(k).cloned().unwrap_or_default());
        match path {
            "." => Val::Str(self.dot.clone().unwrap_or_default()),
            ".Keywords" => Val::Str(self.keywords.clone()),
            ".Categories" => Val::List(self.categories.clone()),
            ".Today.Year" => Val::Str(self.year.clone()),
            p if p.starts_with(".Config.") => s(&self.config, &p[8..]),
            p if p.starts_with(".Result.") => s(&self.result, &p[8..]),
            p if p.starts_with(".Query.") => {
                let k = &p[7..];
                // Keywords is also reachable as .Query.Keywords.
                if k == "Keywords" { Val::Str(self.keywords.clone()) } else { s(&self.query, k) }
            }
            _ => Val::Str(String::new()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Text(String),
    Action(String),
}

fn tokenize(src: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(i) = rest.find("{{") {
        if i > 0 {
            out.push(Tok::Text(rest[..i].to_owned()));
        }
        let after = &rest[i + 2..];
        let Some(j) = after.find("}}") else {
            out.push(Tok::Text(rest[i..].to_owned()));
            return out;
        };
        let mut inner = &after[..j];
        // Trim markers: {{- and -}}
        inner = inner.strip_prefix('-').unwrap_or(inner);
        inner = inner.strip_suffix('-').unwrap_or(inner);
        out.push(Tok::Action(inner.trim().to_owned()));
        rest = &after[j + 2..];
    }
    if !rest.is_empty() {
        out.push(Tok::Text(rest.to_owned()));
    }
    out
}

#[derive(Debug)]
enum Node {
    Text(String),
    Expr(String),
    If(Vec<(String, Vec<Node>)>, Vec<Node>),
    Range(String, Vec<Node>, Vec<Node>),
}

/// Parses nodes until an `end`/`else` at this level; returns the nodes and the stopping action.
fn parse(toks: &[Tok], pos: &mut usize) -> (Vec<Node>, Option<String>) {
    let mut nodes = Vec::new();
    while *pos < toks.len() {
        let t = toks[*pos].clone();
        *pos += 1;
        match t {
            Tok::Text(s) => nodes.push(Node::Text(s)),
            Tok::Action(a) => {
                let word = a.split_whitespace().next().unwrap_or("");
                match word {
                    "end" => return (nodes, Some("end".into())),
                    "else" => return (nodes, Some(a)),
                    "if" => {
                        let mut branches = Vec::new();
                        let mut cond = a[2..].trim().to_owned();
                        let mut otherwise = Vec::new();
                        loop {
                            let (body, stop) = parse(toks, pos);
                            match stop.as_deref() {
                                Some(s) if s.starts_with("else if") => {
                                    branches.push((cond, body));
                                    cond = s["else if".len()..].trim().to_owned();
                                }
                                Some("else") => {
                                    branches.push((cond.clone(), body));
                                    let (e, _) = parse(toks, pos);
                                    otherwise = e;
                                    break;
                                }
                                _ => {
                                    branches.push((cond.clone(), body));
                                    break;
                                }
                            }
                        }
                        nodes.push(Node::If(branches, otherwise));
                    }
                    "range" => {
                        let expr = a[5..].trim().to_owned();
                        let (body, stop) = parse(toks, pos);
                        let otherwise = if stop.as_deref() == Some("else") { parse(toks, pos).0 } else { Vec::new() };
                        nodes.push(Node::Range(expr, body, otherwise));
                    }
                    _ => nodes.push(Node::Expr(a)),
                }
            }
        }
    }
    (nodes, None)
}

/// Splits an expression into words, keeping "quoted strings" and (groups) whole.
fn words(expr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = expr.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let mut s = String::from('"');
                while let Some(c) = chars.next() {
                    if c == '\\' {
                        if let Some(n) = chars.next() {
                            s.push(match n { 'n' => '\n', 't' => '\t', o => o });
                        }
                    } else if c == '"' {
                        break;
                    } else {
                        s.push(c);
                    }
                }
                out.push(s);
            }
            '(' => {
                let mut depth = 1;
                let mut s = String::from('(');
                for c in chars.by_ref() {
                    if c == '(' { depth += 1 }
                    if c == ')' { depth -= 1; if depth == 0 { break } }
                    s.push(c);
                }
                out.push(s);
            }
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn arg(w: &str, v: &Vars) -> Val {
    if let Some(s) = w.strip_prefix('"') {
        Val::Str(s.to_owned())
    } else if let Some(inner) = w.strip_prefix('(') {
        eval(inner, v)
    } else if w.starts_with('.') {
        v.lookup(w)
    } else {
        Val::Str(w.to_owned())
    }
}

fn eval(expr: &str, v: &Vars) -> Val {
    let ws = words(expr);
    let Some(first) = ws.first() else { return Val::Str(String::new()) };
    let args: Vec<Val> = ws[1..].iter().map(|w| arg(w, v)).collect();
    match first.as_str() {
        "and" => args.iter().find(|a| !a.truthy()).or(args.last()).cloned().unwrap_or(Val::Str(String::new())),
        "or" => args.iter().find(|a| a.truthy()).or(args.last()).cloned().unwrap_or(Val::Str(String::new())),
        "not" => Val::Str(if args.first().is_some_and(Val::truthy) { String::new() } else { "true".into() }),
        "eq" => Val::Str(if args.len() >= 2 && args[1..].iter().any(|a| a.text() == args[0].text()) { "true".into() } else { String::new() }),
        "ne" => Val::Str(if args.len() >= 2 && args[0].text() != args[1].text() { "true".into() } else { String::new() }),
        "join" => match (args.first(), args.get(1)) {
            (Some(Val::List(l)), Some(sep)) => Val::Str(l.join(&sep.text())),
            (Some(a), _) => Val::Str(a.text()),
            _ => Val::Str(String::new()),
        },
        "re_replace" => match (args.first(), args.get(1), args.get(2)) {
            (Some(s), Some(re), Some(with)) => Val::Str(re_replace(&s.text(), &re.text(), &with.text())),
            _ => Val::Str(String::new()),
        },
        _ if ws.len() == 1 => arg(first, v),
        _ => arg(first, v),
    }
}

/// Go-style regex replace: $1 groups, (?i) etc. Bad patterns leave the text alone.
pub fn re_replace(s: &str, pattern: &str, with: &str) -> String {
    match Regex::new(&dotnet_regex(pattern)) {
        Ok(re) => re.replace_all(s, with.replace("${", "${").as_str()).into_owned(),
        Err(_) => s.to_owned(),
    }
}

/// .NET regex dialect bits that Rust's regex spells differently.
pub fn dotnet_regex(p: &str) -> String {
    p.replace("\\p{IsCJKUnifiedIdeographs}", "\\p{Han}")
        .replace("\\p{IsCyrillic}", "\\p{Cyrillic}")
        .replace("\\p{IsGreek}", "\\p{Greek}")
}

fn render_nodes(nodes: &[Node], v: &Vars, out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Expr(e) => out.push_str(&eval(e, v).text()),
            Node::If(branches, otherwise) => match branches.iter().find(|(c, _)| eval(c, v).truthy()) {
                Some((_, body)) => render_nodes(body, v, out),
                None => render_nodes(otherwise, v, out),
            },
            Node::Range(expr, body, otherwise) => {
                let items = match eval(expr, v) {
                    Val::List(l) => l,
                    Val::Str(s) if s.is_empty() => Vec::new(),
                    Val::Str(s) => vec![s],
                };
                if items.is_empty() {
                    render_nodes(otherwise, v, out);
                }
                for it in items {
                    let mut inner = v.clone();
                    inner.dot = Some(it);
                    render_nodes(body, &inner, out);
                }
            }
        }
    }
}

/// Renders a template; text without `{{` comes back as is.
pub fn render(src: &str, v: &Vars) -> String {
    if !src.contains("{{") {
        return src.to_owned();
    }
    let toks = tokenize(src);
    let mut pos = 0;
    let (nodes, _) = parse(&toks, &mut pos);
    let mut out = String::new();
    render_nodes(&nodes, v, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vars {
        let mut v = Vars { keywords: "dune 2021".into(), categories: vec!["200".into(), "207".into()], year: "2026".into(), ..Default::default() };
        v.config.insert("apiurl".into(), "apibay.org".into());
        v.config.insert("sort".into(), "date".into());
        v.config.insert("type".into(), "_desc".into());
        v.config.insert("titleOnly".into(), "true".into());
        v.result.insert("_id".into(), "42".into());
        v
    }

    #[test]
    fn piratebay_path() {
        let t = "https://{{ .Config.apiurl }}/{{ if .Keywords }}q.php?q={{ .Keywords }}&cat={{ join .Categories \",\" }}{{ else }}precompiled/data_top100_{{ .Config.top100 }}.json{{ end }}";
        assert_eq!(render(t, &vars()), "https://apibay.org/q.php?q=dune 2021&cat=200,207");
        let mut v = vars();
        v.keywords.clear();
        v.config.insert("top100".into(), "recent".into());
        assert_eq!(render(t, &v), "https://apibay.org/precompiled/data_top100_recent.json");
    }

    #[test]
    fn range_and_functions() {
        let v = vars();
        assert_eq!(render("{{ if .Categories }}{{ range .Categories }}f[]={{.}}&{{end}}{{ else }}f[]=-1{{ end }}", &v), "f[]=200&f[]=207&");
        assert_eq!(render("{{ re_replace .Config.type \"_\" \"\" }}{{ .Config.sort }}", &v), "descdate");
        assert_eq!(render("{{ if and .Config.titleOnly .Keywords }}title:({{ else }}{{ end }}x", &v), "title:(x");
        assert_eq!(render("{{ if or .Query.IMDBID .Keywords }}yes{{ else }}no{{ end }}", &v), "yes");
        assert_eq!(render("{{ if eq .Config.sort \"date\" }}d{{ else if eq .Config.sort \"size\" }}s{{ else }}o{{ end }}", &v), "d");
        assert_eq!(render("details/{{ .Result._id }} {{ .Today.Year }}", &v), "details/42 2026");
    }
}
