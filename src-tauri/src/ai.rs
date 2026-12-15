//! Ranks and summarises suggested papers with an AI model: Claude (Anthropic),
//! ChatGPT (OpenAI) or Gemini (Google). Each provider is called over HTTP with
//! the same prompt and the same JSON schema for the answer.
//!
//! API keys stay in the Rust process (the web view never sees them) and are
//! stored one per provider in `<config dir>/lectio/<provider>-key`, readable
//! only by the user.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::sources::client;

const BATCH: usize = 25;

// ---------- Providers ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Anthropic,
    OpenAi,
    Gemini,
}

impl Provider {
    pub fn parse(s: &str) -> Option<Provider> {
        match s {
            "anthropic" => Some(Provider::Anthropic),
            "openai" => Some(Provider::OpenAi),
            "gemini" => Some(Provider::Gemini),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic",
            Provider::OpenAi => "openai",
            Provider::Gemini => "gemini",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::Anthropic => "Claude",
            Provider::OpenAi => "ChatGPT",
            Provider::Gemini => "Gemini",
        }
    }

    fn env_vars(self) -> &'static [&'static str] {
        match self {
            Provider::Anthropic => &["ANTHROPIC_API_KEY"],
            Provider::OpenAi => &["OPENAI_API_KEY"],
            Provider::Gemini => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        }
    }
}

// ---------- API keys ----------

pub fn key_path(config_dir: &Path, p: Provider) -> PathBuf {
    config_dir.join("lectio").join(format!("{}-key", p.id()))
}

/// The key saved in Lectio, or else from the provider's usual environment variable.
pub fn read_key(config_dir: &Path, p: Provider) -> Option<String> {
    let env = p.env_vars().iter().find_map(|v| std::env::var(v).ok().filter(|k| !k.trim().is_empty()));
    pick_key(std::fs::read_to_string(key_path(config_dir, p)).ok(), env)
}

fn pick_key(file: Option<String>, env: Option<String>) -> Option<String> {
    let clean = |k: String| Some(k.trim().to_string()).filter(|k| !k.is_empty());
    file.and_then(clean).or_else(|| env.and_then(clean))
}

/// Saves a key, readable only by the user (mode 600 on Linux and macOS).
pub fn write_key(config_dir: &Path, p: Provider, key: &str) -> Result<(), String> {
    let path = key_path(config_dir, p);
    let dir = path.parent().expect("key file has a folder");
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let key = key.trim();
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| format!("Couldn't save the key: {e}"))?;
        f.write_all(key.as_bytes()).map_err(|e| format!("Couldn't save the key: {e}"))?;
        // An older file may have been created with wider permissions.
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    std::fs::write(&path, key).map_err(|e| format!("Couldn't save the key: {e}"))?;
    Ok(())
}

pub fn delete_key(config_dir: &Path, p: Provider) -> Result<(), String> {
    match std::fs::remove_file(key_path(config_dir, p)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Couldn't remove the key: {e}")),
    }
}

// ---------- Models ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
}

/// Turns HTTP failures into plain sentences.
fn api_error(p: Provider, status: u16, body: &Value) -> String {
    let msg = body["error"]["message"].as_str().or_else(|| body["error"].as_str()).unwrap_or("unknown error");
    match status {
        401 | 403 => format!("The {} API key was rejected. Check that it is copied in full and still active.", p.name()),
        429 => format!("The {} API limit was hit (too many requests, or no credit left on the account). {msg}", p.name()),
        404 => format!("{} doesn't know this model ({msg}). Pick another model in Settings.", p.name()),
        _ => format!("{} API error {status}: {msg}", p.name()),
    }
}

fn net_error(p: Provider, e: reqwest::Error) -> String {
    if e.is_connect() || e.is_timeout() {
        format!("Couldn't reach the {} API. Check your internet connection.", p.name())
    } else {
        format!("{} request failed: {e}", p.name())
    }
}

async fn get_json(p: Provider, req: reqwest::RequestBuilder) -> Result<Value, String> {
    let res = req.send().await.map_err(|e| net_error(p, e))?;
    let status = res.status();
    let v: Value = res.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        return Err(api_error(p, status.as_u16(), &v));
    }
    Ok(v)
}

/// The models the key can use for text, newest first. Doubles as a key check.
pub async fn list_models(p: Provider, key: &str) -> Result<Vec<ModelInfo>, String> {
    match p {
        Provider::Anthropic => {
            let v = get_json(
                p,
                client().get("https://api.anthropic.com/v1/models?limit=100").header("x-api-key", key).header("anthropic-version", "2023-06-01"),
            )
            .await?;
            let all: Vec<ModelInfo> = v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| {
                    let id = m["id"].as_str()?.to_string();
                    Some(ModelInfo { label: m["display_name"].as_str().unwrap_or(&id).to_string(), id })
                })
                .collect();
            Ok(anthropic_current(all))
        }
        Provider::OpenAi => {
            let v = get_json(p, client().get("https://api.openai.com/v1/models").bearer_auth(key)).await?;
            let mut list: Vec<(i64, String)> = v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| Some((m["created"].as_i64().unwrap_or(0), m["id"].as_str()?.to_string())))
                .filter(|(_, id)| openai_text_model(id))
                .collect();
            list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            Ok(list.into_iter().map(|(_, id)| ModelInfo { label: id.clone(), id }).collect())
        }
        Provider::Gemini => {
            let v = get_json(p, client().get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000").header("x-goog-api-key", key)).await?;
            let mut list: Vec<ModelInfo> = v["models"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| m["supportedGenerationMethods"].as_array().is_some_and(|a| a.iter().any(|x| x == "generateContent")))
                .filter_map(|m| {
                    let id = m["name"].as_str()?.trim_start_matches("models/").to_string();
                    Some(ModelInfo { label: m["displayName"].as_str().unwrap_or(&id).to_string(), id })
                })
                .filter(|m| gemini_text_model(&m.id))
                .collect();
            list.sort_by(|a, b| version_key(&b.id).cmp(&version_key(&a.id)).then_with(|| a.id.cmp(&b.id)));
            Ok(list)
        }
    }
}

/// Current-generation Claude models first; older ones only if none are listed.
fn anthropic_current(all: Vec<ModelInfo>) -> Vec<ModelInfo> {
    let current: Vec<ModelInfo> = all.iter().filter(|m| anthropic_is_current(&m.id)).cloned().collect();
    if current.is_empty() { all } else { current }
}

fn anthropic_is_current(id: &str) -> bool {
    ["claude-opus-5", "claude-sonnet-5", "claude-haiku-5", "claude-fable-5"].iter().any(|p| id.starts_with(p))
}

fn openai_text_model(id: &str) -> bool {
    let chat = id.starts_with("gpt-") || (id.starts_with('o') && id.chars().nth(1).is_some_and(|c| c.is_ascii_digit()));
    let excluded = ["audio", "realtime", "tts", "transcribe", "image", "search", "embedding", "instruct", "moderation", "dall-e", "whisper", "codex", "computer-use", "deep-research"];
    chat && !excluded.iter().any(|x| id.contains(x))
}

fn gemini_text_model(id: &str) -> bool {
    let excluded = ["embedding", "image", "tts", "audio", "live", "aqa", "vision", "robotics", "computer-use", "veo", "imagen"];
    id.starts_with("gemini") && !excluded.iter().any(|x| id.contains(x))
}

/// Numbers in a model id, for sorting newest first ("gemini-3.6-flash" → [3, 6]).
fn version_key(id: &str) -> Vec<u32> {
    id.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).take(3).filter_map(|s| s.parse().ok()).collect()
}

/// A sensible default from the list: Claude Opus 5.5; for ChatGPT and Gemini the
/// newest small, fast model (rating abstracts is a light task), else the newest.
pub fn default_model(p: Provider, models: &[ModelInfo]) -> String {
    let find = |pred: &dyn Fn(&str) -> bool| models.iter().find(|m| pred(&m.id)).map(|m| m.id.clone());
    let fallback = models.first().map(|m| m.id.clone()).unwrap_or_default();
    let stable = |id: &str| !id.contains("preview") && !id.contains("exp") && !id.contains("latest");
    match p {
        Provider::Anthropic => find(&|id| id == "claude-opus-5-5").or_else(|| find(&|id| id.starts_with("claude-opus"))).unwrap_or(fallback),
        Provider::OpenAi => find(&|id| id.contains("mini") && !id.contains("nano") && stable(id) && !id.chars().rev().take(10).all(|c| c.is_ascii_digit() || c == '-'))
            .or_else(|| find(&|id| id.contains("mini")))
            .unwrap_or(fallback),
        Provider::Gemini => find(&|id| id.contains("flash") && !id.contains("lite") && stable(id)).or_else(|| find(&|id| id.contains("flash"))).unwrap_or(fallback),
    }
}

// ---------- Ranking ----------

pub struct Candidate {
    pub id: String,
    pub title: String,
    pub venue: String,
    pub abstract_text: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Rating {
    pub id: String,
    pub relevance: f64,
    pub summary: String,
    pub why: String,
}

const SYSTEM: &str = "You help a researcher triage newly published papers. \
For each paper, rate how relevant it is to the researcher's interests from 0 (unrelated) to 10 (directly on their topic), \
write a plain two-sentence summary of what the paper does and finds, and give one short sentence on why it does or doesn't \
matter to this researcher. Judge from the title and abstract only; if the abstract is missing, say so in the summary and rate \
from the title. Be strict: keyword overlap alone is not relevance. Answer with JSON only, in the form \
{\"papers\": [{\"id\": ..., \"relevance\": ..., \"summary\": ..., \"why\": ...}]}, with one entry for every paper.";

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "papers": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "string"},
                        "relevance": {"type": "number"},
                        "summary": {"type": "string"},
                        "why": {"type": "string"}
                    },
                    "required": ["id", "relevance", "summary", "why"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["papers"],
        "additionalProperties": false
    })
}

pub struct Interests<'a> {
    pub field: &'a str,
    pub keywords: &'a [String],
    pub library_titles: &'a [String],
}

fn prompt(i: &Interests, papers: &[Candidate]) -> String {
    let mut p = String::new();
    p.push_str("<interests>\n");
    if !i.field.trim().is_empty() {
        p.push_str("Research area: ");
        p.push_str(i.field.trim());
        p.push('\n');
    }
    p.push_str("Keywords: ");
    p.push_str(&i.keywords.join("; "));
    if !i.library_titles.is_empty() {
        p.push_str("\nPapers recently added to their library:\n");
        for t in i.library_titles {
            p.push_str("- ");
            p.push_str(t);
            p.push('\n');
        }
    }
    p.push_str("</interests>\n\n<papers>\n");
    for c in papers {
        let abs: String = c.abstract_text.chars().take(2500).collect();
        p.push_str(&format!(
            "<paper id=\"{}\">\nTitle: {}\nVenue: {}\nAbstract: {}\n</paper>\n",
            c.id,
            c.title,
            c.venue,
            if abs.is_empty() { "(not available)" } else { &abs }
        ));
    }
    p.push_str("</papers>\n\nRate every paper above, using its id.");
    p
}

/// The JSON object in a reply, even when wrapped in a ```json fence or prose.
fn extract_json(text: &str) -> &str {
    match (text.find('{'), text.rfind('}')) {
        (Some(a), Some(b)) if b > a => &text[a..=b],
        _ => text,
    }
}

fn parse_ratings(p: Provider, text: &str) -> Result<Vec<Rating>, String> {
    #[derive(Deserialize)]
    struct Out {
        papers: Vec<Rating>,
    }
    serde_json::from_str::<Out>(extract_json(text)).map(|o| o.papers).map_err(|e| format!("Couldn't read {}'s ratings: {e}", p.name()))
}

async fn post(p: Provider, req: reqwest::RequestBuilder, body: &Value) -> Result<Value, (u16, String)> {
    let res = req.timeout(std::time::Duration::from_secs(300)).json(body).send().await.map_err(|e| (0, net_error(p, e)))?;
    let status = res.status();
    let v: Value = res.json().await.map_err(|e| (0, e.to_string()))?;
    if !status.is_success() {
        let raw = v["error"]["message"].as_str().unwrap_or("").to_string();
        return Err((status.as_u16(), if status.as_u16() == 400 { format!("{} API error 400: {raw}", p.name()) } else { api_error(p, status.as_u16(), &v) }));
    }
    Ok(v)
}

/// Claude: the Messages API with structured JSON output. Opus, Sonnet and Fable
/// requests also ask for a server-side fallback model if a safety classifier
/// declines (rare for paper abstracts, but it would otherwise drop a batch).
async fn call_anthropic(key: &str, model: &str, user: String) -> Result<String, String> {
    let p = Provider::Anthropic;
    let mut body = json!({
        "model": model,
        "max_tokens": 16000,
        "system": SYSTEM,
        "messages": [{"role": "user", "content": user}],
        "output_config": {"format": {"type": "json_schema", "schema": schema()}},
    });
    if anthropic_is_current(model) {
        body["output_config"]["effort"] = json!("low");
    }
    let fallback = ["claude-opus-5", "claude-sonnet-5-5", "claude-fable-5"].iter().any(|m| model.starts_with(m));
    let mut req = client().post("https://api.anthropic.com/v1/messages").header("x-api-key", key).header("anthropic-version", "2023-06-01");
    if fallback {
        body["fallbacks"] = json!("default");
        req = req.header("anthropic-beta", "server-side-fallback-2026-07-01");
    }
    let v = post(p, req, &body).await.map_err(|(_, e)| e)?;
    match v["stop_reason"].as_str() {
        Some("refusal") => return Err("Claude declined to rate this batch.".into()),
        Some("max_tokens") => return Err("Claude's answer was cut off.".into()),
        _ => {}
    }
    v["content"]
        .as_array()
        .and_then(|blocks| blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).last())
        .map(String::from)
        .ok_or_else(|| "Claude returned no text.".into())
}

/// ChatGPT: the Responses API with a strict JSON schema.
async fn call_openai(key: &str, model: &str, user: String) -> Result<String, String> {
    let p = Provider::OpenAi;
    let body = json!({
        "model": model,
        "instructions": SYSTEM,
        "input": user,
        "max_output_tokens": 16000,
        "text": {"format": {"type": "json_schema", "name": "paper_ratings", "schema": schema(), "strict": true}},
    });
    let v = post(p, client().post("https://api.openai.com/v1/responses").bearer_auth(key), &body).await.map_err(|(_, e)| e)?;
    if v["status"] == "incomplete" {
        return Err("ChatGPT's answer was cut off.".into());
    }
    let mut text = String::new();
    for item in v["output"].as_array().into_iter().flatten().filter(|i| i["type"] == "message") {
        for c in item["content"].as_array().into_iter().flatten() {
            match c["type"].as_str() {
                Some("output_text") => text.push_str(c["text"].as_str().unwrap_or("")),
                Some("refusal") => return Err("ChatGPT declined to rate this batch.".into()),
                _ => {}
            }
        }
    }
    if text.is_empty() { Err("ChatGPT returned no text.".into()) } else { Ok(text) }
}

/// Gemini: generateContent with a JSON response schema. Tries the current
/// `responseFormat` field first and the older `responseMimeType` +
/// `responseJsonSchema` fields if the API doesn't accept it.
async fn call_gemini(key: &str, model: &str, user: String) -> Result<String, String> {
    let p = Provider::Gemini;
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent", crate::sources::urlencode(model));
    let base = json!({
        "systemInstruction": {"parts": [{"text": SYSTEM}]},
        "contents": [{"role": "user", "parts": [{"text": user}]}],
    });
    let configs = [
        json!({"maxOutputTokens": 16000, "responseFormat": {"text": {"mimeType": "APPLICATION_JSON", "schema": schema()}}}),
        json!({"maxOutputTokens": 16000, "responseMimeType": "application/json", "responseJsonSchema": schema()}),
        json!({"maxOutputTokens": 16000, "responseMimeType": "application/json"}),
    ];
    let mut last_err = String::new();
    let mut v = Value::Null;
    for cfg in configs {
        let mut body = base.clone();
        body["generationConfig"] = cfg;
        match post(p, client().post(&url).header("x-goog-api-key", key), &body).await {
            Ok(ok) => {
                v = ok;
                break;
            }
            // A 400 may mean this form of the schema field isn't known: try the next.
            Err((400, e)) => last_err = e,
            Err((_, e)) => return Err(e),
        }
    }
    if v.is_null() {
        return Err(last_err);
    }
    if let Some(reason) = v["promptFeedback"]["blockReason"].as_str() {
        return Err(format!("Gemini declined to rate this batch ({reason})."));
    }
    let cand = &v["candidates"][0];
    match cand["finishReason"].as_str() {
        Some("MAX_TOKENS") => return Err("Gemini's answer was cut off.".into()),
        Some("SAFETY") | Some("PROHIBITED_CONTENT") | Some("BLOCKLIST") => return Err("Gemini declined to rate this batch.".into()),
        _ => {}
    }
    let text: String = cand["content"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["thought"].as_bool() != Some(true))
        .filter_map(|part| part["text"].as_str())
        .collect();
    if text.is_empty() { Err("Gemini returned no text.".into()) } else { Ok(text) }
}

async fn call(p: Provider, key: &str, model: &str, user: String) -> Result<Vec<Rating>, String> {
    let text = match p {
        Provider::Anthropic => call_anthropic(key, model, user).await?,
        Provider::OpenAi => call_openai(key, model, user).await?,
        Provider::Gemini => call_gemini(key, model, user).await?,
    };
    parse_ratings(p, &text)
}

/// Rates candidates in batches. Batches that fail are skipped and reported.
pub async fn rate(p: Provider, key: &str, model: &str, interests: &Interests<'_>, candidates: &[Candidate]) -> (Vec<Rating>, Vec<String>) {
    let mut ratings = Vec::new();
    let mut errors = Vec::new();
    for chunk in candidates.chunks(BATCH) {
        match call(p, key, model, prompt(interests, chunk)).await {
            Ok(r) => ratings.extend(r.into_iter().map(|mut r| {
                r.relevance = r.relevance.clamp(0.0, 10.0);
                r
            })),
            Err(e) => {
                // A bad key or an unknown model fails every batch the same way.
                let fatal = e.contains("rejected") || e.contains("doesn't know this model") || e.contains("limit was hit");
                errors.push(e);
                if fatal {
                    break;
                }
            }
        }
    }
    (ratings, errors)
}

/// A one-paper request to check that the key and model work end to end.
pub async fn test(p: Provider, key: &str, model: &str) -> Result<(), String> {
    let c = Candidate {
        id: "t".into(),
        title: "A survey of numerical methods for partial differential equations".into(),
        venue: "Test".into(),
        abstract_text: String::new(),
    };
    let kws = ["numerical methods".to_string()];
    let got = call(p, key, model, prompt(&Interests { field: "", keywords: &kws, library_titles: &[] }, &[c])).await?;
    if got.is_empty() {
        return Err(format!("{} answered, but rated no papers.", p.name()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_lists_papers_and_interests() {
        let kws = vec!["CRISPR".to_string(), "gene drive".to_string()];
        let titles = vec!["Old paper".to_string()];
        let p = prompt(
            &Interests { field: "Population genetics of mosquitoes", keywords: &kws, library_titles: &titles },
            &[Candidate { id: "arxiv:1".into(), title: "T".into(), venue: "arXiv".into(), abstract_text: String::new() }],
        );
        assert!(p.contains("Research area: Population genetics of mosquitoes"));
        assert!(p.contains("Keywords: CRISPR; gene drive"));
        assert!(p.contains("- Old paper"));
        assert!(p.contains("<paper id=\"arxiv:1\">"));
        assert!(p.contains("Abstract: (not available)"));
    }

    #[test]
    fn keys_per_provider_with_env_fallback() {
        assert!(key_path(Path::new("/c"), Provider::Gemini).ends_with("lectio/gemini-key"));
        assert_eq!(pick_key(Some("  sk-file \n".into()), Some("sk-env".into())).as_deref(), Some("sk-file"));
        assert_eq!(pick_key(Some(" \n".into()), Some("sk-env".into())).as_deref(), Some("sk-env"));
        assert_eq!(pick_key(None, Some("".into())), None);
        assert_eq!(Provider::parse("openai"), Some(Provider::OpenAi));
        assert_eq!(Provider::parse(""), None);
    }

    #[test]
    fn key_file_is_private() {
        let dir = std::env::temp_dir().join(format!("lectio-test-{}", crate::models::new_id()));
        write_key(&dir, Provider::OpenAi, " sk-test \n").unwrap();
        assert_eq!(std::fs::read_to_string(key_path(&dir, Provider::OpenAi)).unwrap(), "sk-test");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(key_path(&dir, Provider::OpenAi)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        delete_key(&dir, Provider::OpenAi).unwrap();
        delete_key(&dir, Provider::OpenAi).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_json_inside_fences() {
        let text = "```json\n{\"papers\":[{\"id\":\"a\",\"relevance\":7,\"summary\":\"S.\",\"why\":\"W.\"}]}\n```";
        let r = parse_ratings(Provider::Gemini, text).unwrap();
        assert_eq!((r[0].id.as_str(), r[0].relevance), ("a", 7.0));
        assert!(parse_ratings(Provider::Gemini, "no json").is_err());
    }

    #[test]
    fn model_filters_and_defaults() {
        assert!(openai_text_model("gpt-5.6") && openai_text_model("o4-mini"));
        assert!(!openai_text_model("gpt-4o-realtime-preview") && !openai_text_model("text-embedding-3-large") && !openai_text_model("omni-moderation-latest"));
        assert!(gemini_text_model("gemini-3.6-flash") && !gemini_text_model("gemini-embedding-001"));
        let m = |ids: &[&str]| ids.iter().map(|i| ModelInfo { id: i.to_string(), label: i.to_string() }).collect::<Vec<_>>();
        assert_eq!(default_model(Provider::Anthropic, &m(&["claude-haiku-5-5", "claude-opus-5-5", "claude-sonnet-5-5"])), "claude-opus-5-5");
        assert_eq!(default_model(Provider::OpenAi, &m(&["gpt-6", "gpt-6-mini", "gpt-6-nano"])), "gpt-6-mini");
        assert_eq!(default_model(Provider::OpenAi, &m(&["gpt-6"])), "gpt-6");
        let mut g = m(&["gemini-3.5-flash", "gemini-3.6-flash-lite", "gemini-3.6-pro", "gemini-3.6-flash"]);
        g.sort_by(|a, b| version_key(&b.id).cmp(&version_key(&a.id)).then_with(|| a.id.cmp(&b.id)));
        assert_eq!(default_model(Provider::Gemini, &g), "gemini-3.6-flash");
        assert_eq!(anthropic_current(m(&["claude-3-haiku", "claude-sonnet-5-5"])).len(), 1);
    }
}
