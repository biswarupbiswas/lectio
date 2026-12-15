//! The daily digest: fetch recent papers from arXiv and the chosen journals,
//! keep those matching the keywords, skip ones already seen or in the
//! library, rate them with the chosen AI, and store them as suggestions. Nothing is
//! added to the library here; the user accepts each suggestion in the Inbox.

use chrono::{Duration, NaiveDate, Utc};
use serde::Serialize;

use crate::ai::{self, Candidate, Interests, Provider};
use crate::db::Db;
use crate::models::{now_ms, Item, Suggestion};
use crate::sources;

#[derive(Debug, Default, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DigestReport {
    pub checked: usize,
    pub matched: usize,
    pub added: usize,
    /// New suggestions at or above the relevance threshold.
    pub shown: i64,
    pub errors: Vec<String>,
    /// "Claude", "ChatGPT" or "Gemini" when the AI rated the papers, else empty.
    pub ranked_by: String,
    pub finished_at: i64,
}

/// Lowercase, with hyphens and punctuation turned into spaces.
fn normalize(s: &str) -> String {
    let mapped: String = s.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' }).collect();
    format!(" {} ", mapped.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn word_matches(token: &str, word: &str) -> bool {
    token == word || token.strip_suffix('s') == Some(word) || token.strip_suffix("es") == Some(word)
}

/// Keywords found in the text. A keyword's words must appear in order, each
/// allowing a plural "s"/"es", with at most one other word between them. So
/// "finite volume" matches "finite-volume" and "finite volumes", "relativistic
/// hydrodynamics" matches "relativistic ideal hydrodynamics", but "equation of
/// state" doesn't match "the wave equation ... initial state".
pub fn matched_keywords(keywords: &[String], text: &str) -> Vec<String> {
    let hay = normalize(text);
    let tokens: Vec<&str> = hay.split_whitespace().collect();
    keywords
        .iter()
        .filter(|k| {
            let needle = normalize(k);
            let words: Vec<&str> = needle.split_whitespace().collect();
            !words.is_empty() && (0..tokens.len()).any(|start| matches_from(&tokens, start, &words))
        })
        .cloned()
        .collect()
}

fn matches_from(tokens: &[&str], start: usize, words: &[&str]) -> bool {
    if !word_matches(tokens[start], words[0]) {
        return false;
    }
    let mut pos = start;
    for w in &words[1..] {
        match (pos + 1..(pos + 3).min(tokens.len())).find(|&i| word_matches(tokens[i], w)) {
            Some(i) => pos = i,
            None => return false,
        }
    }
    true
}

fn suggestion_id(item: &Item) -> String {
    if !item.arxiv_id.is_empty() {
        format!("arxiv:{}", item.arxiv_id)
    } else {
        format!("doi:{}", item.doi.to_lowercase())
    }
}

/// The day to start fetching from: the last run minus a day of overlap
/// (feeds are indexed late), or `lookback_days` on the first run. At most 14 days.
pub fn since_date(last_run_ms: Option<i64>, lookback_days: i64, today: NaiveDate) -> NaiveDate {
    let earliest = today - Duration::days(14);
    let since = match last_run_ms {
        Some(ms) => chrono::DateTime::from_timestamp_millis(ms).map(|d| d.date_naive() - Duration::days(1)).unwrap_or(earliest),
        None => today - Duration::days(lookback_days.clamp(1, 14)),
    };
    since.max(earliest)
}

/// When arXiv last answered, when to retry after a failure, and how many failures in a row.
pub const ARXIV_OK: &str = "last_arxiv_ok";
pub const ARXIV_RETRY_AT: &str = "arxiv_retry_at";
const ARXIV_FAILS: &str = "arxiv_failures";

/// 1 h after the first failure, then 2, 4 and 8 h.
pub fn arxiv_retry_delay_ms(fails: u32) -> i64 {
    3_600_000 * (1i64 << (fails.clamp(1, 4) - 1))
}

/// arXiv's window: from its own last success, or 14 days back if it has never
/// answered although checks have run (so the papers it missed still arrive).
pub fn arxiv_since_date(last_ok_ms: Option<i64>, last_run_ms: Option<i64>, lookback_days: i64, today: NaiveDate) -> NaiveDate {
    match (last_ok_ms, last_run_ms) {
        (Some(ok), _) => since_date(Some(ok), lookback_days, today),
        (None, Some(_)) => since_date(Some(0), lookback_days, today),
        (None, None) => since_date(None, lookback_days, today),
    }
}

/// `ai` is the provider, its key and the model, when an AI is set up.
pub async fn run(db: &Db, ai: Option<(Provider, String, String)>) -> DigestReport {
    let mut report = DigestReport::default();
    let settings = match db.settings() {
        Ok(s) => s,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    let keywords: Vec<String> = settings.keywords.iter().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect();
    if keywords.is_empty() {
        report.errors.push("Add some keywords in Settings so Lectio knows what to look for.".into());
        return report;
    }
    if settings.arxiv_categories.is_empty() && settings.journals.is_empty() {
        report.errors.push("Choose some arXiv categories or journals in Settings so Lectio knows where to look.".into());
        return report;
    }
    let last_run: Option<i64> = db.get_value("last_digest").ok().flatten().and_then(|v| v.parse().ok());
    let today = Utc::now().date_naive();
    let since = since_date(last_run, settings.lookback_days, today);
    // arXiv keeps its own window, so a day it failed on is caught up later.
    let arxiv_since = arxiv_since_date(db.get_value(ARXIV_OK).ok().flatten().and_then(|v| v.parse().ok()), last_run, settings.lookback_days, today);

    // (suggestion, text used for keyword matching)
    let mut found: Vec<Suggestion> = Vec::new();
    // With an AI available, journal papers are all rated (journal abstracts are
    // often missing, so a title without the keyword can still be on topic).
    // Without it, only keyword matches are kept.
    let rate_all_journal_papers = ai.is_some();
    let mut consider = |item: Item, source: String, pdf_url: String, published: String, require_match: bool, report: &mut DigestReport| {
        report.checked += 1;
        if item.title.is_empty() || (item.doi.is_empty() && item.arxiv_id.is_empty()) {
            return;
        }
        let matched = matched_keywords(&keywords, &format!("{} {}", item.title, item.abstract_text));
        if matched.is_empty() && require_match {
            return;
        }
        if !matched.is_empty() {
            report.matched += 1;
        }
        let id = suggestion_id(&item);
        if found.iter().any(|s| s.id == id || (!item.doi.is_empty() && s.paper.doi.eq_ignore_ascii_case(&item.doi))) {
            return;
        }
        if db.suggestion_exists(&id).unwrap_or(true) || db.find_duplicate(&item).ok().flatten().is_some() {
            return;
        }
        found.push(Suggestion {
            id,
            source,
            paper: item,
            pdf_url,
            published,
            score: 0.0,
            matched_keywords: matched,
            status: "new".into(),
            fetched_at: now_ms(),
            ..Default::default()
        });
    };

    if settings.arxiv_categories.is_empty() {
        let _ = db.set_value(ARXIV_RETRY_AT, "0");
    } else {
        match sources::fetch_arxiv_recent(&settings.arxiv_categories, &keywords, arxiv_since).await {
            Ok(papers) => {
                for (item, pdf, date) in papers {
                    // arXiv results already match the keywords server-side; this re-check drops loose hits.
                    consider(item, "arXiv".into(), pdf, date, true, &mut report);
                }
                let _ = db.set_value(ARXIV_OK, &now_ms().to_string());
                let _ = db.set_value(ARXIV_FAILS, "0");
                let _ = db.set_value(ARXIV_RETRY_AT, "0");
            }
            Err(e) => {
                let fails = db.get_value(ARXIV_FAILS).ok().flatten().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) + 1;
                let retry_at = now_ms() + arxiv_retry_delay_ms(fails);
                let _ = db.set_value(ARXIV_FAILS, &fails.to_string());
                let _ = db.set_value(ARXIV_RETRY_AT, &retry_at.to_string());
                let when = chrono::DateTime::from_timestamp_millis(retry_at).map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default();
                report.errors.push(format!("arXiv: {e} Lectio will try again at {when}; papers from the missed days will still come."));
            }
        }
    }
    for journal in &settings.journals {
        match sources::fetch_journal(&journal.issn, since).await {
            Ok(mut papers) => {
                sources::fill_abstracts(&mut papers).await;
                for (item, date) in papers {
                    consider(item, journal.name.clone(), String::new(), date, !rate_all_journal_papers, &mut report);
                }
            }
            Err(e) => report.errors.push(format!("{}: {e}", journal.name)),
        }
    }

    // Rank with the AI if there is one, otherwise by how many keywords matched.
    if let (Some((provider, key, model)), false) = (ai.as_ref(), found.is_empty()) {
        let titles = db.recent_titles(40).unwrap_or_default();
        let candidates: Vec<Candidate> = found
            .iter()
            .map(|s| Candidate { id: s.id.clone(), title: s.paper.title.clone(), venue: s.source.clone(), abstract_text: s.paper.abstract_text.clone() })
            .collect();
        let interests = Interests { field: &settings.research_field, keywords: &keywords, library_titles: &titles };
        let (ratings, errors) = ai::rate(*provider, key, model, &interests, &candidates).await;
        if !ratings.is_empty() {
            report.ranked_by = provider.name().to_string();
        }
        report.errors.extend(errors);
        for s in &mut found {
            if let Some(r) = ratings.iter().find(|r| r.id == s.id) {
                s.score = r.relevance;
                s.summary = r.summary.clone();
                s.reason = r.why.clone();
            }
        }
    }
    for s in &mut found {
        if s.summary.is_empty() {
            // Unrated: 5 for one keyword, up to 8 for several, so it clears the default
            // threshold; 0 for an unmatched journal paper whose rating failed.
            s.score = if s.matched_keywords.is_empty() { 0.0 } else { (4.0 + s.matched_keywords.len() as f64).min(8.0) };
        }
    }

    for s in &found {
        match db.insert_suggestion(s) {
            Ok(()) => report.added += 1,
            Err(e) => report.errors.push(e),
        }
    }
    // Only move the window forward if the fetch mostly worked.
    if report.checked > 0 || report.errors.is_empty() {
        let _ = db.set_value("last_digest", &now_ms().to_string());
    }
    let _ = db.prune_suggestions(180);
    report.shown = db.count_new_suggestions(settings.min_relevance).unwrap_or(0);
    report.finished_at = now_ms();
    let _ = db.set_value("last_report", &serde_json::to_string(&report).unwrap_or_default());
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_matching() {
        let kws = vec!["WENO".to_string(), "relativistic hydrodynamics".to_string(), "finite volume".to_string(), "equation of state".to_string()];
        assert_eq!(matched_keywords(&kws, "A WENO-Z scheme"), ["WENO"]);
        assert_eq!(matched_keywords(&kws, "Relativistic ideal hydrodynamics"), ["relativistic hydrodynamics"]);
        assert_eq!(matched_keywords(&kws, "Finite volumes for hydrodynamics, relativistic"), ["finite volume"]);
        assert_eq!(matched_keywords(&kws, "Finite-volume methods with general equations of state"), ["finite volume", "equation of state"]);
        assert!(matched_keywords(&kws, "Wenona and the volumes").is_empty());
        // Words far apart don't count.
        assert!(matched_keywords(&kws, "We map the wave equation to quantum circuits, where the initial state is prepared").is_empty());
        assert!(matched_keywords(&kws, "A finite element method; the difference between the two is small").is_empty());
    }

    #[test]
    fn since_window() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
        assert_eq!(since_date(None, 3, today), NaiveDate::from_ymd_opt(2026, 10, 29).unwrap());
        let yesterday = chrono::NaiveDate::from_ymd_opt(2026, 10, 31).unwrap().and_hms_opt(9, 0, 0).unwrap().and_utc().timestamp_millis();
        assert_eq!(since_date(Some(yesterday), 3, today), NaiveDate::from_ymd_opt(2026, 10, 30).unwrap());
        assert_eq!(since_date(Some(0), 3, today), NaiveDate::from_ymd_opt(2026, 10, 18).unwrap());
    }

    #[test]
    fn arxiv_catches_up_after_failures() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 9).unwrap();
        let day = |d: u32| NaiveDate::from_ymd_opt(2026, 11, d).unwrap().and_hms_opt(9, 0, 0).unwrap().and_utc().timestamp_millis();
        // Journals checked today, arXiv last answered on the 5th: arXiv starts from the 4th.
        assert_eq!(arxiv_since_date(Some(day(5)), Some(day(9)), 3, today), NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        // arXiv never answered: two weeks back.
        assert_eq!(arxiv_since_date(None, Some(day(9)), 3, today), NaiveDate::from_ymd_opt(2026, 10, 26).unwrap());
        // Very first check: the usual lookback.
        assert_eq!(arxiv_since_date(None, None, 3, today), NaiveDate::from_ymd_opt(2026, 11, 6).unwrap());
        assert_eq!([1, 2, 3, 4, 9].map(arxiv_retry_delay_ms), [3_600_000, 7_200_000, 14_400_000, 28_800_000, 28_800_000]);
        assert_eq!(sources::arxiv_backoff(1, Some("30")), std::time::Duration::from_secs(30));
        assert_eq!(sources::arxiv_backoff(2, None), std::time::Duration::from_secs(20));
        assert_eq!(sources::arxiv_backoff(1, Some("9999")), std::time::Duration::from_secs(120));
    }
}

#[cfg(test)]
mod live {
    use super::*;
    use crate::models::Settings;

    /// Hits the real arXiv, Crossref and OpenAlex APIs: `cargo test live -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn digest_against_live_feeds() {
        let db = Db::in_memory();
        let settings = Settings {
            keywords: vec!["WENO".into(), "relativistic hydrodynamics".into(), "finite difference".into(), "equation of state".into(), "hyperbolic conservation laws".into()],
            lookback_days: 14,
            arxiv_categories: vec!["math.NA".into(), "physics.comp-ph".into()],
            journals: vec![crate::models::Journal { name: "Journal of Computational Physics".into(), issn: "0021-9991".into() }],
            ..Default::default()
        };
        db.save_settings(&settings).unwrap();
        let report = run(&db, None).await;
        println!("{report:#?}");
        for s in db.list_suggestions("new").unwrap() {
            println!("[{:>4}] {:<32} {} | kws={:?} | abstract={}", s.score, s.source, s.paper.title, s.matched_keywords, !s.paper.abstract_text.is_empty());
        }
        assert!(report.checked > 0, "nothing fetched");
        // A second run right away must not re-suggest the same papers.
        let again = run(&db, None).await;
        assert_eq!(again.added, 0);
    }
}

#[cfg(test)]
mod live_arxiv {
    use super::*;

    /// The arXiv catch-up query with many keywords: `cargo test live_arxiv -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn arxiv_two_weeks_many_keywords() {
        let kws: Vec<String> = ["Entropy Stablity", "Hyperbolic Conservation Laws", "WENO", "relativistic hydrodynamics", "entropy stable", "constraint preserving", "TVD", "equation of state", "Riemann Invariant"].map(String::from).to_vec();
        let since = Utc::now().date_naive() - Duration::days(14);
        let t = std::time::Instant::now();
        let papers = sources::fetch_arxiv_recent(&["math.NA".into(), "cs.NA".into()], &kws, since).await.expect("arXiv answers");
        let kept: Vec<_> = papers.iter().filter(|(it, _, _)| !matched_keywords(&kws, &format!("{} {}", it.title, it.abstract_text)).is_empty()).collect();
        println!("{} from arXiv, {} kept, {:.1}s", papers.len(), kept.len(), t.elapsed().as_secs_f64());
        for (it, _, d) in kept.iter().take(8) {
            println!("  {d} {}", it.title);
        }
    }
}
