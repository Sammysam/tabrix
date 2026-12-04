//! A small model sometimes mistypes a figure it copies ("290,00.00" for "290,000.00"). Every
//! amount in an answer is compared with the figures the lookups returned; any that is not one
//! of them, or is not written as a proper amount, is reported so the chat can warn.

use std::collections::HashSet;

/// Runs of digits, commas and dots that start and end with a digit ("1,234.50", "2026").
fn numbers(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b',' || b[i] == b'.') {
                i += 1;
            }
            let mut end = i;
            while end > start && !b[end - 1].is_ascii_digit() {
                end -= 1;
            }
            // Parts of dates (2026-11-01) and document numbers (INV-9001) are not amounts; a minus
            // sign after a space ("-23,000.00") is, and is read as the amount itself.
            let joined = start >= 2 && b[start - 1] == b'-' && b[start - 2].is_ascii_alphanumeric();
            let dashed = joined || (i < b.len() && b[i] == b'-');
            if !dashed {
                out.push(&text[start..end]);
            }
        } else {
            i += 1;
        }
    }
    out
}

/// An amount written with thousands commas and/or decimals, in cents; `None` for plain whole
/// numbers (counts, days, years), which are not checked.
fn amount_cents(s: &str) -> Option<Result<i64, ()>> {
    if !s.contains(',') && !s.contains('.') {
        return None;
    }
    let (whole, frac) = match s.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (s, None),
    };
    let groups: Vec<&str> = whole.split(',').collect();
    let grouped_ok = groups.len() == 1
        || (!groups[0].is_empty() && groups[0].len() <= 3 && groups[1..].iter().all(|g| g.len() == 3));
    let frac_ok = frac.is_none_or(|f| (1..=2).contains(&f.len()) && f.bytes().all(|c| c.is_ascii_digit()));
    if !grouped_ok || !frac_ok {
        return Some(Err(()));
    }
    let units: i64 = groups.concat().parse().map_err(|_| ()).ok()?;
    let cents = match frac {
        Some(f) if f.len() == 1 => f.parse::<i64>().ok()? * 10,
        Some(f) => f.parse::<i64>().ok()?,
        None => 0,
    };
    Some(units.checked_mul(100).and_then(|u| u.checked_add(cents)).ok_or(()))
}

/// `text` with every amount (a number written with thousands commas or decimals) replaced by
/// `with`. Counts, days, years and dates stay.
pub fn mask_amounts(text: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    for n in numbers(text) {
        if amount_cents(n).is_none() {
            continue;
        }
        let Some(at) = rest.find(n) else { continue };
        out.push_str(&rest[..at]);
        // A minus sign directly before the amount goes with it.
        if out.ends_with('-') {
            out.pop();
        }
        out.push_str(with);
        rest = &rest[at + n.len()..];
    }
    out.push_str(rest);
    out
}

/// The amounts in `answer` that are mistyped or not among the `sources` (what the lookups
/// returned). Empty when there were no lookups.
pub fn suspicious(answer: &str, sources: &[String]) -> Vec<String> {
    if sources.is_empty() {
        return Vec::new();
    }
    let known: HashSet<i64> =
        sources.iter().flat_map(|s| numbers(s)).filter_map(amount_cents).filter_map(Result::ok).collect();
    let mut bad = Vec::new();
    for n in numbers(answer) {
        match amount_cents(n) {
            Some(Ok(c)) if known.contains(&c) => {}
            None => {}
            _ => {
                if !bad.iter().any(|b: &String| b == n) {
                    bad.push(n.to_string());
                }
            }
        }
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_mistyped_and_unknown_amounts() {
        let src =
            vec!["Customers owe 290,000.00; 120,000.00 overdue; 2 invoices; due 2026-09-19; 45,000.00".to_string()];
        assert!(
            suspicious("They owe 290,000.00, of which 120,000.00 is overdue (2 invoices, 55 days).", &src).is_empty()
        );
        assert_eq!(suspicious("The total is 290,00.00.", &src), vec!["290,00.00"]);
        assert_eq!(suspicious("About 300,000.00 in all", &src), vec!["300,000.00"]);
        // The same value written a little differently is still the same figure.
        assert!(suspicious("120,000.0 and 45,000 and 45000.00", &src).is_empty());
        // Dates, counts and years are not amounts.
        assert!(suspicious("Due 2026-11-24, in 2026, 3 bills", &src).is_empty());
        assert!(suspicious("Anything at all 1,23.4", &[]).is_empty());
    }

    #[test]
    fn masks_amounts_but_keeps_counts_and_dates() {
        assert_eq!(
            mask_amounts("Lanka owes 200,000.00 on 2 invoices due 2026-09-19; net -23,000.00.", "(T)"),
            "Lanka owes (T) on 2 invoices due 2026-09-19; net (T)."
        );
        // A negative figure in the books matches the same amount written without the sign.
        assert!(suspicious("a loss of 23,000.00", &["net loss -23,000.00".to_string()]).is_empty());
    }

    #[test]
    fn reads_numbers() {
        assert_eq!(numbers("a 1,234.50. b 2026-11-01 c 7"), vec!["1,234.50", "7"]);
        assert_eq!(numbers("INV-9001 x2 LKR5,000"), vec!["2", "5,000"]);
    }
}
