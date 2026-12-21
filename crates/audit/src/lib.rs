//! Activity log (reference `modules/audit`): the action summariser used by the audit
//! interceptor, best-effort recording, and the paginated listing.

use app_core::ids::new_id;
use app_core::time::now_iso;
use app_core::AppResult;
use database::Db;
use serde::Serialize;
use serde_json::Value;
use sqlx::Row;

#[derive(Debug, Clone, Default)]
pub struct NewEntry {
    pub user_id: Option<String>,
    pub username: Option<String>,
    pub action: String,
    pub method: Option<String>,
    pub path: Option<String>,
    pub status_code: Option<u16>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLog {
    pub id: String,
    pub user_id: Option<String>,
    pub username: Option<String>,
    pub action: String,
    pub method: Option<String>,
    pub path: Option<String>,
    pub status_code: Option<i64>,
    pub detail: Option<String>,
    pub created_at: String,
}

/// Records an activity. Like the reference, a failed audit write never fails the request —
/// but unlike the reference it is logged instead of silently swallowed.
pub async fn record(db: &Db, entry: NewEntry) {
    let result = sqlx::query(
        r#"INSERT INTO "audit_logs" ("id","userId","username","action","method","path","statusCode","detail","createdAt")
           VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)"#,
    )
    .bind(new_id())
    .bind(&entry.user_id)
    .bind(&entry.username)
    .bind(&entry.action)
    .bind(&entry.method)
    .bind(&entry.path)
    .bind(entry.status_code.map(i64::from))
    .bind(&entry.detail)
    .bind(now_iso())
    .execute(db.write())
    .await;
    if let Err(e) = result {
        tracing::error!(action = %entry.action, "audit write failed: {e}");
    }
}

#[derive(Debug, Serialize)]
pub struct Paginated<T> {
    pub data: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub limit: i64,
    #[serde(rename = "totalPages")]
    pub total_pages: i64,
}

impl<T> Paginated<T> {
    /// Reference `paginate()`: `totalPages = Math.ceil(total / limit)`.
    pub fn new(data: Vec<T>, total: i64, page: i64, limit: i64) -> Self {
        let total_pages = if limit > 0 { (total + limit - 1) / limit } else { 0 };
        Paginated { data, total, page, limit, total_pages }
    }
}

/// D36: what the Activity Log can be narrowed to. Every field is optional.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub user_id: Option<String>,
    /// Inclusive local dates (`YYYY-MM-DD`), compared with the stored timestamp's local date.
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    /// Text to find in the activity, its details or the user name.
    pub search: Option<String>,
    /// `signin`, `users`, `settings` or `documents`.
    pub kind: Option<String>,
}

const SIGNIN: &str = r#"(lower("action") LIKE '%login%' OR lower("action") LIKE 'logged%' OR lower("action") LIKE '%2fa%' OR lower("action") LIKE '%two-factor%')"#;
const USERS: &str = r#"(lower("action") LIKE '%user%' OR lower("action") LIKE '%role%' OR lower("action") LIKE '%password%' OR lower("action") LIKE '%administrator%')"#;
const SETTINGS: &str = r#"(lower("action") LIKE '%setting%' OR lower("action") LIKE '%tax%' OR lower("action") LIKE '%lock%' OR lower("action") LIKE '%backup%' OR lower("action") LIKE '%restore%')"#;

/// The SQL condition for a kind of activity, on the lower-cased action text.
fn kind_condition(kind: &str) -> Option<String> {
    Some(match kind {
        "signin" => SIGNIN.to_string(),
        "users" => format!("({USERS} AND NOT {SIGNIN})"),
        "settings" => SETTINGS.to_string(),
        "documents" => format!("NOT ({SIGNIN} OR {USERS} OR {SETTINGS})"),
        _ => return None,
    })
}

pub async fn list(db: &Db, page: i64, limit: i64, filter: &Filter) -> AppResult<Paginated<AuditLog>> {
    let offset = (page - 1).saturating_mul(limit);
    let mut binds: Vec<String> = Vec::new();
    let mut conditions: Vec<String> = Vec::new();
    if let Some(u) = &filter.user_id {
        binds.push(u.clone());
        conditions.push(format!(r#""userId" = ?{}"#, binds.len()));
    }
    if let Some(d) = &filter.date_from {
        binds.push(d.clone());
        conditions.push(format!(r#"date("createdAt", 'localtime') >= ?{}"#, binds.len()));
    }
    if let Some(d) = &filter.date_to {
        binds.push(d.clone());
        conditions.push(format!(r#"date("createdAt", 'localtime') <= ?{}"#, binds.len()));
    }
    if let Some(q) = filter.search.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        binds.push(format!("%{}%", q.to_lowercase()));
        let n = binds.len();
        conditions.push(format!(
            r#"(lower("action") LIKE ?{n} OR lower(COALESCE("detail", '')) LIKE ?{n} OR lower(COALESCE("username", '')) LIKE ?{n})"#
        ));
    }
    if let Some(cond) = filter.kind.as_deref().and_then(kind_condition) {
        conditions.push(cond);
    }
    let clause = if conditions.is_empty() { String::new() } else { format!("WHERE {}", conditions.join(" AND ")) };
    let n = binds.len();
    let sql = format!(
        r#"SELECT * FROM "audit_logs" {clause} ORDER BY "createdAt" DESC, rowid DESC LIMIT ?{} OFFSET ?{}"#,
        n + 1,
        n + 2
    );
    let mut q = sqlx::query(sqlx::AssertSqlSafe(&*sql));
    for b in &binds {
        q = q.bind(b);
    }
    let rows = q.bind(limit).bind(offset).fetch_all(db.read()).await?;
    let count_sql = format!(r#"SELECT COUNT(*) FROM "audit_logs" {clause}"#);
    let mut c = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(&*count_sql));
    for b in &binds {
        c = c.bind(b);
    }
    let total = c.fetch_one(db.read()).await?;
    let data = rows
        .iter()
        .map(|r| {
            Ok(AuditLog {
                id: r.try_get("id")?,
                user_id: r.try_get("userId")?,
                username: r.try_get("username")?,
                action: r.try_get("action")?,
                method: r.try_get("method")?,
                path: r.try_get("path")?,
                status_code: r.try_get("statusCode")?,
                detail: r.try_get("detail")?,
                created_at: r.try_get("createdAt")?,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    Ok(Paginated::new(data, total, page, limit))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastSignIn {
    pub user_id: String,
    pub at: String,
}

/// D36: each user's most recent successful sign-in, from the log. D72: creating the first
/// administrator signs that person in too, so it counts.
pub async fn last_sign_ins(db: &Db) -> AppResult<Vec<LastSignIn>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        r#"SELECT "userId", MAX("createdAt") FROM "audit_logs"
           WHERE "userId" IS NOT NULL AND "action" IN ('Logged in', 'Created the first administrator')
           GROUP BY "userId""#,
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows.into_iter().map(|(user_id, at)| LastSignIn { user_id, at }).collect())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditUser {
    pub user_id: String,
    pub username: Option<String>,
}

/// Distinct users in the log, for the filter dropdown (reference `AuditService.users`).
pub async fn users(db: &Db) -> AppResult<Vec<AuditUser>> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        r#"SELECT "userId", MAX("username") AS "username" FROM "audit_logs"
           WHERE "userId" IS NOT NULL GROUP BY "userId" ORDER BY "username" ASC"#,
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows.into_iter().map(|(user_id, username)| AuditUser { user_id, username }).collect())
}

// ─── Summariser: exact port of audit.interceptor.ts ─────────────────────────

fn verb(method: &str) -> &str {
    match method {
        "POST" => "Created",
        "PATCH" | "PUT" => "Updated",
        "DELETE" => "Deleted",
        other => other,
    }
}

fn singular(resource: &str) -> &str {
    match resource {
        "invoices" => "invoice",
        "bills" => "bill",
        "customers" => "customer",
        "vendors" => "vendor",
        "accounts" => "account",
        "expenses" => "expense",
        "payments" => "payment",
        "credit-notes" => "credit note",
        "debit-notes" => "debit note",
        "tax-codes" => "tax code",
        "banking" => "bank account",
        "users" => "user",
        "roles" => "role",
        "ledger" => "ledger entry",
        "employees" => "employee",
        other => other,
    }
}

fn article(noun: &str) -> &'static str {
    match noun.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

/// Human-readable action for a mutating request, word for word as the reference writes it.
pub fn summarize(method: &str, path: &str) -> String {
    let no_prefix = path.strip_prefix('/').unwrap_or(path);
    let no_prefix = no_prefix.strip_prefix("api/").unwrap_or(no_prefix);
    let clean = no_prefix.split('?').next().unwrap_or("").trim_end_matches('/');
    let seg: Vec<&str> = clean.split('/').collect();
    let resource = seg.first().copied().unwrap_or("");
    let last = seg.last().copied().unwrap_or("");
    let at = |i: usize| seg.get(i).copied();
    let noun = singular(resource);

    if resource == "system" {
        return match (at(1), last) {
            (Some("backup"), "run") => "Made a backup".into(),
            (Some("backup"), "password") => "Changed the backup password".into(),
            (Some("backup"), "settings") => "Changed the daily backup settings".into(),
            (Some("restore"), "verify") => "Checked a backup file".into(),
            (Some("restore"), _) if method == "DELETE" => "Cancelled a staged restore".into(),
            (Some("restore"), _) => "Staged a restore from a backup".into(),
            _ => "Changed system settings".into(),
        };
    }
    // D95: several companies on one PC.
    if resource == "users" && last == "existing" {
        return "Added someone from another company".into();
    }
    if resource == "companies" {
        return if last == "open" { "Opened another company" } else { "Added a company" }.into();
    }
    // D59: moving books in from another system.
    if resource == "conversions" {
        return if last == "reverse" { "Reversed a book conversion" } else { "Moved books in from another system" }
            .into();
    }
    // D61: recurring invoices.
    if resource == "recurring-invoices" {
        return match (method, last) {
            (_, "pause") => "Paused a recurring invoice",
            (_, "resume") => "Resumed a recurring invoice",
            ("POST", _) => "Made an invoice recurring",
            ("DELETE", _) => "Stopped a recurring invoice",
            _ => "Changed a recurring invoice",
        }
        .into();
    }
    // D86 / D94: Ask Tabby's settings and model (chats are never logged).
    if resource == "assistant" {
        return match (method, last) {
            (_, "preference") => "Changed the Ask Tabby setting",
            (_, "choose") => "Chose the Ask Tabby model",
            (_, "download") => "Started the Ask Tabby model download",
            (_, "cancel") => "Cancelled the Ask Tabby model download",
            ("DELETE", _) => "Removed the Ask Tabby model",
            _ => "Changed Ask Tabby",
        }
        .into();
    }
    // D60: estimates.
    if resource == "estimates" {
        return match (method, last) {
            (_, "convert") => "Turned an estimate into an invoice",
            (_, "status") => "Changed an estimate's status",
            ("POST", _) => "Created an estimate",
            ("DELETE", _) => "Deleted an estimate",
            _ => "Updated an estimate",
        }
        .into();
    }
    // US pay runs say what was done (the Sri Lankan runs keep the reference's own wording).
    if resource == "payroll" && at(1) == Some("us") && at(2) == Some("runs") {
        match last {
            "post" => return "Posted a US pay run to the ledger".into(),
            "void" => return "Voided a US pay run".into(),
            _ => {}
        }
    }
    // D99: what was done, where the path alone used to read "Created / Updated …".
    match (resource, last) {
        ("accounts", "revalue") => return "Revalued a foreign-currency account".into(),
        (_, "unpost") => return format!("Returned {} {noun} to draft (unposted)", article(noun)),
        (_, "duplicate") => return format!("Copied {} {noun} to a new draft", article(noun)),
        _ => {}
    }
    match last {
        "post" => return format!("Posted {} {noun}", article(noun)),
        "void" => return format!("Voided {} {noun}", article(noun)),
        "reverse" => return format!("Reversed {} {noun}", article(noun)),
        "seed" => return format!("Seeded {resource}"),
        "reset-password" => return "Reset a user's password".into(),
        "reset-2fa" => return "Reset a user's 2FA".into(),
        _ => {}
    }
    if resource == "settings" {
        return "Updated company settings".into();
    }
    if resource == "reconciliations" {
        return match (method, last) {
            (_, "complete") => "Completed a bank reconciliation",
            (_, "undo") => "Undid a bank reconciliation",
            (_, "lines") => "Saved a bank reconciliation in progress",
            ("DELETE", _) => "Discarded a bank reconciliation",
            _ => "Started a bank reconciliation",
        }
        .into();
    }
    // D37: import from file and bank transactions.
    if resource == "imports" {
        return match (method, at(1)) {
            ("POST", _) => "Imported records from a file",
            (_, Some("layouts")) if method == "DELETE" => "Deleted an import layout",
            (_, Some("layouts")) => "Saved an import layout",
            _ => "Undid an import",
        }
        .into();
    }
    if resource == "bank-lines" {
        return match last {
            "match" => "Matched a bank transaction",
            "payment" => "Recorded a payment from a bank transaction",
            "expense" => "Recorded an expense from a bank transaction",
            "transfer" => "Recorded a transfer from a bank transaction",
            "ignore" => "Ignored a bank transaction",
            "restore" => "Restored an ignored bank transaction",
            _ => "Unmatched a bank transaction",
        }
        .into();
    }
    // D41: Claude keys.
    if resource == "api-keys" {
        return match method {
            "POST" => "Created a Claude key",
            "DELETE" => "Revoked a Claude key",
            _ => "Changed a Claude key",
        }
        .into();
    }
    // D39: integrations.
    if resource == "integrations" {
        let service = match at(1).unwrap_or("") {
            "woocommerce" => "WooCommerce",
            "paypal" => "PayPal",
            "stripe" => "Stripe",
            _ => "Shopify",
        };
        return match (method, last) {
            (_, "connect") => format!("Connected {service}"),
            (_, "sync") => format!("Synced with {service}"),
            (_, "clearing-account") => format!("Set up the {service} money account"),
            ("DELETE", _) => format!("Disconnected {service}"),
            _ => format!("Changed the {service} settings"),
        };
    }
    // D38: products & services.
    if resource == "items" {
        return match (method, last) {
            (_, "adjust") => "Adjusted stock",
            ("POST", _) => "Created a product or service",
            ("DELETE", _) => "Deleted a product or service",
            _ => "Updated a product or service",
        }
        .into();
    }
    // D88: saved reports.
    if resource == "saved-reports" {
        return if method == "DELETE" { "Deleted a saved report" } else { "Saved a report" }.into();
    }
    if resource == "books" && last == "lock" {
        return "Changed the books lock date".into();
    }

    // D63: US payroll states and reciprocity.
    if resource == "payroll" && at(1) == Some("us") {
        match (at(2), method) {
            (Some("states"), "DELETE") => return "Removed a US state registration".into(),
            (Some("states"), _) => return "Saved a US state registration".into(),
            (Some("reciprocity"), "DELETE") => return "Removed a state reciprocity agreement".into(),
            (Some("reciprocity"), _) => return "Added a state reciprocity agreement".into(),
            // D83: payroll paid before Tabrix.
            (Some("prior"), "DELETE") => return "Removed payroll from before Tabrix".into(),
            (Some("prior"), "PUT") => return "Changed payroll from before Tabrix".into(),
            (Some("prior"), _) => return "Entered payroll from before Tabrix".into(),
            // US pay runs: what was done, instead of the generic "Created a payroll".
            (Some("runs"), _) => {
                return match (last, method) {
                    ("post", _) => "Posted a US pay run to the ledger",
                    ("pay", _) => "Paid a US pay run",
                    ("remit", _) => "Recorded a US payroll tax payment",
                    ("void", _) => "Voided a US pay run",
                    (_, _) if at(4) == Some("lines") => match method {
                        "POST" => "Added an employee to a US pay run",
                        "DELETE" => "Removed an employee from a US pay run",
                        _ => "Edited an employee's US pay run line",
                    },
                    (_, "POST") => "Created a US pay run",
                    (_, "DELETE") => "Deleted a draft US pay run",
                    _ => "Updated a US pay run",
                }
                .into();
            }
            (Some("settings"), _) => return "Changed the US payroll settings".into(),
            // D85: the yearly notice and the company's confirmations of figures.
            (Some("acknowledgement"), _) => {
                return format!("Accepted the US payroll notice for {}", at(3).unwrap_or("a year"));
            }
            (Some("confirmations"), _) => {
                let what = match at(3) {
                    Some("suta") => "unemployment rate and wage base",
                    _ => "local tax rates",
                };
                return format!(
                    "Confirmed the {} {what} for {} against the company's notice",
                    at(5).unwrap_or(""),
                    at(4).unwrap_or("").to_uppercase()
                );
            }
            _ => {}
        }
    }
    if resource == "payroll" && at(1) == Some("runs") {
        match last {
            "post" => return "Posted a payroll run to the ledger".into(),
            "pay" => return "Paid a payroll run".into(),
            "remit" => return "Recorded a statutory remittance (EPF/ETF/PAYE)".into(),
            "void" => return "Voided a payroll run".into(),
            "slips-filed" => return "Filed salary slips into employees' documents".into(),
            _ => {}
        }
        if at(3) == Some("lines") {
            return match method {
                "POST" => "Added an employee to a payroll run".into(),
                "DELETE" => "Removed an employee from a payroll run".into(),
                _ => "Edited an employee's payroll line".into(),
            };
        }
        if method == "POST" {
            return "Created a payroll run".into();
        }
        if method == "DELETE" {
            return "Deleted a draft payroll run".into();
        }
    }
    if resource == "payroll" && at(1) == Some("rates") {
        return "Updated payroll rates".into();
    }
    if resource == "payroll" && at(1) == Some("company") {
        return "Updated payroll company details".into();
    }
    if resource == "payroll" && at(1) == Some("employees") {
        if at(3) == Some("bank") {
            return "Updated an employee's bank details".into();
        }
        if at(3) == Some("salaries") {
            return match method {
                "POST" => "Added a salary / increment".into(),
                "DELETE" => "Deleted a salary record".into(),
                _ => "Updated a salary record".into(),
            };
        }
    }
    if resource == "employees" && seg.len() >= 3 {
        if at(2) == Some("photo") {
            return if method == "DELETE" {
                "Removed an employee's photo".into()
            } else {
                "Updated an employee's photo".into()
            };
        }
        if at(2) == Some("documents") {
            if last == "replace" {
                return "Uploaded a new version of an employee document".into();
            }
            return match method {
                "POST" => "Uploaded an employee document".into(),
                "DELETE" => "Deleted an employee document".into(),
                _ => "Updated an employee document".into(),
            };
        }
    }
    format!("{} {} {noun}", verb(method), article(noun))
}

/// D99: the action for a request, using the response where the path alone can't tell — an
/// invoice status change says whether it was posted, voided or returned to draft.
pub fn describe(method: &str, path: &str, body: Option<&Value>) -> String {
    let clean = path.split('?').next().unwrap_or("").trim_end_matches('/');
    if clean.starts_with("/api/invoices/") && clean.ends_with("/status") {
        if let Some(status) = body.and_then(|b| b.get("status")).and_then(Value::as_str) {
            return match status {
                "POSTED" => "Posted an invoice",
                "VOID" => "Voided an invoice",
                "DRAFT" => "Returned an invoice to draft (unposted)",
                _ => "Changed an invoice's status",
            }
            .into();
        }
    }
    summarize(method, path)
}

/// D99: the document's number and its amount, e.g. "INV-0007 · $1,200.00": the number as
/// `detail_from` picks it (plus payment, expense, estimate, run and entry numbers), then the
/// total or amount in the company's currency symbol, or the document's own currency code when
/// it is in another currency.
pub fn detail_with_amount(body: &Value, home_symbol: &str, home_currency: &str) -> Option<String> {
    let obj = body.as_object()?;
    let number = ["paymentNumber", "expenseNumber", "estimateNumber", "runNumber", "entryNumber"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string));
    let label = detail_from(body).or(number);
    let amount = ["totalAmount", "amount"].iter().find_map(|k| match obj.get(*k) {
        Some(Value::String(s)) => s.parse::<f64>().ok().map(|_| s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    });
    // A journal entry has no total of its own: its amount is the sum of its debits.
    let amount = amount.or_else(|| entry_total(obj.get("lines")?));
    let amount = amount.and_then(|a| group_thousands(&a)).map(|a| {
        match obj.get("currency").and_then(Value::as_str).filter(|c| !c.is_empty() && *c != home_currency) {
            Some(code) => format!("{code} {a}"),
            None => format!("{home_symbol}{a}"),
        }
    });
    match (label, amount) {
        (Some(l), Some(a)) => Some(format!("{l} · {a}")),
        (Some(l), None) => Some(l),
        (None, Some(a)) => Some(a),
        (None, None) => None,
    }
}

/// The sum of a journal entry's line debits ("100.00" texts), as decimal text; exact cents.
fn entry_total(lines: &Value) -> Option<String> {
    let mut cents: i64 = 0;
    let mut any = false;
    for line in lines.as_array()? {
        let Some(debit) = line.get("debit").and_then(Value::as_str) else { continue };
        let (whole, frac) = debit.split_once('.').unwrap_or((debit, ""));
        let mut frac = frac.to_string();
        frac.truncate(2);
        while frac.len() < 2 {
            frac.push('0');
        }
        let c = whole.parse::<i64>().ok()?.checked_mul(100)?.checked_add(frac.parse::<i64>().ok()?)?;
        cents = cents.checked_add(c)?;
        any = true;
    }
    (any && cents > 0).then(|| format!("{}.{:02}", cents / 100, cents % 100))
}

/// D99: the settings a save changed, in words ("Company name, Region currency symbol"); never
/// their values. At most five are named, then "and N more".
pub fn settings_detail(keys: &[String]) -> String {
    if keys.is_empty() {
        return "No changes".into();
    }
    let words = |key: &str| {
        let mut out = String::new();
        for ch in key.chars() {
            match ch {
                '.' | '_' => out.push(' '),
                c if c.is_ascii_uppercase() => {
                    out.push(' ');
                    out.push(c.to_ascii_lowercase());
                }
                c => out.push(c),
            }
        }
        let mut chars = out.trim().chars();
        chars.next().map(|f| f.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
    };
    let named: Vec<String> = keys.iter().take(5).map(|k| words(k)).collect();
    let mut text = named.join(", ");
    if keys.len() > 5 {
        text.push_str(&format!(" and {} more", keys.len() - 5));
    }
    text
}

/// "1200.5" → "1,200.50"; "-15" → "-15.00". Decimal text only, never through a float.
fn group_thousands(text: &str) -> Option<String> {
    let (neg, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, frac) = digits.split_once('.').unwrap_or((digits, ""));
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut cents = frac.to_string();
    cents.truncate(2);
    while cents.len() < 2 {
        cents.push('0');
    }
    let mut grouped = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    Some(format!("{}{grouped}.{cents}", if neg { "-" } else { "" }))
}

/// `detailFrom(body)`: the first truthy of invoiceNumber, billNumber, title, name, code
/// (plus `noteNumber`, D21, which no reference response carries).
pub fn detail_from(body: &Value) -> Option<String> {
    let obj = body.as_object()?;
    ["invoiceNumber", "billNumber", "noteNumber", "title", "name", "code"].iter().find_map(|k| match obj.get(*k) {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Number(n)) if n.as_f64() != Some(0.0) => Some(n.to_string()),
        Some(Value::Bool(true)) => Some("true".into()),
        _ => None,
    })
}

#[cfg(test)]
mod tests;
