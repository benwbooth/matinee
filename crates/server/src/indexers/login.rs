//! Signing in to a site the way Cardigann does: `post` (send the form
//! fields), `form` (open the page, fill its form, send it), `get` (fields in
//! the address). Errors on the page are reported in the site's words; the
//! `test` block checks it worked. Gives back the cookies to send from then on.

use super::engine::{finish_field, select_first, text_of, Indexer};
use super::filters::scalar;
use super::template::render;
use anyhow::{anyhow, bail, Context, Result};
use reqwest::cookie::{CookieStore, Jar};
use scraper::Html;
use std::sync::Arc;

/// Signs in; returns the Cookie header to use for the site.
pub async fn login(client: &reqwest::Client, jar: &Arc<Jar>, ix: &Indexer) -> Result<String> {
    let l = ix.def.login_block().context("this site has no sign-in")?;
    if l.captcha.is_some() {
        bail!("{} asks for a picture puzzle (captcha) when signing in: sign in with your browser and paste its cookie instead", ix.name);
    }
    if l.method == "cookie" {
        bail!("{} takes a cookie from your browser (Edit › Cookie)", ix.name);
    }
    let vars = ix.vars("", &Default::default(), &[]);
    let base = url::Url::parse(&ix.base_url()).context("bad site address")?;
    for c in &l.cookies {
        jar.add_cookie_str(&render(c, &vars), &base);
    }
    let login_url = base.join(render(&l.path, &vars).trim_start_matches('/')).context("bad sign-in path")?;
    let headers: Vec<(String, String)> = l.headers.iter().map(|(k, v)| (scalar(k), render(&scalar(v), &vars))).collect();
    let send = |req: reqwest::RequestBuilder| {
        let mut req = req;
        for (k, v) in &headers {
            req = req.header(k, v);
        }
        if let Some(ua) = ix.settings.get("useragent").filter(|u| !u.trim().is_empty()) {
            req = req.header("user-agent", ua.trim());
        }
        req
    };
    let pace = || async {
        if let Some(p) = &ix.pace {
            p.wait().await;
        }
    };
    let mut inputs: Vec<(String, String)> = l.inputs.iter().map(|(k, v)| (scalar(k), render(&scalar(v), &vars))).collect();

    // The landing page: for form sign-ins, and for any field read off the page (CSRF tokens).
    let needs_landing = l.method == "form" || !l.selectorinputs.is_empty() || !l.getselectorinputs.is_empty();
    let mut submit_url = login_url.clone();
    let mut method = if l.method == "get" { "get".to_owned() } else { "post".to_owned() };
    let mut get_extra: Vec<(String, String)> = Vec::new();
    if needs_landing {
        pace().await;
        let (landed, body) = super::engine::fetch_page(send(client.get(login_url.clone())), &ix.def.encoding).await?;
        let doc = Html::parse_document(&body);
        let root = doc.root_element();
        if l.method == "form" {
            let form_sel = if l.form.is_empty() { "form".to_owned() } else { render(&l.form, &vars) };
            let form = select_first(root, &form_sel)?.with_context(|| format!("couldn't find the sign-in form ({form_sel}) on the page"))?;
            // The form's own fields first (hidden tokens and defaults), then ours.
            let mut fields: Vec<(String, String)> = Vec::new();
            for input in form.select(&scraper::Selector::parse("input[name], select[name], textarea[name]").unwrap()) {
                let v = input.value();
                let name = v.attr("name").unwrap_or_default().to_owned();
                let kind = v.attr("type").unwrap_or("text").to_lowercase();
                if (kind == "checkbox" || kind == "radio") && v.attr("checked").is_none() || kind == "submit" && fields.iter().any(|(n, _)| *n == name) {
                    continue;
                }
                let value = if v.name() == "select" {
                    input.select(&scraper::Selector::parse("option[selected], option").unwrap()).next().and_then(|o| o.value().attr("value")).unwrap_or_default().to_owned()
                } else if v.name() == "textarea" {
                    text_of(input)
                } else {
                    v.attr("value").unwrap_or_default().to_owned()
                };
                fields.retain(|(n, _)| *n != name);
                fields.push((name, value));
            }
            for (k, v) in inputs.drain(..) {
                fields.retain(|(n, _)| *n != k);
                fields.push((k, v));
            }
            inputs = fields;
            if let Some(action) = form.value().attr("action").filter(|a| !a.trim().is_empty()) {
                submit_url = landed.join(action.trim()).unwrap_or(submit_url);
            }
            if let Some(m) = form.value().attr("method") {
                method = m.to_lowercase();
            }
        }
        for (name, f) in &l.selectorinputs {
            inputs.retain(|(n, _)| n != name);
            inputs.push((name.clone(), read_field(root, name, f, &vars)?));
        }
        for (name, f) in &l.getselectorinputs {
            get_extra.push((name.clone(), read_field(root, name, f, &vars)?));
        }
    }
    if !l.submitpath.is_empty() {
        submit_url = base.join(render(&l.submitpath, &vars).trim_start_matches('/')).context("bad sign-in submit path")?;
    }
    {
        let mut qp = submit_url.query_pairs_mut();
        for (k, v) in &get_extra {
            qp.append_pair(k, v);
        }
    }
    let req = if method == "get" || l.method == "oneurl" {
        let mut u = submit_url.clone();
        {
            let mut qp = u.query_pairs_mut();
            for (k, v) in &inputs {
                qp.append_pair(k, v);
            }
        }
        client.get(u)
    } else {
        client.post(submit_url.clone()).header("content-type", "application/x-www-form-urlencoded").header("referer", login_url.as_str()).body(serde_urlencoded::to_string(&inputs).unwrap_or_default())
    };
    pace().await;
    let (_, body) = super::engine::fetch_page(send(req), &ix.def.encoding).await?;

    // The site's own error message, if it shows one.
    let site_error: Option<String> = {
        let doc = Html::parse_document(&body);
        let mut found = None;
        for e in &l.error {
            if e.selector.is_empty() {
                continue;
            }
            if let Some(el) = select_first(doc.root_element(), &render(&e.selector, &vars))? {
                let msg = match &e.message {
                    Some(m) => match &m.selector {
                        Some(s) => select_first(doc.root_element(), &render(s, &vars))?.map(text_of),
                        None => m.text.as_ref().map(|t| render(&scalar(t), &vars)),
                    },
                    None => None,
                }
                .unwrap_or_else(|| text_of(el));
                found = Some(msg);
                break;
            }
        }
        found
    };
    if let Some(msg) = site_error {
        bail!("{} wouldn't sign in: {}", ix.name, if msg.trim().is_empty() { "check the user name and password".into() } else { msg.trim().to_owned() });
    }

    // Check it worked.
    if !l.test.selector.is_empty() {
        let test_body = if l.test.path.is_empty() {
            body
        } else {
            pace().await;
            let u = base.join(render(&l.test.path, &vars).trim_start_matches('/'))?;
            super::engine::fetch_page(send(client.get(u)), &ix.def.encoding).await?.1
        };
        let missing = select_first(Html::parse_document(&test_body).root_element(), &render(&l.test.selector, &vars))?.is_none();
        if missing {
            bail!("{} didn't let Matinee in: check the user name and password in Edit", ix.name);
        }
    }
    let cookies = jar.cookies(&base).and_then(|h| h.to_str().ok().map(str::to_owned)).unwrap_or_default();
    if cookies.is_empty() {
        return Err(anyhow!("{} signed in but gave no cookie to keep", ix.name));
    }
    Ok(cookies)
}

fn read_field(root: scraper::ElementRef, name: &str, f: &super::definition::Field, vars: &super::template::Vars) -> Result<String> {
    let el = match &f.selector {
        Some(s) => select_first(root, &render(s, vars))?,
        None => None,
    };
    let raw = el.map(|el| match &f.attribute {
        Some(a) => el.value().attr(a).unwrap_or_default().to_owned(),
        None => text_of(el),
    });
    finish_field(name, f, raw, vars)?.with_context(|| format!("couldn't read {name} from the sign-in page"))
}

#[cfg(test)]
mod tests {
    use crate::indexers::definition::Definition;

    #[test]
    fn parses_login_blocks() {
        let d = Definition::parse(
            r#"
id: t
name: T
links: [https://example.org/]
settings: [{name: username, type: text}, {name: password, type: password}]
login:
  path: login.php
  form: form#loginform
  inputs: {username: "{{ .Config.username }}", password: "{{ .Config.password }}"}
  selectorinputs: {token: {selector: "input[name=token]", attribute: value}}
  error: [{selector: .warning}]
  test: {path: index.php, selector: "a[href^=\"logout.php\"]"}
search: {path: x, rows: {selector: tr}, fields: {title: {selector: a}}}
"#,
        )
        .unwrap();
        let l = d.login_block().unwrap();
        assert_eq!(l.method, "form");
        assert!(d.signs_in());
        assert_eq!(l.test.path, "index.php");
        assert!(l.selectorinputs.contains_key("token"));
    }
}
