//! Citation keys and BibTeX output. The generated entry is stored with each
//! item and written to the auto-exported .bib files.

use crate::models::Item;

const STOP_WORDS: &[&str] = &["a", "an", "the", "on", "of", "in", "for", "and", "to", "with", "towards", "toward"];

/// Lowercase ASCII letters and digits only ("Müller" → "muller").
fn ascii_word(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let folded = match c {
            'à'..='å' | 'À'..='Å' => "a",
            'ç' | 'Ç' | 'č' | 'Č' | 'ć' => "c",
            'è'..='ë' | 'È'..='Ë' | 'ě' => "e",
            'ì'..='ï' | 'Ì'..='Ï' => "i",
            'ñ' | 'Ñ' | 'ń' => "n",
            'ò'..='ö' | 'ø' | 'Ò'..='Ö' | 'Ø' | 'ő' => "o",
            'ù'..='ü' | 'Ù'..='Ü' | 'ű' => "u",
            'ý' | 'ÿ' => "y",
            'š' | 'Š' | 'ś' => "s",
            'ž' | 'Ž' | 'ź' | 'ż' => "z",
            'ł' | 'Ł' => "l",
            'ß' => "ss",
            'æ' => "ae",
            'œ' => "oe",
            _ => "",
        };
        if !folded.is_empty() {
            out.push_str(folded);
        } else if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        }
    }
    out
}

/// "smith2024adaptive", made unique against `taken` by appending a, b, c...
pub fn make_citekey(item: &Item, taken: &dyn Fn(&str) -> bool) -> String {
    let family = item.creators.first().map(|c| ascii_word(&c.family)).unwrap_or_default();
    let word = item
        .title
        .split_whitespace()
        .map(ascii_word)
        .find(|w| !w.is_empty() && !STOP_WORDS.contains(&w.as_str()))
        .unwrap_or_default();
    let base = format!("{}{}{}", if family.is_empty() { "ref" } else { &family }, item.year, word);
    if !taken(&base) {
        return base;
    }
    for suffix in ('a'..='z').map(|c| c.to_string()).chain((2..).map(|n| n.to_string())) {
        let candidate = format!("{base}{suffix}");
        if !taken(&candidate) {
            return candidate;
        }
    }
    unreachable!()
}

/// Escapes characters that are special in BibTeX/LaTeX text.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' | '%' | '$' | '#' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '{' | '}' => {}
            '\n' | '\r' | '\t' => out.push(' '),
            _ => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn to_bibtex(item: &Item) -> String {
    let entry_type = if item.item_type.is_empty() { "misc" } else { &item.item_type };
    let mut fields: Vec<(&str, String)> = Vec::new();
    let mut add = |name: &'static str, value: String| {
        if !value.trim().is_empty() {
            fields.push((name, value));
        }
    };
    let authors = item
        .creators
        .iter()
        .map(|c| if c.given.is_empty() { escape(&c.family) } else { format!("{}, {}", escape(&c.family), escape(&c.given)) })
        .collect::<Vec<_>>()
        .join(" and ");
    add("author", authors);
    // Double braces keep the title's capitalisation in every style.
    add("title", if item.title.is_empty() { String::new() } else { format!("{{{}}}", escape(&item.title)) });
    match entry_type {
        "article" => add("journal", escape(&item.venue)),
        "inproceedings" | "incollection" => add("booktitle", escape(&item.venue)),
        _ => {}
    }
    add("year", item.year.clone());
    add("volume", item.volume.clone());
    add("number", item.issue.clone());
    add("pages", item.pages.replace("--", "-").replace('-', "--"));
    add("publisher", escape(&item.publisher));
    add("doi", item.doi.clone());
    if !item.arxiv_id.is_empty() {
        add("eprint", item.arxiv_id.clone());
        add("archiveprefix", "arXiv".into());
    }
    if item.doi.is_empty() {
        add("url", item.url.clone());
    }

    let width = fields.iter().map(|(n, _)| n.len()).max().unwrap_or(0);
    let body = fields.iter().map(|(n, v)| format!("  {n:width$} = {{{v}}}")).collect::<Vec<_>>().join(",\n");
    if body.is_empty() {
        format!("@{entry_type}{{{}\n}}", item.citekey)
    } else {
        format!("@{entry_type}{{{},\n{body}\n}}", item.citekey)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Creator;

    fn item() -> Item {
        Item {
            item_type: "article".into(),
            title: "The adaptive {WENO} scheme & friends".into(),
            creators: vec![
                Creator { family: "Müller".into(), given: "Anna".into() },
                Creator { family: "Shu".into(), given: "Chi-Wang".into() },
            ],
            year: "2024".into(),
            venue: "Journal of Computational Physics".into(),
            pages: "1-20".into(),
            doi: "10.1016/j.jcp.2024.1".into(),
            ..Default::default()
        }
    }

    #[test]
    fn citekey_skips_stop_words_and_dedupes() {
        assert_eq!(make_citekey(&item(), &|_| false), "muller2024adaptive");
        assert_eq!(make_citekey(&item(), &|k| k == "muller2024adaptive"), "muller2024adaptivea");
    }

    #[test]
    fn bibtex_escapes_and_formats() {
        let mut it = item();
        it.citekey = "muller2024adaptive".into();
        let bib = to_bibtex(&it);
        assert!(bib.starts_with("@article{muller2024adaptive,\n"));
        assert!(bib.contains("author  = {Müller, Anna and Shu, Chi-Wang}"));
        assert!(bib.contains("title   = {{The adaptive WENO scheme \\& friends}}"));
        assert!(bib.contains("pages   = {1--20}"));
        assert!(!bib.contains("url"));
    }
}
