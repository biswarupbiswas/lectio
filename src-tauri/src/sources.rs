//! Metadata from arXiv (Atom API) and Crossref (REST API): identifier lookup
//! and the recent-paper feeds used by the daily digest.

use std::sync::OnceLock;
use std::time::Duration;

use chrono::NaiveDate;
use regex::Regex;
use serde_json::Value;

use crate::models::{Creator, Item};

const USER_AGENT: &str = concat!("Lectio/", env!("CARGO_PKG_VERSION"), " (research paper manager)");

pub fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(60))
            .build()
            .expect("HTTP client")
    })
}

fn net_err(service: &str) -> impl Fn(reqwest::Error) -> String + '_ {
    move |e| {
        if e.is_timeout() || e.is_connect() {
            format!("Couldn't reach {service}. Check your internet connection.")
        } else {
            format!("{service} request failed: {e}")
        }
    }
}

// ---------- Identifiers ----------

#[derive(Debug, PartialEq)]
pub enum Identifier {
    Doi(String),
    Arxiv(String),
}

fn doi_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(10\.\d{4,9}/[^\s"<>]+)"#).unwrap())
}

fn arxiv_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // New style 2501.01234(v2) or old style math.NA/0601001.
    RE.get_or_init(|| Regex::new(r"(?i)(?:arxiv[:\s]*|arxiv\.org/(?:abs|pdf)/)?(\d{4}\.\d{4,5}|[a-z\-]+(?:\.[A-Z]{2})?/\d{7})(v\d+)?").unwrap())
}

/// Finds a DOI or arXiv id in free text: a bare id, a URL, or "arXiv:2501.01234".
pub fn parse_identifier(input: &str) -> Option<Identifier> {
    let s = input.trim();
    let lower = s.to_lowercase();
    let arxiv_hint = lower.contains("arxiv");
    if !arxiv_hint {
        if let Some(m) = doi_re().captures(s) {
            let doi = m[1].trim_end_matches(['.', ',', ';', ')', ']']).to_string();
            // arXiv DOIs (10.48550/arXiv.2501.01234) are better served by the arXiv API.
            if let Some(rest) = doi.to_lowercase().strip_prefix("10.48550/arxiv.") {
                return Some(Identifier::Arxiv(rest.to_string()));
            }
            return Some(Identifier::Doi(doi));
        }
    }
    if let Some(m) = arxiv_re().captures(s) {
        let id = m[1].to_string();
        // A bare "1234.5678" is ambiguous unless it is the whole input or arXiv is mentioned.
        if arxiv_hint || s.len() <= id.len() + m.get(2).map_or(0, |v| v.as_str().len()) {
            return Some(Identifier::Arxiv(id));
        }
    }
    doi_re().captures(s).map(|m| Identifier::Doi(m[1].trim_end_matches(['.', ',', ';']).to_string()))
}

pub async fn lookup(input: &str) -> Result<Item, String> {
    match parse_identifier(input) {
        Some(Identifier::Doi(doi)) => fetch_doi(&doi).await,
        Some(Identifier::Arxiv(id)) => fetch_arxiv_ids(&[id.clone()])
            .await?
            .into_iter()
            .next()
            .map(|(item, _)| item)
            .ok_or_else(|| format!("arXiv has no paper with id {id}.")),
        None => Err("Enter a DOI (10.xxxx/...) or an arXiv id (e.g. 2501.01234), or paste a doi.org or arxiv.org link.".into()),
    }
}

// ---------- Crossref ----------

fn strip_tags(s: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let text = re.replace_all(s, " ");
    let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").replace("&quot;", "\"");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn date_parts(v: &Value) -> Option<(i64, i64, i64)> {
    let parts = v.get("date-parts")?.get(0)?;
    let y = parts.get(0)?.as_i64()?;
    Some((y, parts.get(1).and_then(Value::as_i64).unwrap_or(1), parts.get(2).and_then(Value::as_i64).unwrap_or(1)))
}

fn first_str(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::Array(a)) => a.first().and_then(Value::as_str).unwrap_or("").to_string(),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

/// Converts a Crossref work record into an Item. Also returns its publication date (YYYY-MM-DD).
pub fn crossref_to_item(w: &Value) -> (Item, String) {
    let item_type = match w.get("type").and_then(Value::as_str).unwrap_or("") {
        "journal-article" => "article",
        "proceedings-article" => "inproceedings",
        "book-chapter" => "incollection",
        "book" | "monograph" | "edited-book" | "reference-book" => "book",
        "report" => "techreport",
        "dissertation" => "phdthesis",
        "posted-content" => "misc",
        _ => "misc",
    };
    let creators = w
        .get("author")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let family = p.get("family").and_then(Value::as_str).or_else(|| p.get("name").and_then(Value::as_str))?;
                    Some(Creator { family: family.to_string(), given: p.get("given").and_then(Value::as_str).unwrap_or("").to_string() })
                })
                .collect()
        })
        .unwrap_or_default();
    let date = ["published-print", "published-online", "published", "issued", "created"]
        .iter()
        .find_map(|k| w.get(*k).and_then(date_parts))
        .map(|(y, m, d)| format!("{y:04}-{m:02}-{d:02}"))
        .unwrap_or_default();
    let doi = w.get("DOI").and_then(Value::as_str).unwrap_or("").to_string();
    let item = Item {
        item_type: item_type.into(),
        title: strip_tags(&first_str(w, "title")),
        creators,
        year: date.get(..4).unwrap_or("").to_string(),
        venue: strip_tags(&first_str(w, "container-title")),
        volume: w.get("volume").and_then(Value::as_str).unwrap_or("").into(),
        issue: w.get("issue").and_then(Value::as_str).unwrap_or("").into(),
        pages: w.get("page").and_then(Value::as_str).or_else(|| w.get("article-number").and_then(Value::as_str)).unwrap_or("").into(),
        publisher: w.get("publisher").and_then(Value::as_str).unwrap_or("").into(),
        url: if doi.is_empty() { w.get("URL").and_then(Value::as_str).unwrap_or("").into() } else { format!("https://doi.org/{doi}") },
        doi,
        abstract_text: strip_tags(w.get("abstract").and_then(Value::as_str).unwrap_or("")).trim_start_matches("Abstract ").to_string(),
        ..Default::default()
    };
    (item, date)
}

pub async fn fetch_doi(doi: &str) -> Result<Item, String> {
    let url = format!("https://api.crossref.org/works/{}", urlencode(doi));
    let res = client().get(&url).send().await.map_err(net_err("Crossref"))?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(format!("Crossref has no record for DOI {doi}."));
    }
    if !res.status().is_success() {
        return Err(format!("Crossref returned an error (HTTP {}). Try again later.", res.status().as_u16()));
    }
    let body: Value = res.json().await.map_err(net_err("Crossref"))?;
    Ok(crossref_to_item(&body["message"]).0)
}

/// Journal articles first deposited on or after `since`.
pub async fn fetch_journal(issn: &str, since: NaiveDate) -> Result<Vec<(Item, String)>, String> {
    let mut out = Vec::new();
    let mut cursor = "*".to_string();
    // Cap at 2000 records: a busy journal over a week is a few hundred.
    for _ in 0..4 {
        let url = format!(
            "https://api.crossref.org/journals/{issn}/works?filter=from-created-date:{since},type:journal-article&rows=500&cursor={}&select=DOI,title,author,container-title,abstract,published-print,published-online,issued,created,URL,volume,issue,page,article-number,type,publisher",
            urlencode(&cursor)
        );
        let res = client().get(&url).send().await.map_err(net_err("Crossref"))?;
        if !res.status().is_success() {
            return Err(format!("Crossref returned HTTP {} for journal {issn}.", res.status().as_u16()));
        }
        let body: Value = res.json().await.map_err(net_err("Crossref"))?;
        let items = body["message"]["items"].as_array().cloned().unwrap_or_default();
        let n = items.len();
        out.extend(items.iter().map(crossref_to_item));
        match body["message"]["next-cursor"].as_str() {
            Some(next) if n == 500 => cursor = next.to_string(),
            _ => break,
        }
    }
    Ok(out)
}

/// A journal found by name in Crossref.
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JournalHit {
    pub name: String,
    pub issn: String,
    pub publisher: String,
}

/// Prefers the electronic ISSN (Crossref files new articles under it), else the print one.
pub fn journal_from_crossref(j: &Value) -> Option<JournalHit> {
    let name = j.get("title").and_then(Value::as_str)?.trim().to_string();
    let types = j.get("issn-type").and_then(Value::as_array).cloned().unwrap_or_default();
    let typed = |t: &str| types.iter().find(|x| x["type"] == t).and_then(|x| x["value"].as_str()).map(String::from);
    let issn = typed("electronic")
        .or_else(|| typed("print"))
        .or_else(|| j.get("ISSN").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str).map(String::from))?;
    Some(JournalHit { name, issn, publisher: j.get("publisher").and_then(Value::as_str).unwrap_or("").to_string() })
}

/// Journals whose title matches `query`, for picking the journals to follow.
pub async fn search_journals(query: &str) -> Result<Vec<JournalHit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(vec![]);
    }
    let url = format!("https://api.crossref.org/journals?query={}&rows=15", urlencode(q));
    let res = client().get(&url).send().await.map_err(net_err("Crossref"))?;
    if !res.status().is_success() {
        return Err(format!("Crossref returned an error (HTTP {}). Try again later.", res.status().as_u16()));
    }
    let body: Value = res.json().await.map_err(net_err("Crossref"))?;
    let mut out: Vec<JournalHit> = Vec::new();
    for j in body["message"]["items"].as_array().into_iter().flatten() {
        if let Some(hit) = journal_from_crossref(j) {
            if !out.iter().any(|h| h.issn == hit.issn) {
                out.push(hit);
            }
        }
    }
    Ok(out)
}

// ---------- OpenAlex (abstracts) ----------

/// Rebuilds abstract text from OpenAlex's {word: [positions]} index.
pub fn inverted_to_text(inv: &Value) -> String {
    let Some(map) = inv.as_object() else { return String::new() };
    let mut words: Vec<(u64, &str)> =
        map.iter().flat_map(|(w, ps)| ps.as_array().into_iter().flatten().filter_map(|p| p.as_u64()).map(move |p| (p, w.as_str()))).collect();
    words.sort_unstable();
    words.into_iter().map(|(_, w)| w).collect::<Vec<_>>().join(" ")
}

/// Fills in missing abstracts from OpenAlex, which has them for many papers
/// whose publishers don't send abstracts to Crossref. Failures are ignored.
pub async fn fill_abstracts(items: &mut [(Item, String)]) {
    let missing: Vec<usize> = items.iter().enumerate().filter(|(_, (it, _))| it.abstract_text.is_empty() && !it.doi.is_empty()).map(|(i, _)| i).collect();
    for chunk in missing.chunks(50) {
        let filter = chunk.iter().map(|&i| items[i].0.doi.clone()).collect::<Vec<_>>().join("|");
        let url = format!("https://api.openalex.org/works?filter=doi:{}&select=doi,abstract_inverted_index&per_page=50", urlencode(&filter));
        let Ok(res) = client().get(&url).send().await else { return };
        let Ok(body) = res.json::<Value>().await else { return };
        for w in body["results"].as_array().into_iter().flatten() {
            let doi = w["doi"].as_str().unwrap_or("").trim_start_matches("https://doi.org/").to_lowercase();
            let text = inverted_to_text(&w["abstract_inverted_index"]);
            if text.is_empty() {
                continue;
            }
            if let Some(&i) = chunk.iter().find(|&&i| items[i].0.doi.to_lowercase() == doi) {
                items[i].0.abstract_text = text;
            }
        }
    }
}

// ---------- arXiv ----------

/// Parses an arXiv Atom feed into items with their PDF links.
pub fn parse_arxiv_feed(xml: &str) -> Result<Vec<(Item, String, String)>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("arXiv sent an unreadable response: {e}"))?;
    let text = |n: roxmltree::Node, name: &str| -> String {
        n.children().find(|c| c.has_tag_name(name)).and_then(|c| c.text()).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
    };
    let mut out = Vec::new();
    for entry in doc.descendants().filter(|n| n.has_tag_name("entry")) {
        let id_url = text(entry, "id");
        let Some(raw_id) = id_url.split("/abs/").nth(1) else { continue };
        let arxiv_id = raw_id.rsplit_once('v').filter(|(_, v)| v.chars().all(|c| c.is_ascii_digit())).map_or(raw_id, |(base, _)| base).to_string();
        let creators = entry
            .children()
            .filter(|c| c.has_tag_name("author"))
            .map(|a| {
                let name = text(a, "name");
                match name.rsplit_once(' ') {
                    Some((given, family)) => Creator { family: family.into(), given: given.into() },
                    None => Creator { family: name, given: String::new() },
                }
            })
            .collect();
        let published = text(entry, "published");
        let doi = text(entry, "doi");
        let journal_ref = text(entry, "journal_ref");
        let pdf_url = entry
            .children()
            .find(|c| c.has_tag_name("link") && c.attribute("title") == Some("pdf"))
            .and_then(|c| c.attribute("href"))
            .map(String::from)
            .unwrap_or_else(|| format!("https://arxiv.org/pdf/{arxiv_id}"));
        let item = Item {
            item_type: if doi.is_empty() { "misc".into() } else { "article".into() },
            title: text(entry, "title"),
            creators,
            year: published.get(..4).unwrap_or("").to_string(),
            venue: journal_ref,
            url: format!("https://arxiv.org/abs/{arxiv_id}"),
            doi,
            arxiv_id,
            abstract_text: text(entry, "summary"),
            ..Default::default()
        };
        out.push((item, pdf_url, published.get(..10).unwrap_or("").to_string()));
    }
    Ok(out)
}

/// How long to wait before retry `attempt` (1-based) after a 429/503: the
/// server's Retry-After (seconds) if it gave one, capped at 2 minutes, else 5 s, 20 s, 60 s.
pub fn arxiv_backoff(attempt: u32, retry_after: Option<&str>) -> Duration {
    if let Some(secs) = retry_after.and_then(|v| v.trim().parse::<u64>().ok()) {
        return Duration::from_secs(secs.clamp(3, 120));
    }
    Duration::from_secs([5, 20, 60][(attempt as usize - 1).min(2)])
}

/// arXiv rate-limits busy (shared, e.g. university) networks with HTTP 429. Its
/// API asks for at most one request every 3 seconds, so retry patiently.
async fn arxiv_get(query: &str) -> Result<String, String> {
    let url = format!("https://export.arxiv.org/api/query?{query}");
    let mut attempt = 0;
    loop {
        attempt += 1;
        let res = client().get(&url).send().await.map_err(net_err("arXiv"))?;
        let status = res.status().as_u16();
        if res.status().is_success() {
            return res.text().await.map_err(net_err("arXiv"));
        }
        let busy = status == 429 || status == 503;
        if !busy || attempt > 3 {
            return Err(if status == 429 {
                "arXiv is limiting requests from your network (HTTP 429).".to_string()
            } else {
                format!("arXiv returned an error (HTTP {status}).")
            });
        }
        let retry_after = res.headers().get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok()).map(str::to_string);
        tokio::time::sleep(arxiv_backoff(attempt, retry_after.as_deref())).await;
    }
}

/// Looks up papers by arXiv id. Returns (item, pdf url).
/// Falls back to arXiv's OAI-PMH service when the export API refuses the
/// request (some networks get HTTP 403 from export.arxiv.org).
pub async fn fetch_arxiv_ids(ids: &[String]) -> Result<Vec<(Item, String)>, String> {
    let api = async {
        let xml = arxiv_get(&format!("id_list={}&max_results={}", ids.join(","), ids.len())).await?;
        Ok::<_, String>(parse_arxiv_feed(&xml)?.into_iter().filter(|(it, _, _)| !it.title.is_empty() && it.title != "Error").map(|(it, pdf, _)| (it, pdf)).collect::<Vec<_>>())
    };
    let api_err = match api.await {
        Ok(found) => return Ok(found),
        Err(e) => e,
    };
    let mut out = Vec::new();
    for id in ids {
        match fetch_arxiv_oai(id).await {
            Ok(Some(found)) => out.push(found),
            Ok(None) => {}
            Err(_) => return Err(api_err),
        }
    }
    Ok(out)
}

/// One paper from arXiv's OAI-PMH service; None when arXiv doesn't know the id.
async fn fetch_arxiv_oai(id: &str) -> Result<Option<(Item, String)>, String> {
    let url = format!("https://oaipmh.arxiv.org/oai?verb=GetRecord&metadataPrefix=arXiv&identifier=oai:arXiv.org:{id}");
    let res = client().get(&url).send().await.map_err(net_err("arXiv"))?;
    if !res.status().is_success() {
        return Err(format!("arXiv returned an error (HTTP {}).", res.status().as_u16()));
    }
    parse_arxiv_oai(&res.text().await.map_err(net_err("arXiv"))?)
}

/// Parses an OAI-PMH GetRecord response in arXiv's own metadata format.
pub fn parse_arxiv_oai(xml: &str) -> Result<Option<(Item, String)>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("arXiv sent an unreadable response: {e}"))?;
    let Some(rec) = doc.descendants().find(|n| n.has_tag_name("arXiv")) else { return Ok(None) };
    let text = |n: roxmltree::Node, name: &str| -> String {
        n.children().find(|c| c.has_tag_name(name)).and_then(|c| c.text()).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
    };
    let arxiv_id = text(rec, "id");
    if arxiv_id.is_empty() {
        return Ok(None);
    }
    let creators = rec
        .descendants()
        .filter(|c| c.has_tag_name("author"))
        .map(|a| Creator { family: text(a, "keyname"), given: text(a, "forenames") })
        .filter(|c| !c.family.is_empty())
        .collect();
    let doi = text(rec, "doi");
    let item = Item {
        item_type: if doi.is_empty() { "misc".into() } else { "article".into() },
        title: text(rec, "title"),
        creators,
        year: text(rec, "created").get(..4).unwrap_or("").to_string(),
        venue: text(rec, "journal-ref"),
        url: format!("https://arxiv.org/abs/{arxiv_id}"),
        doi,
        abstract_text: text(rec, "abstract"),
        arxiv_id: arxiv_id.clone(),
        ..Default::default()
    };
    Ok(Some((item, format!("https://arxiv.org/pdf/{arxiv_id}"))))
}

/// Builds the arXiv search query: any of the categories, any keyword in the
/// title or abstract, submitted since `since`.
pub fn arxiv_query(categories: &[String], keywords: &[String], since: NaiveDate, until: NaiveDate) -> String {
    let cats = categories.iter().map(|c| format!("cat:{c}")).collect::<Vec<_>>().join(" OR ");
    let kws = keywords
        .iter()
        .map(|k| k.replace('"', ""))
        .filter(|k| !k.trim().is_empty())
        .map(|k| if k.contains(' ') { format!("ti:\"{k}\" OR abs:\"{k}\"") } else { format!("ti:{k} OR abs:{k}") })
        .collect::<Vec<_>>()
        .join(" OR ");
    let mut parts = Vec::new();
    if !cats.is_empty() {
        parts.push(format!("({cats})"));
    }
    if !kws.is_empty() {
        parts.push(format!("({kws})"));
    }
    parts.push(format!("submittedDate:[{}0000 TO {}2359]", since.format("%Y%m%d"), until.format("%Y%m%d")));
    parts.join(" AND ")
}

/// Recent arXiv papers matching the categories and keywords. Returns (item, pdf url, date).
pub async fn fetch_arxiv_recent(categories: &[String], keywords: &[String], since: NaiveDate) -> Result<Vec<(Item, String, String)>, String> {
    let until = chrono::Utc::now().date_naive();
    let q = arxiv_query(categories, keywords, since, until);
    let xml = arxiv_get(&format!("search_query={}&sortBy=submittedDate&sortOrder=descending&max_results=300", urlencode(&q))).await?;
    parse_arxiv_feed(&xml)
}

// ---------- PDF download ----------

pub async fn download_pdf(url: &str) -> Result<Vec<u8>, String> {
    let res = client().get(url).send().await.map_err(net_err("the PDF server"))?;
    if !res.status().is_success() {
        return Err(format!("The PDF download failed (HTTP {}).", res.status().as_u16()));
    }
    let bytes = res.bytes().await.map_err(net_err("the PDF server"))?;
    if !bytes.starts_with(b"%PDF") {
        return Err("The link didn't return a PDF (the publisher may need a login). Download it in your browser and drop it on the item.".into());
    }
    Ok(bytes.to_vec())
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_identifiers() {
        use Identifier::*;
        assert_eq!(parse_identifier("10.1016/j.jcp.2024.112345"), Some(Doi("10.1016/j.jcp.2024.112345".into())));
        assert_eq!(parse_identifier("https://doi.org/10.1007/s10915-025-02891-2."), Some(Doi("10.1007/s10915-025-02891-2".into())));
        assert_eq!(parse_identifier("arXiv:2501.01234v2"), Some(Arxiv("2501.01234".into())));
        assert_eq!(parse_identifier("https://arxiv.org/abs/2410.12345"), Some(Arxiv("2410.12345".into())));
        assert_eq!(parse_identifier("2410.12345"), Some(Arxiv("2410.12345".into())));
        assert_eq!(parse_identifier("math.NA/0601001"), Some(Arxiv("math.NA/0601001".into())));
        assert_eq!(parse_identifier("10.48550/arXiv.2410.12345"), Some(Arxiv("2410.12345".into())));
        assert_eq!(parse_identifier("hello world"), None);
    }

    #[test]
    fn builds_arxiv_query() {
        let d = NaiveDate::from_ymd_opt(2026, 10, 30).unwrap();
        let q = arxiv_query(&["math.NA".into(), "physics.comp-ph".into()], &["WENO".into(), "relativistic hydrodynamics".into()], d, d);
        assert_eq!(
            q,
            "(cat:math.NA OR cat:physics.comp-ph) AND (ti:WENO OR abs:WENO OR ti:\"relativistic hydrodynamics\" OR abs:\"relativistic hydrodynamics\") AND submittedDate:[202610300000 TO 202610302359]"
        );
    }

    #[test]
    fn parses_arxiv_atom() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom">
  <entry>
    <id>http://arxiv.org/abs/2510.01234v2</id>
    <published>2025-10-01T17:00:00Z</published>
    <title>An Alternative WENO
      Scheme</title>
    <summary>  We propose a scheme.  </summary>
    <author><name>Leela Nair</name></author>
    <author><name>Chi-Wang Shu</name></author>
    <arxiv:doi>10.1016/j.jcp.2025.1</arxiv:doi>
    <link title="pdf" href="https://arxiv.org/pdf/2510.01234v2" rel="related" type="application/pdf"/>
  </entry>
</feed>"#;
        let items = parse_arxiv_feed(xml).unwrap();
        let (it, pdf, date) = &items[0];
        assert_eq!(it.arxiv_id, "2510.01234");
        assert_eq!(it.title, "An Alternative WENO Scheme");
        assert_eq!(it.abstract_text, "We propose a scheme.");
        assert_eq!(it.creators[1], Creator { family: "Shu".into(), given: "Chi-Wang".into() });
        assert_eq!(it.doi, "10.1016/j.jcp.2025.1");
        assert_eq!(it.item_type, "article");
        assert_eq!(pdf, "https://arxiv.org/pdf/2510.01234v2");
        assert_eq!(date, "2025-10-01");
    }

    #[test]
    fn reads_crossref_journal() {
        let j: Value = serde_json::from_str(
            r#"{"title":"Nature Genetics","publisher":"Springer","ISSN":["1061-4036","1546-1718"],
                "issn-type":[{"value":"1061-4036","type":"print"},{"value":"1546-1718","type":"electronic"}]}"#,
        )
        .unwrap();
        assert_eq!(journal_from_crossref(&j).unwrap(), JournalHit { name: "Nature Genetics".into(), issn: "1546-1718".into(), publisher: "Springer".into() });
        let bare: Value = serde_json::from_str(r#"{"title":"X","ISSN":["1234-5678"]}"#).unwrap();
        assert_eq!(journal_from_crossref(&bare).unwrap().issn, "1234-5678");
        assert!(journal_from_crossref(&serde_json::json!({"title":"No ISSN"})).is_none());
    }

    #[test]
    fn rebuilds_openalex_abstract() {
        let inv: Value = serde_json::from_str(r#"{"schemes":[2],"WENO":[1],"New":[0],"for":[3],"RHD.":[4]}"#).unwrap();
        assert_eq!(inverted_to_text(&inv), "New WENO schemes for RHD.");
    }

    #[test]
    fn parses_arxiv_oai_record() {
        let xml = r#"<?xml version="1.0"?><OAI-PMH xmlns="http://www.openarchives.org/OAI/2.0/"><GetRecord><record><metadata>
<arXiv xmlns="http://arxiv.org/OAI/arXiv/"><id>2611.21671</id><created>2026-11-13</created>
<authors><author><keyname>Ruhi</keyname><forenames>Ankit</forenames></author><author><keyname>KS</keyname><forenames>Shrinath</forenames></author></authors>
<title>A Riemann-invariant
 contact-capturing scheme</title><doi>10.1000/x</doi><abstract>We study.</abstract></arXiv></metadata></record></GetRecord></OAI-PMH>"#;
        let (it, pdf) = parse_arxiv_oai(xml).unwrap().unwrap();
        assert_eq!(it.title, "A Riemann-invariant contact-capturing scheme");
        assert_eq!(it.creators.len(), 2);
        assert_eq!(it.creators[0].family, "Ruhi");
        assert_eq!(it.year, "2026");
        assert_eq!(it.doi, "10.1000/x");
        assert_eq!(pdf, "https://arxiv.org/pdf/2611.21671");
        let missing = r#"<OAI-PMH xmlns="http://www.openarchives.org/OAI/2.0/"><error code="idDoesNotExist">x</error></OAI-PMH>"#;
        assert!(parse_arxiv_oai(missing).unwrap().is_none());
    }

    #[test]
    fn converts_crossref_work() {
        let w: Value = serde_json::from_str(
            r#"{"type":"journal-article","title":["Entropy <i>stable</i> schemes"],"author":[{"given":"Praveen","family":"Chandrashekar"}],
                "container-title":["Journal of Computational Physics"],"published-print":{"date-parts":[[2025,3]]},"volume":"520",
                "article-number":"113456","DOI":"10.1016/j.jcp.2024.113456","abstract":"<jats:p>Abstract We study.</jats:p>","publisher":"Elsevier BV"}"#,
        )
        .unwrap();
        let (it, date) = crossref_to_item(&w);
        assert_eq!(it.title, "Entropy stable schemes");
        assert_eq!(it.year, "2025");
        assert_eq!(date, "2025-03-01");
        assert_eq!(it.pages, "113456");
        assert_eq!(it.abstract_text, "We study.");
        assert_eq!(it.url, "https://doi.org/10.1016/j.jcp.2024.113456");
    }
}
