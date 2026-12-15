//! Records shared between the database, the metadata sources and the UI.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Creator {
    pub family: String,
    #[serde(default)]
    pub given: String,
}

/// A library entry. `tags`, `collections` and `has_pdf` are filled in when
/// listing and ignored when saving (they have their own commands).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub id: String,
    /// BibTeX entry type: article, inproceedings, book, incollection, phdthesis, techreport, misc.
    pub item_type: String,
    pub title: String,
    pub creators: Vec<Creator>,
    pub year: String,
    /// Journal, proceedings or book title.
    pub venue: String,
    pub volume: String,
    pub issue: String,
    pub pages: String,
    pub publisher: String,
    pub doi: String,
    pub arxiv_id: String,
    pub url: String,
    #[serde(rename = "abstract")]
    pub abstract_text: String,
    pub citekey: String,
    /// Free-form "extra" field, like Zotero's.
    pub extra: String,
    pub starred: bool,
    /// "unread", "reading" or "read".
    pub read_status: String,
    pub date_added: i64,
    pub date_modified: i64,
    pub tags: Vec<String>,
    pub collections: Vec<String>,
    pub has_pdf: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub item_id: String,
    pub content: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub item_id: String,
    pub filename: String,
    pub added_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Suggestion {
    /// "arxiv:2501.01234" or "doi:10.1016/j.jcp.2025.01.001".
    pub id: String,
    /// "arXiv" or the journal name.
    pub source: String,
    pub paper: Item,
    pub pdf_url: String,
    pub published: String,
    pub matched_keywords: Vec<String>,
    /// 0-10. The AI's relevance rating, or a keyword score without an AI key.
    pub score: f64,
    pub summary: String,
    pub reason: String,
    /// "new", "added" or "dismissed".
    pub status: String,
    pub fetched_at: i64,
}

/// A .bib file kept in sync with a collection (or the whole library when
/// `collection_id` is None), for LaTeX projects.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BibExport {
    pub id: String,
    pub collection_id: Option<String>,
    pub path: String,
    pub last_written: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    pub name: String,
    pub issn: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// A sentence or two about the user's research, given to the AI with the keywords.
    pub research_field: String,
    pub keywords: Vec<String>,
    pub arxiv_categories: Vec<String>,
    pub journals: Vec<Journal>,
    /// "anthropic", "openai", "gemini", or "" for no AI (keyword matching only).
    pub provider: String,
    /// The model id for the chosen provider.
    pub model: String,
    /// Suggestions rated below this are hidden.
    pub min_relevance: f64,
    /// How far back the first check looks, in days.
    pub lookback_days: i64,
    /// Start at login and keep running in the tray so the daily check happens.
    pub background: bool,
    /// Desktop notification when the daily check finds new papers.
    pub notify_suggestions: bool,
    /// Local hour (0-23) of the daily check for new papers.
    pub digest_hour: u32,
    /// True once the first-run setup has been finished (or skipped).
    pub onboarded: bool,
}

/// Journals followed on a new install (the user can change them during setup).
pub const DEFAULT_JOURNALS: &[(&str, &str)] = &[
    ("Journal of Computational Physics", "0021-9991"),
    ("Journal of Scientific Computing", "0885-7474"),
    ("Physics of Fluids", "1070-6631"),
    ("Computers & Fluids", "0045-7930"),
    ("Computers & Mathematics with Applications", "0898-1221"),
    ("SIAM Journal on Scientific Computing", "1064-8275"),
    ("SIAM Journal on Numerical Analysis", "0036-1429"),
    ("Communications in Computational Physics", "1815-2406"),
    ("Communications on Applied Mathematics and Computation", "2096-6385"),
    ("Applied Numerical Mathematics", "0168-9274"),
    ("Mathematics of Computation", "0025-5718"),
    ("ESAIM: Mathematical Modelling and Numerical Analysis", "0764-583X"),
    ("IMA Journal of Numerical Analysis", "0272-4979"),
    ("Numerische Mathematik", "0029-599X"),
    ("International Journal for Numerical Methods in Fluids", "0271-2091"),
    ("Journal of Hyperbolic Differential Equations", "0219-8916"),
    ("Computer Methods in Applied Mechanics and Engineering", "0045-7825"),
];

/// arXiv categories followed on a new install: Numerical Analysis.
pub const DEFAULT_ARXIV_CATEGORIES: &[&str] = &["math.NA"];

impl Default for Settings {
    fn default() -> Self {
        Settings {
            research_field: String::new(),
            keywords: vec![],
            arxiv_categories: DEFAULT_ARXIV_CATEGORIES.iter().map(|c| c.to_string()).collect(),
            journals: DEFAULT_JOURNALS.iter().map(|(name, issn)| Journal { name: name.to_string(), issn: issn.to_string() }).collect(),
            provider: String::new(),
            model: String::new(),
            min_relevance: 4.0,
            lookback_days: 7,
            background: false,
            notify_suggestions: true,
            digest_hour: 8,
            onboarded: false,
        }
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
