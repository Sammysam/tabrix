//! The Tabrix user guide, built into the app and searched by keywords (BM25), so the
//! assistant can answer any "how do I…" the guide covers from its real text instead of from the
//! model's memory. No extra model, no download; the guide is split into its h2 / h3 sections.

use std::collections::HashMap;
use std::sync::OnceLock;

const GUIDE_HTML: &str = include_str!("../../../docs/user-guide/user-guide.html");

#[derive(Debug, Clone)]
pub struct Section {
    /// "Selling: invoices › Create an invoice"
    pub title: String,
    pub text: String,
    terms: Vec<String>,
    title_terms: Vec<String>,
}

struct Index {
    sections: Vec<Section>,
    /// How many sections contain each term.
    doc_freq: HashMap<String, usize>,
    avg_len: f64,
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| build(GUIDE_HTML))
}

/// The guide's sections (for tests and listing).
pub fn sections() -> &'static [Section] {
    &index().sections
}

/// The best-matching sections for `query`, best first (at most `k`, only real matches).
pub fn search(query: &str, k: usize) -> Vec<&'static Section> {
    let idx = index();
    let q: Vec<String> = terms(query);
    if q.is_empty() || idx.sections.is_empty() {
        return Vec::new();
    }
    let n = idx.sections.len() as f64;
    let (k1, b) = (1.2, 0.75);
    let mut scored: Vec<(f64, &Section)> = idx
        .sections
        .iter()
        .map(|s| {
            let len = s.terms.len() as f64;
            let score: f64 = q
                .iter()
                .map(|t| {
                    let df = *idx.doc_freq.get(t).unwrap_or(&0) as f64;
                    if df == 0.0 {
                        return 0.0;
                    }
                    let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln();
                    let tf = s.terms.iter().filter(|x| *x == t).count() as f64;
                    let body = idf * tf * (k1 + 1.0) / (tf + k1 * (1.0 - b + b * len / idx.avg_len.max(1.0)));
                    // A word in the heading counts for a lot more than one in the text.
                    let title = if s.title_terms.contains(t) { 2.5 * idf } else { 0.0 };
                    body + title
                })
                .sum();
            (score, s)
        })
        .filter(|(score, _)| *score > 1.5)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(k).map(|(_, s)| s).collect()
}

/// The lines of `section` that answer `query` best, in the guide's own order (at most `max`).
/// A line counts by how many of the question's words it has; lines with none are left out.
pub fn relevant_lines(section: &Section, query: &str, max: usize) -> Vec<String> {
    let q = terms(query);
    let lines: Vec<&str> = section.text.lines().filter(|l| l.chars().count() > 3).collect();
    let mut scored: Vec<(usize, usize)> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let t = terms(l);
            (i, q.iter().filter(|w| t.contains(w)).count())
        })
        .filter(|(_, score)| *score > 0)
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut keep: Vec<usize> = scored.into_iter().take(max).map(|(i, _)| i).collect();
    if keep.is_empty() {
        keep = (0..lines.len().min(max)).collect();
    }
    keep.sort_unstable();
    keep.into_iter().map(|i| lines[i].to_string()).collect()
}

const STOP: &[&str] = &[
    "a", "an", "the", "and", "or", "of", "to", "in", "on", "for", "with", "is", "are", "be", "it", "this", "that", "i",
    "do", "does", "how", "can", "what", "my", "our", "we", "you", "your", "me", "at", "by", "from", "as", "if", "then",
    "there", "which", "when", "where", "who", "will", "should", "would", "could", "into", "out", "up", "so", "not",
    "no", "yes", "please", "pls", "want", "need", "use", "using", "get", "set", "make", "way", "about", "any", "all",
];

/// Lower-case words without stop words, with a light stemming ("invoices" → "invoice").
fn terms(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1 && !STOP.contains(w))
        .map(stem)
        .collect()
}

fn stem(w: &str) -> String {
    for suffix in ["ations", "ation", "ings", "ing", "ies", "ed", "es", "s"] {
        if w.len() > suffix.len() + 3 {
            if let Some(base) = w.strip_suffix(suffix) {
                return if suffix == "ies" { format!("{base}y") } else { base.to_string() };
            }
        }
    }
    w.to_string()
}

fn decode(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&rarr;", "→")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&rsaquo;", "›")
}

/// Text of an HTML fragment: tags removed (block ends become line breaks), spaces tidied.
fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut tag = String::new();
    let mut skip = false;
    for c in html.chars() {
        if in_tag {
            if c == '>' {
                in_tag = false;
                let t = tag.trim_start_matches('/').split_whitespace().next().unwrap_or("").to_lowercase();
                if t == "script" || t == "style" || t == "figcaption" {
                    skip = !tag.starts_with('/');
                }
                if ["p", "li", "tr", "br", "div", "h4", "table"].contains(&t.as_str()) {
                    out.push('\n');
                } else if t == "td" || t == "th" {
                    out.push(' ');
                }
                tag.clear();
            } else {
                tag.push(c);
            }
        } else if c == '<' {
            in_tag = true;
        } else if !skip {
            out.push(c);
        }
    }
    decode(&out)
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn build(html: &str) -> Index {
    // Headings h2 / h3 in order, with their positions.
    let mut heads: Vec<(usize, usize, u8, String)> = Vec::new(); // (start, end of heading, level, title)
    let lower = html.to_ascii_lowercase();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<h") {
        let start = at + i;
        let level = lower.as_bytes().get(start + 2).copied().unwrap_or(b'0');
        if level == b'2' || level == b'3' {
            let close = format!("</h{}>", level as char);
            if let (Some(gt), Some(end)) = (lower[start..].find('>'), lower[start..].find(&close)) {
                let title = plain(&html[start + gt + 1..start + end]);
                // Section numbers glued to the words ("5Selling") are dropped.
                let title = title.trim_start_matches(|c: char| c.is_ascii_digit()).trim().to_string();
                heads.push((start, start + end + close.len(), level - b'0', title));
                at = start + end + close.len();
                continue;
            }
        }
        at = start + 2;
    }
    let mut sections = Vec::new();
    let mut parent = String::new();
    for (i, (_, body_start, level, title)) in heads.iter().enumerate() {
        let body_end = heads.get(i + 1).map_or(html.len(), |h| h.0);
        if *level == 2 {
            parent = title.clone();
        }
        if title.eq_ignore_ascii_case("contents") {
            continue;
        }
        let text = plain(&html[*body_start..body_end]);
        if text.chars().count() < 40 {
            continue;
        }
        let full = if *level == 3 && !parent.is_empty() { format!("{parent} › {title}") } else { title.clone() };
        let terms = terms(&format!("{full} {text}"));
        let title_terms = self::terms(&full);
        sections.push(Section { title: full, text, terms, title_terms });
    }
    let mut doc_freq: HashMap<String, usize> = HashMap::new();
    for s in &sections {
        let mut seen: Vec<&String> = s.terms.iter().collect();
        seen.sort();
        seen.dedup();
        for t in seen {
            *doc_freq.entry(t.clone()).or_default() += 1;
        }
    }
    let avg_len = sections.iter().map(|s| s.terms.len()).sum::<usize>() as f64 / sections.len().max(1) as f64;
    Index { sections, doc_freq, avg_len }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_guide_into_sections() {
        let s = sections();
        assert!(s.len() >= 30, "{} sections", s.len());
        assert!(
            s.iter().any(|x| x.title.contains("Create an invoice")),
            "{:?}",
            s.iter().map(|x| &x.title).collect::<Vec<_>>()
        );
        assert!(s.iter().all(|x| !x.text.contains('<')));
    }

    #[test]
    fn picks_the_lines_that_answer() {
        let s = search("How do I turn on two-factor sign-in?", 1);
        let lines = relevant_lines(s[0], "How do I turn on two-factor sign-in?", 4);
        assert!(!lines.is_empty() && lines.len() <= 4);
        assert!(
            lines.iter().any(|l| l.to_lowercase().contains("2fa") || l.to_lowercase().contains("two-factor")),
            "{lines:?}"
        );
    }

    #[test]
    fn finds_the_right_section() {
        let first = |q: &str| search(q, 1).first().map(|s| s.title.clone()).unwrap_or_default();
        assert!(first("How do I turn on two-factor sign-in?").contains("Two-factor"), "{}", first("two-factor"));
        assert!(
            first("revalue a foreign currency bank account at month end").contains("revaluation"),
            "{}",
            first("revalue")
        );
        assert!(first("how do I add a new user").contains("Users"), "{}", first("add user"));
        assert!(search("xyzzy plugh", 2).is_empty());
    }
}
