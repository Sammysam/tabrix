//! D86: picks the lookup for common questions with plain rules, before the model is
//! asked. A 1.7B model makes most of its mistakes choosing the tool; the rules are instant and
//! predictable, and anything they don't recognise still goes to the model. Checked against
//! `crates/assistant/eval/questions.json`.

use serde_json::{json, Value};

/// The lookup for `question`, or `None` to let the model decide (explanations, greetings, adding
/// a customer with details, follow-up questions…).
pub fn route(question: &str) -> Option<(String, Value)> {
    // ASCII lower-casing keeps byte positions, so names can be cut from the original text.
    let lower = question.to_ascii_lowercase();
    let q = fix_typos(&squash(&lower));
    let has = |p: &str| q.contains(p);
    let any = |ps: &[&str]| ps.iter().any(|p| q.contains(p));
    let call = |tool: &str, args: Value| Some((tool.to_string(), args));

    // "How do I …": a checked guide, when the topic is known.
    if is_how(&q) {
        // A checked guide when the topic is one of them; otherwise the user guide is searched.
        return Some(match how_topic(&q) {
            Some(t) => ("how_to".to_string(), json!({ "topic": t })),
            None => ("search_guide".to_string(), json!({ "query": question.trim() })),
        });
    }
    // "Add a customer Silva Stores, phone 077…, email …": the card is prepared from the words
    // themselves. Without a name, or for anything else new, the model asks or answers.
    if ADD_STARTS.iter().any(|p| q.starts_with(p)) {
        return new_party(question);
    }
    // The same request worded another way: "in customer add Risahd 0728…", "customer add …",
    // "save Nimal as a new supplier". Questions about customers ("who are our new customers?")
    // are left to the rules below.
    if asks_to_add(&q) {
        if let Some(found) = new_party(question) {
            return Some(found);
        }
    }
    // Tax questions ("can I claim back sales tax?", "how much VAT do I owe?") are not about
    // sales, profit or who owes what: no lookup here answers them, so the model explains them or
    // points to Reports > Tax Return (it never gets a Profit & Loss table for "sales tax").
    if is_about_tax(&q) {
        return None;
    }
    // "What will my profit be next year?": nothing in the books can say; the assistant answers
    // that it can't predict (assistant::chat::asks_for_a_forecast), never with this year's card.
    if assistant::chat::asks_for_a_forecast(&q) {
        return None;
    }
    // "What is accounts receivable?", "explain a credit note": a word to explain, not the company's
    // own figures (those say "my", "our", "we", "I" or a name: "what is OUR receivable?").
    if is_definition(&q) {
        return None;
    }

    // Payments received or made ("how much did Silva pay me", "what did we pay Lanka Hardware").
    if any(&[
        "pay me",
        "paid me",
        "pay us",
        "paid us",
        "payment from",
        "payments from",
        "received from",
        "receive from",
        "payments received",
        "money received",
        "money came in",
    ]) {
        let name = name_between(question, &lower, "did ", " pay").or_else(|| {
            name_after(question, &lower, &["payments from ", "payment from ", "received from ", "receive from "])
        });
        let mut args = json!({ "direction": "received", "period": period(&q) });
        if let Some(n) = name {
            args["name"] = json!(n);
        }
        return Some(("payments".to_string(), args));
    }
    if any(&["did we pay", "did i pay", "paid to", "payment to", "payments to", "payments made", "we paid", "i paid"]) {
        let name = name_after(
            question,
            &lower,
            &["did we pay ", "did i pay ", "paid to ", "payment to ", "payments to ", "we paid ", "i paid "],
        );
        let mut args = json!({ "direction": "made", "period": period(&q) });
        if let Some(n) = name {
            args["name"] = json!(n);
        }
        return Some(("payments".to_string(), args));
    }

    // Sales by customer / by product (before customer lists: "our best customers").
    let ranking = any(&["best", "top ", "biggest", "most ", "largest", "highest"]);
    if has("sales by customer") || (ranking && any(&["customer", "client", "buyer"])) {
        return call("sales_by_customer", json!({ "period": period(&q) }));
    }
    if any(&[
        "sales by product",
        "best seller",
        "best-selling",
        "bestselling",
        "best selling",
        "sell the most",
        "sold the most",
        "what sells",
    ]) || (ranking && any(&["product", "item", "service", "selling", "sold", "seller"]))
    {
        return call("sales_by_product", json!({ "period": period(&q) }));
    }
    // Month by month, comparisons, cash flow (before the general profit rule).
    if any(&[
        "by month",
        "each month",
        "per month",
        "monthly",
        "trend",
        "month by month",
        "last 6 months",
        "last six months",
        "last 12 months",
        "last twelve months",
        "last 3 months",
        "last three months",
    ]) {
        let months = if any(&["12 months", "twelve months", "year by month"]) {
            12
        } else if any(&["3 months", "three months"]) {
            3
        } else {
            6
        };
        return call("monthly_trend", json!({ "months": months }));
    }
    if any(&[
        "compare",
        " vs ",
        "versus",
        "better than",
        "worse than",
        "than last",
        "growth",
        " grow",
        "grew",
        "increase",
        "decrease",
        "went up",
        "went down",
        "change from",
    ]) {
        let p = first_period(&q);
        let p = if p == "this_year" && !has("year") { "this_month" } else { p };
        return call("compare_profit", json!({ "period": p }));
    }
    if any(&["cash flow", "cashflow", "cash come from", "cash go", "money go", "money come from"]) {
        let p = period(&q);
        let p = if p == "this_year" && !has("year") { "this_month".to_string() } else { p };
        return call("cash_flow", json!({ "period": p }));
    }

    if has("invoice")
        && any(&["overdue", "unpaid", "outstanding", "not paid", "late", "open invoice"])
        && !has("does ")
        && !has(" owe")
        && !has("who ")
    {
        let status = if any(&["overdue", "late"]) { "overdue" } else { "unpaid" };
        let mut args = json!({ "kind": "invoice", "status": status });
        if let Some(name) = name_after(question, &lower, &[" from ", " for ", " of "]) {
            args["name"] = json!(name);
        }
        return Some(("find_documents".to_string(), args));
    }
    // What the company owes (checked before "owe" in general: "do we owe X").
    if any(&[
        "we owe",
        "owe our",
        "i owe",
        "owe my",
        "owe to",
        "payable",
        "bills to pay",
        "have to pay",
        "unpaid bill",
        "bills do we",
        "bills we",
    ]) || (has(" owe") && any(&["supplier", "vendor"]))
    {
        return call(
            "vendor_balances",
            name_after(question, &lower, &["do we owe ", "do i owe ", "we owe ", "i owe "])
                .filter(|v| {
                    !["my", "our", "the", "my suppliers", "our suppliers", "suppliers", "vendors"]
                        .contains(&v.to_lowercase().as_str())
                })
                .map_or(json!({}), |v| json!({ "vendor": v })),
        );
    }
    // What customers owe.
    if any(&[
        "owes us",
        "owe us",
        "who owes",
        "owes money",
        "owe money",
        "receivable",
        "overdue invoice",
        "unpaid invoice",
        "outstanding invoice",
    ]) || (has("overdue") && has("invoice"))
        || (has("unpaid") && has("invoice"))
        || (has("does ") && has(" owe"))
    {
        return call(
            "customer_balances",
            name_between(question, &lower, "does ", " owe").map_or(json!({}), |c| json!({ "customer": c })),
        );
    }
    // Invoices / bills by status, name or number (unpaid and overdue ones went to the balances).
    let doc_number = document_number(question);
    if any(&["invoice", "bill"])
        && (doc_number.is_some() || any(&["draft", " paid", "void", "find", "search", " from ", " for ", " to "]))
    {
        let kind = if has("bill") { "bill" } else { "invoice" };
        let status = if has("draft") {
            "draft"
        } else if has("void") {
            "void"
        } else if has("paid") && !has("unpaid") {
            "paid"
        } else {
            "all"
        };
        let mut args = json!({ "kind": kind, "status": status });
        if let Some(n) = doc_number {
            args["number"] = json!(n);
        } else if let Some(name) = name_after(question, &lower, &[" from ", " for ", " to "]) {
            args["name"] = json!(name);
        }
        return Some(("find_documents".to_string(), args));
    }
    // Imported bank lines waiting to be matched (before bank balances: both say "bank").
    if any(&["bank line", "unmatched", "to match", "not matched"]) {
        return call("bank_lines_to_review", json!({}));
    }
    if any(&[
        "in the bank",
        "bank balance",
        "cash balance",
        "how much cash",
        "money do we have",
        "cash on hand",
        "cash in hand",
        "cash do we have",
    ]) {
        return call("bank_balances", json!({}));
    }
    // Lists of customers / vendors.
    let listing = any(&["who are", "who is", "list", "show", "all our", "our "]);
    if listing && has("customer") {
        return call("list_customers", json!({}));
    }
    if listing && any(&["supplier", "vendor"]) {
        return call("list_vendors", json!({}));
    }
    // Profit & Loss for a period.
    if any(&["profit", "loss", "income", "revenue", "sales", "expense", "spend", "spent", "earn", "turnover"]) {
        return call("profit_and_loss", json!({ "period": period(&q) }));
    }
    None
}

/// Lower-case text with single spaces and no punctuation other than '&'.
fn squash(lower: &str) -> String {
    let cleaned: String =
        lower.chars().map(|c| if c.is_alphanumeric() || c == '&' || c == '\'' { c } else { ' ' }).collect();
    format!(" {} ", cleaned.split_whitespace().collect::<Vec<_>>().join(" ")).trim_start().to_string()
}

/// Misspellings people really type.
fn fix_typos(q: &str) -> String {
    let mut s = q.to_string();
    for (wrong, right) in [
        ("cutomer", "customer"),
        ("custmer", "customer"),
        ("cusomer", "customer"),
        ("costomer", "customer"),
        ("coustomer", "customer"),
        ("suplier", "supplier"),
        ("supplyer", "supplier"),
        ("vender", "vendor"),
        ("recievable", "receivable"),
        ("reconsile", "reconcile"),
        ("statment", "statement"),
        ("invoce", "invoice"),
        ("profite", "profit"),
        ("bigest", "biggest"),
        ("bigges ", "biggest "),
        ("hw much", "how much"),
        ("payed", "paid"),
        ("pohna", "phone"),
        ("pohne", "phone"),
        ("phne", "phone"),
        ("fone", "phone"),
    ] {
        s = s.replace(wrong, right);
    }
    s
}

/// A request to explain a word ("what is accounts receivable", "what does reconcile mean").
fn is_definition(q: &str) -> bool {
    let asks = ["what is ", "what are ", "what's ", "whats ", "define ", "explain ", "meaning of "]
        .iter()
        .any(|s| q.starts_with(s))
        || q.contains(" mean");
    let own =
        q.split_whitespace().any(|w| matches!(w, "my" | "our" | "we" | "i" | "us" | "me" | "do" | "much" | "many"));
    asks && !own
}

/// "and last month?", "what about October", "for 2025": a short follow-up that only names a period.
fn is_period_follow_up(q: &str) -> bool {
    let words = q.split_whitespace().count();
    let starts =
        ["and ", "what about ", "how about ", "for ", "in ", "same for ", "now "].iter().any(|s| q.starts_with(s));
    words <= 6 && (starts || words <= 3) && period_on(q, app_core::time::today_local()) != "this_year"
        || words <= 4 && (q.contains("this year") || q.contains("this financial year")) && starts
}

/// A question about tax: VAT, GST, sales tax, withholding, a tax return.
fn is_about_tax(q: &str) -> bool {
    q.split_whitespace().any(|w| matches!(w, "tax" | "taxes" | "vat" | "gst" | "withholding" | "taxed" | "taxable"))
}

fn is_how(q: &str) -> bool {
    let how = q.starts_with("how ")
        || [" how do", "how to ", "how can", "how should", "steps to", "steps for"].iter().any(|p| q.contains(p));
    how && !q.contains("how much") && !q.contains("how many")
}

/// The guide for a how-to question; the most specific words are checked first.
fn how_topic(q: &str) -> Option<&'static str> {
    let has = |p: &str| q.contains(p);
    Some(if has("import") || has("bank statement") || has("upload") {
        "import_bank_statement"
    } else if has("reconcil") {
        "reconcile_bank"
    } else if has("match") {
        "match_bank_lines"
    } else if has("credit note") {
        "credit_note"
    } else if has("statement") {
        "customer_statement"
    } else if has("payroll") || has("salar") || has("payslip") || has("wages") {
        "run_payroll"
    } else if has("lock") || has("close the books") || has("closing") || has("close the month") || has("close last") {
        "lock_period"
    } else if has("backup") || has("back up") {
        "backup"
    } else if has("vat") || has("gst") || has("tax") {
        "tax_codes"
    } else if has("invoice") {
        "create_invoice"
    } else if has("bill") {
        "enter_bill"
    } else if has("expense") {
        "record_expense"
    } else if has("payment") || has(" paid") || has("receive money") {
        "record_payment"
    } else if has("customer") || has("client") {
        "add_customer"
    } else if has("vendor") || has("supplier") {
        "add_vendor"
    } else {
        return None;
    })
}

/// The period mentioned first ("this month better than last month" → this month).
fn first_period(q: &str) -> &'static str {
    const PHRASES: &[(&str, &str)] = &[
        ("this month", "this_month"),
        ("current month", "this_month"),
        ("last month", "last_month"),
        ("previous month", "last_month"),
        ("this quarter", "this_quarter"),
        ("last quarter", "last_quarter"),
        ("this year", "this_year"),
        ("last year", "last_year"),
    ];
    PHRASES.iter().filter_map(|(p, v)| q.find(p).map(|at| (at, *v))).min_by_key(|x| x.0).map_or("this_month", |x| x.1)
}

fn period(q: &str) -> String {
    period_on(q, app_core::time::today_local())
}

/// The period a question names: relative ("last month", "this quarter") or a named month,
/// quarter or year ("October", "Nov 2026", "Q3", "2025") as "2026-10" / "2026-Q3" / "2025".
/// A month or quarter without a year is the latest one that has started.
fn period_on(q: &str, today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let has = |p: &str| q.contains(p);
    let relative = if has("last month") || has("previous month") {
        Some("last_month")
    } else if has("this month") || has("current month") {
        Some("this_month")
    } else if has("last quarter") || has("previous quarter") {
        Some("last_quarter")
    } else if has("this quarter") || has("current quarter") {
        Some("this_quarter")
    } else if has("last year") || has("previous year") || has("last financial year") {
        Some("last_year")
    } else if has("this year") || has("this financial year") {
        Some("this_year")
    } else {
        None
    };
    if let Some(r) = relative {
        return r.to_string();
    }
    let words: Vec<&str> = q.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let year: Option<i32> = words.iter().filter_map(|w| w.parse::<i32>().ok()).find(|y| (2000..=2100).contains(y));
    const MONTHS: [(&str, &str, u32); 12] = [
        ("january", "jan", 1),
        ("february", "feb", 2),
        ("march", "mar", 3),
        ("april", "apr", 4),
        ("may", "may", 5),
        ("june", "jun", 6),
        ("july", "jul", 7),
        ("august", "aug", 8),
        ("september", "sep", 9),
        ("october", "oct", 10),
        ("november", "nov", 11),
        ("december", "dec", 12),
    ];
    let month = words.iter().enumerate().find_map(|(i, w)| {
        MONTHS.iter().find_map(|(full, short, n)| {
            let named = (*w == *full || *w == *short) && *full != "may" || (*w == "sept" && *n == 9);
            // "may" is also a verb: only "in May", "May 2026" and the like.
            let may = *full == "may"
                && *w == "may"
                && (i > 0 && ["in", "for", "of", "during"].contains(&words[i - 1])
                    || words.get(i + 1).is_some_and(|n| n.parse::<i32>().is_ok()));
            (named || may).then_some(*n)
        })
    });
    let quarter = words.iter().find_map(|w| match *w {
        "q1" => Some(1),
        "q2" => Some(2),
        "q3" => Some(3),
        "q4" => Some(4),
        _ => None,
    });
    if let Some(m) = month {
        let y = year.unwrap_or(if m > today.month() { today.year() - 1 } else { today.year() });
        return format!("{y}-{m:02}");
    }
    if let Some(qn) = quarter {
        let started = (qn - 1) * 3 < today.month();
        let y = year.unwrap_or(if started { today.year() } else { today.year() - 1 });
        return format!("{y}-Q{qn}");
    }
    if let Some(y) = year {
        return format!("{y}");
    }
    "this_year".to_string()
}

const ADD_STARTS: &[&str] = &[
    "add ",
    "create ",
    "make ",
    "new ",
    "please add",
    "pls add",
    "plz add",
    "can you add",
    "could you add",
    "set ",
    "pls set",
    "please set",
    "plz set",
];
const ADD_VERBS: &[&str] = &["add", "create", "save", "register", "enter", "new", "set", "put"];
const PARTY_WORDS: &[&str] = &["customer", "client", "supplier", "vendor"];
const QUESTION_STARTS: &[&str] = &[
    "who ", "what ", "which ", "when ", "where ", "why ", "how ", "show ", "list ", "give ", "tell ", "did ", "do ",
    "does ", "are ", "is ", "any ", "find ",
];

/// "in customer add Risahd 0728…": a word for adding and a customer / vendor word anywhere,
/// and not a question.
fn asks_to_add(q: &str) -> bool {
    let words: Vec<&str> = q.split_whitespace().collect();
    let verb = words.iter().any(|w| ADD_VERBS.contains(w));
    let party = words.iter().any(|w| PARTY_WORDS.iter().any(|p| w.trim_end_matches('s') == *p));
    verb && party && !q.contains('?') && !QUESTION_STARTS.iter().any(|s| q.starts_with(s))
}

/// "you add it", "no u add for me", "yes save it": asks again for the add the person described
/// in an earlier message, without repeating the details.
fn is_add_follow_up(q: &str) -> bool {
    let words: Vec<&str> = q.split_whitespace().collect();
    words.len() <= 8
        && words.iter().any(|w| ["add", "save", "create", "do", "yes", "ok"].contains(w))
        && !q.contains('?')
        && !QUESTION_STARTS.iter().any(|s| q.starts_with(s))
}

/// Routes the newest message, using the earlier ones only for a follow-up such as "add it for
/// me" after "in customer add Risahd 0728024454". `user_messages` are the person's messages,
/// oldest first.
pub fn route_conversation(user_messages: &[&str]) -> Option<(String, Value)> {
    let (last, earlier) = user_messages.split_last()?;
    if let Some(found) = route(last) {
        return Some(found);
    }
    let q = fix_typos(&squash(&last.to_ascii_lowercase()));
    if is_period_follow_up(&q) {
        // The latest earlier question that had a lookup taking a period, asked again for the new one.
        if let Some((tool, mut args)) = earlier.iter().rev().take(3).find_map(|m| route(m)) {
            if args.get("period").is_some() {
                args["period"] = json!(period(&q));
                return Some((tool, args));
            }
        }
    }
    if let Some(to_suppliers) = party_follow_up(&q) {
        // The latest earlier question about the other side, asked again for this one.
        if let Some(found) = earlier
            .iter()
            .rev()
            .take(3)
            .find_map(|m| route(m))
            .and_then(|(tool, args)| switch_side(&tool, &args, to_suppliers))
        {
            return Some(found);
        }
    }
    if !is_add_follow_up(&q) {
        return None;
    }
    earlier.iter().rev().take(3).find_map(|m| new_party(m))
}

/// "what about suppliers", "and customers?", "same for vendors": a short follow-up that only
/// names the other side. Some(true) = suppliers / vendors, Some(false) = customers.
fn party_follow_up(q: &str) -> Option<bool> {
    let q = q.trim_end_matches(['?', '.', '!']).trim();
    let words: Vec<&str> = q.split_whitespace().collect();
    let starts =
        ["and ", "what about ", "how about ", "same for ", "now ", "for ", "also "].iter().any(|s| q.starts_with(s));
    if words.len() > 5 || !(starts || words.len() <= 2) {
        return None;
    }
    let has = |stems: &[&str]| words.iter().any(|w| stems.iter().any(|s| w.trim_end_matches('s') == *s));
    match (has(&["supplier", "vendor"]), has(&["customer", "client"])) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// The same lookup for the other side: what customers owe ↔ what we owe suppliers, the customer
/// list ↔ the supplier list, invoices ↔ bills (a name from the first question is dropped).
fn switch_side(tool: &str, args: &Value, to_suppliers: bool) -> Option<(String, Value)> {
    let switched = match (tool, to_suppliers) {
        ("customer_balances", true) => ("vendor_balances", json!({})),
        ("vendor_balances", false) => ("customer_balances", json!({})),
        ("list_customers", true) => ("list_vendors", json!({})),
        ("list_vendors", false) => ("list_customers", json!({})),
        ("find_documents", _) => {
            let kind = if to_suppliers { "bill" } else { "invoice" };
            if args.get("kind").and_then(Value::as_str) == Some(kind) {
                return None;
            }
            let mut a = json!({ "kind": kind });
            a["status"] = args.get("status").cloned().unwrap_or(json!("all"));
            ("find_documents", a)
        }
        _ => return None,
    };
    Some((switched.0.to_string(), switched.1))
}

/// Words around a name that are not part of it ("in customer add Risahd" → "Risahd").
const NOT_PART_OF_NAME: &[&str] = &[
    "add", "create", "make", "new", "save", "register", "enter", "set", "put", "please", "pls", "plz", "pl", "can",
    "could", "you", "u", "for", "me", "us", "a", "an", "in", "into", "to", "as", "my", "our", "named", "called",
    "name", "is", "also", "and", "with", "list", "details", "of", "on", "this", "it", "that", "last", "month", "week",
    "year", "today", "all", "here", "now", "number", "no",
];

/// "Add a customer NAME, phone …, email …, address …" → prepare_new_customer (or _vendor), in
/// any order of words ("in customer add NAME 0728…", "add NAME as a supplier"). The name ends at
/// a comma, a field word, the phone number or the email; every value is copied from the words
/// as typed, never retyped by the model.
fn new_party(original: &str) -> Option<(String, Value)> {
    let lower = fix_typos(&original.to_ascii_lowercase());
    let (kind_at, kind_len, tool) = [
        ("customer", "prepare_new_customer"),
        ("client", "prepare_new_customer"),
        ("supplier", "prepare_new_vendor"),
        ("vendor", "prepare_new_vendor"),
    ]
    .iter()
    .find_map(|(word, tool)| lower.find(word).map(|at| (at, word.len(), *tool)))?;
    // fix_typos may change lengths, so the name is cut from the corrected text and the original
    // case taken back only when the lengths still agree.
    let source = if lower.len() == original.len() { original.to_string() } else { lower.clone() };
    let after = source.get(kind_at + kind_len..)?.trim_start_matches(['s', ':']);
    // The words before and after the customer / vendor word, without it.
    let text = format!("{} {}", source.get(..kind_at)?, after);
    let text_lower = text.to_ascii_lowercase();

    // The phone: the first run of number words with at least 7 digits ("077 123 4567" too).
    let digits = |s: &str| s.chars().filter(char::is_ascii_digit).count();
    let mut phone: Option<(usize, String)> = None;
    let mut run: Option<(usize, String)> = None;
    let mut pos = 0;
    for word in text.split(' ') {
        let start = pos;
        pos += word.len() + 1;
        // Stray punctuation around a number ("0774567896\\", "(077…)") is not part of it.
        let w = word.trim_matches(|c: char| ",.;:\\/\"'".contains(c));
        let numeric = !w.is_empty()
            && w.chars().any(|c| c.is_ascii_digit())
            && w.chars().all(|c| c.is_ascii_digit() || "+-()".contains(c));
        if numeric {
            let r = run.get_or_insert((start, String::new()));
            if !r.1.is_empty() {
                r.1.push(' ');
            }
            r.1.push_str(w);
        } else if !w.is_empty() {
            if let Some(r) = run.take() {
                if digits(&r.1) >= 7 {
                    phone = Some(r);
                    break;
                }
            }
        }
    }
    if phone.is_none() {
        phone = run.filter(|r| digits(&r.1) >= 7);
    }
    let email = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .find(|w| w.contains('@') && w.contains('.'))
        .map(|w| w.trim_end_matches('.').to_string());

    // The name ends at the first comma, field word, phone number or email.
    let mut stop = [",", " phone", " tel", " mobile", " email", " e-mail", " address", " with ", " tax"]
        .iter()
        .filter_map(|w| text_lower.find(w))
        .min()
        .unwrap_or(text.len());
    if let Some((at, _)) = &phone {
        stop = stop.min(*at);
    }
    if let Some(at) = email.as_deref().and_then(|e| text.find(e)) {
        stop = stop.min(at);
    }
    let words: Vec<&str> = text[..stop]
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| ",.:;\"-".contains(c)))
        .filter(|w| !w.is_empty())
        .collect();
    let filler = |w: &str| NOT_PART_OF_NAME.contains(&w.to_ascii_lowercase().as_str());
    let (mut from, mut to) = (0, words.len());
    while from < to && filler(words[from]) {
        from += 1;
    }
    while to > from && filler(words[to - 1]) {
        to -= 1;
    }
    let name = words[from..to].join(" ");
    if name.is_empty() || !name.chars().any(char::is_alphabetic) || name.len() > 100 {
        return None;
    }
    let mut args = json!({ "name": name });
    if let Some(email) = email {
        args["email"] = json!(email);
    }
    if let Some((_, phone)) = phone {
        args["phone"] = json!(phone);
    }
    if let Some(at) = text_lower.find("address") {
        let addr = text[at + "address".len()..].trim_start_matches([' ', ':']);
        let end = [", phone", ", email", ", tax"]
            .iter()
            .filter_map(|w| addr.to_ascii_lowercase().find(w))
            .min()
            .unwrap_or(addr.len());
        let addr = addr[..end].trim().trim_end_matches('.');
        if !addr.is_empty() {
            args["address"] = json!(addr);
        }
    }
    Some((tool.to_string(), args))
}

/// A document number such as INV-9003 or BILL-000002.
fn document_number(original: &str) -> Option<String> {
    original
        .split(|c: char| c.is_whitespace() || c == ',' || c == '?' || c == '.')
        .find(|w| {
            let u = w.to_ascii_uppercase();
            (u.starts_with("INV-") || u.starts_with("BILL-")) && u.chars().any(|c| c.is_ascii_digit())
        })
        .map(str::to_ascii_uppercase)
}

/// Words that are not a name ("do we owe our suppliers", "does it owe anything").
const NOT_A_NAME: &[&str] = &[
    "our",
    "this",
    "last",
    "month",
    "year",
    "week",
    "quarter",
    "a",
    "an",
    "the",
    "them",
    "anything",
    "anyone",
    "suppliers",
    "supplier",
    "vendors",
    "vendor",
    "us",
    "money",
    "it",
    "all",
    "everyone",
    "people",
    "much",
    "now",
    "today",
    "in",
    "total",
];

fn clean_name(raw: &str) -> Option<String> {
    let words: Vec<&str> = raw
        .split(|c: char| !(c.is_alphanumeric() || c == '&' || c == '\'' || c == '.' || c == '-'))
        .filter(|w| !w.is_empty())
        .collect();
    // Drop filler words at either end ("Dialog anything", "the Colombo Packaging").
    let mut start = 0;
    let mut end = words.len();
    while start < end && NOT_A_NAME.contains(&words[start].to_ascii_lowercase().as_str()) {
        start += 1;
    }
    while end > start && NOT_A_NAME.contains(&words[end - 1].to_ascii_lowercase().as_str()) {
        end -= 1;
    }
    let name = words[start..end].join(" ").trim_end_matches('.').to_string();
    (!name.is_empty()).then_some(name)
}

/// The name after one of `markers` ("Do we owe Dialog anything?" → "Dialog").
fn name_after(original: &str, lower: &str, markers: &[&str]) -> Option<String> {
    let (at, marker) = markers.iter().find_map(|m| lower.find(m).map(|i| (i, *m)))?;
    clean_name(original.get(at + marker.len()..)?)
}

/// The name between `from` and `to` ("How much does Lanka Traders owe?" → "Lanka Traders").
fn name_between(original: &str, lower: &str, from: &str, to: &str) -> Option<String> {
    let start = lower.find(from)? + from.len();
    let end = start + lower.get(start..)?.find(to)?;
    clean_name(original.get(start..end)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every question in the shared evaluation set routes as expected: the right lookup and
    /// arguments, or `None` when the model should answer (or extract details) itself.
    #[test]
    fn routes_the_evaluation_questions() {
        let set: Vec<Value> =
            serde_json::from_str(include_str!("../../assistant/eval/questions.json")).expect("questions.json");
        let mut wrong = Vec::new();
        for case in &set {
            let q = case["q"].as_str().expect("q");
            let got = route(q);
            let model_decides = case["tool"].is_null() || case["model_only"] == json!(true);
            let ok = match (&got, model_decides) {
                (None, true) => true,
                (Some((tool, args)), false) => {
                    tool == case["tool"].as_str().unwrap_or_default()
                        && case["args"].as_object().is_none_or(|want| {
                            want.iter().all(|(k, v)| {
                                args.get(k).and_then(Value::as_str).map(str::to_lowercase)
                                    == v.as_str().map(str::to_lowercase)
                            })
                        })
                }
                _ => false,
            };
            if !ok {
                wrong.push(format!("{q:?} -> {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{} of {} routed wrongly:\n{}", wrong.len(), set.len(), wrong.join("\n"));
    }

    #[test]
    fn names_are_cut_from_the_question() {
        assert_eq!(route("Do we owe Dialog anything?").map(|r| r.1), Some(json!({"vendor": "Dialog"})));
        assert_eq!(route("How much does Lanka Traders owe?").map(|r| r.1), Some(json!({"customer": "Lanka Traders"})));
        assert_eq!(route("What do we owe our suppliers?").map(|r| r.1), Some(json!({})));
        assert_eq!(route("And last month?"), None, "a follow-up goes to the model, which has the chat");
    }

    /// D86: named periods, payments, overdue invoice lists, "I owe my suppliers", forecasts,
    /// typos and period follow-ups (from the test agent's run).
    #[test]
    fn periods_payments_and_follow_ups() {
        let d = |y, m, day| chrono::NaiveDate::from_ymd_opt(y, m, day).expect("date");
        let today = d(2026, 12, 1);
        assert_eq!(period_on("what were my sales in october", today), "2026-10");
        assert_eq!(period_on("profit for november 2026", today), "2026-11");
        assert_eq!(period_on("sales in december", today), "2026-12");
        assert_eq!(period_on("sales in december", d(2026, 6, 1)), "2025-12");
        assert_eq!(period_on("profit in q3", today), "2026-Q3");
        assert_eq!(period_on("profit for 2025", today), "2025");
        assert_eq!(period_on("profit last month", today), "last_month");
        assert_eq!(period_on("what may i spend", today), "this_year");
        assert_eq!(period_on("sales in may", today), "2026-05");

        let tool = |q: &str| route(q).map(|r| r.0);
        assert_eq!(route("What do I owe my suppliers?"), Some(("vendor_balances".into(), json!({}))));
        assert_eq!(
            route("hw much did silva pay me"),
            Some(("payments".into(), json!({"direction": "received", "name": "silva", "period": "this_year"})))
        );
        assert_eq!(tool("what did we pay Lanka Hardware last month"), Some("payments".into()));
        assert_eq!(
            route("Which invoices are overdue?"),
            Some(("find_documents".into(), json!({"kind": "invoice", "status": "overdue"})))
        );
        assert_eq!(tool("who is my bigest customer"), Some("sales_by_customer".into()));
        assert_eq!(route("What will my profit be next year?"), None);
        assert_eq!(route("What is accounts receivable?"), None, "a word to explain");
        assert_eq!(route("what does reconcile mean"), None);
        assert_eq!(tool("what is my profit this year"), Some("profit_and_loss".into()));
        assert_eq!(tool("what are my bank balances"), Some("bank_balances".into()));
        assert_eq!(route("forecast my sales"), None);
        assert_eq!(tool("Who owes me money?"), Some("customer_balances".into()));
        // A request to pay is refused before the rules are used.
        assert!(assistant::chat::asks_for_a_change_it_cannot_make("Pay the bill for Lanka Hardware"));

        let follow = route_conversation(&["What was my profit this year?", "and last month?"]);
        assert_eq!(follow, Some(("profit_and_loss".into(), json!({"period": "last_month"}))));
        let follow = route_conversation(&["Who are my top customers?", "what about 2025"]);
        assert_eq!(follow, Some(("sales_by_customer".into(), json!({"period": "2025"}))));
    }

    /// "what about suppliers" after a customer question asks the same about the other side.
    #[test]
    fn a_follow_up_can_switch_to_the_other_side() {
        let r = |m: &[&str]| route_conversation(m);
        assert_eq!(r(&["Who owes me money?", "what about suppliers"]), Some(("vendor_balances".into(), json!({}))));
        assert_eq!(
            r(&["What do I owe my suppliers?", "and customers?"]),
            Some(("customer_balances".into(), json!({})))
        );
        assert_eq!(r(&["list my customers", "same for vendors"]), Some(("list_vendors".into(), json!({}))));
        assert_eq!(
            r(&["show my overdue invoices", "what about suppliers?"]),
            Some(("find_documents".into(), json!({"kind": "bill", "status": "overdue"})))
        );
        // Nothing to switch, or not a follow-up: left to the model.
        assert_eq!(r(&["What was my profit this year?", "what about suppliers"]), None);
        assert_eq!(r(&["Who owes me money?", "tell me about suppliers and customers"]), None);
        assert_eq!(party_follow_up("what about suppliers"), Some(true));
        assert_eq!(party_follow_up("how about our customers?"), Some(false));
        assert_eq!(party_follow_up("which suppliers did we pay most this year"), None);
    }

    /// Tax questions never get a sales or Profit & Loss table ("sales tax" contains "sales"); the
    /// how-to guide and customer cards with a tax number still work.
    #[test]
    fn tax_questions_go_to_the_model() {
        assert_eq!(route("In the US, can I claim back sales tax I paid on purchess"), None);
        assert_eq!(route("how much VAT do I owe this quarter?"), None);
        assert_eq!(route("what about tax"), None);
        assert_eq!(route("What is withholding tax?"), None);
        assert_eq!(route("How do I set up a tax code?"), Some(("how_to".into(), json!({"topic": "tax_codes"}))));
        assert_eq!(
            route("add customer Silva Stores, tax number 123456").map(|r| r.0),
            Some("prepare_new_customer".into())
        );
        assert_eq!(route("What were my sales this year?").map(|r| r.0), Some("profit_and_loss".into()));
    }

    /// The ways people really ask to add a customer or supplier: the card gets the name and
    /// phone exactly as typed (a small model miscopied "risahd 0728024454" as "Rah 080404555").
    #[test]
    fn adding_a_customer_in_other_words() {
        let want = |tool: &str, args: Value| Some((tool.to_string(), args));
        assert_eq!(
            route("in  customer add risahd 0728024454"),
            want("prepare_new_customer", json!({"name": "risahd", "phone": "0728024454"}))
        );
        assert_eq!(
            route("customer add Kamal Perera 077 123 4567"),
            want("prepare_new_customer", json!({"name": "Kamal Perera", "phone": "077 123 4567"}))
        );
        assert_eq!(
            route("add Nimal Silva as a new customer 0712345678"),
            want("prepare_new_customer", json!({"name": "Nimal Silva", "phone": "0712345678"}))
        );
        assert_eq!(
            route("save ABC Traders as supplier, email abc@example.com"),
            want("prepare_new_vendor", json!({"name": "ABC Traders", "email": "abc@example.com"}))
        );
        assert_eq!(
            route("add customer risahd 0728024454"),
            want("prepare_new_customer", json!({"name": "risahd", "phone": "0728024454"})),
            "the phone is not part of the name"
        );
        // Typed in a hurry: "set", a misspelt "customer" and "phone", and a stray backslash.
        assert_eq!(
            route("pls  set  cutomer  risahd  pohna no 0774567896\\"),
            want("prepare_new_customer", json!({"name": "risahd", "phone": "0774567896"}))
        );
        assert_eq!(
            route("set customer Kamal Perera phone 0771234567"),
            want("prepare_new_customer", json!({"name": "Kamal Perera", "phone": "0771234567"}))
        );
        assert_eq!(
            route("new vendor called Lanka Hardware"),
            want("prepare_new_vendor", json!({"name": "Lanka Hardware"}))
        );
        // Questions about customers are not requests to add one.
        assert_ne!(route("who are our new customers?").map(|r| r.0), Some("prepare_new_customer".into()));
        assert_eq!(route("new customers this month"), None);
        assert_eq!(route("pls add cutomer"), None, "no name: the model asks for it");
    }

    #[test]
    fn a_follow_up_adds_what_the_person_described_before() {
        let chat = ["what is a credit note", "in  customer add risahd 0728024454", "no  u  add for me"];
        assert_eq!(
            route_conversation(&chat),
            Some(("prepare_new_customer".into(), json!({"name": "risahd", "phone": "0728024454"})))
        );
        assert_eq!(route_conversation(&["what is a credit note", "thanks"]), None);
        assert_eq!(route_conversation(&["Who owes us money?"]).map(|r| r.0), Some("customer_balances".into()));
    }
}
