//! D86: the lookups the assistant may ask for. Each one reads the books with the same
//! functions the report screens use, checks the asking person's permission first, and never
//! writes anything. The model gets a short text; the person also gets a table (`Card`).

use crate::state::AppState;
use app_core::money::{request_whole_units, Money};
use app_core::time::today_local;
use app_core::{AppError, AppResult};
use assistant::{Card, ToolFuture, ToolOutput, Tools};
use auth::users::User;
use chrono::{Datelike, Months, NaiveDate};
use serde_json::{json, Value};
use sqlx::Row;
use std::collections::BTreeMap;

/// One JSON function description per line, in the form Qwen was trained on.
pub fn specs() -> String {
    let period = json!({
        "type": "string",
        "enum": ["this_month", "last_month", "this_quarter", "last_quarter", "this_year", "last_year"],
        "description": "this_year / last_year are financial years. Default this_year."
    });
    [
        json!({"type": "function", "function": {
            "name": "customer_balances",
            "description": "Money CUSTOMERS owe US (accounts receivable, unpaid invoices): total, overdue, by customer. Use for: who owes us, how much does <customer> owe, overdue invoices.",
            "parameters": {"type": "object", "properties": {
                "customer": {"type": "string", "description": "Customer name, only when the question names one"}
            }}
        }}),
        json!({"type": "function", "function": {
            "name": "vendor_balances",
            "description": "Money WE owe VENDORS/suppliers (accounts payable, unpaid bills): total, overdue, by vendor. Use for: what do we owe, bills to pay, how much do we owe <vendor>.",
            "parameters": {"type": "object", "properties": {
                "vendor": {"type": "string", "description": "Vendor name, only when the question names one"}
            }}
        }}),
        json!({"type": "function", "function": {
            "name": "profit_and_loss",
            "description": "Income (sales), cost of sales, expenses by account, and net profit for a period.",
            "parameters": {"type": "object", "properties": {"period": period}}
        }}),
        json!({"type": "function", "function": {
            "name": "bank_balances",
            "description": "Today's balance of each bank and cash account.",
            "parameters": {"type": "object", "properties": {}}
        }}),
        json!({"type": "function", "function": {
            "name": "list_customers",
            "description": "The company's customers (names, email, phone). Give search to find by name.",
            "parameters": {"type": "object", "properties": {"search": {"type": "string"}}}
        }}),
        json!({"type": "function", "function": {
            "name": "list_vendors",
            "description": "The company's vendors / suppliers (names, email, phone). Give search to find by name.",
            "parameters": {"type": "object", "properties": {"search": {"type": "string"}}}
        }}),
        json!({"type": "function", "function": {
            "name": "prepare_new_customer",
            "description": "Shows the person a card to add a new customer; it is saved only if they click Add. Use when asked to add or create a customer.",
            "parameters": {"type": "object", "required": ["name"], "properties": {
                "name": {"type": "string"}, "email": {"type": "string"}, "phone": {"type": "string"},
                "address": {"type": "string"}, "taxId": {"type": "string", "description": "Tax / VAT number"}
            }}
        }}),
        json!({"type": "function", "function": {
            "name": "prepare_new_vendor",
            "description": "Shows the person a card to add a new vendor (supplier); it is saved only if they click Add. Use when asked to add or create a vendor or supplier.",
            "parameters": {"type": "object", "required": ["name"], "properties": {
                "name": {"type": "string"}, "email": {"type": "string"}, "phone": {"type": "string"},
                "address": {"type": "string"}, "taxId": {"type": "string", "description": "Tax / VAT number"}
            }}
        }}),
        json!({"type": "function", "function": {
            "name": "sales_by_customer",
            "description": "Sales (posted invoices) by customer for a period, biggest first. Use for: best / top / biggest customers.",
            "parameters": {"type": "object", "properties": {"period": period}}
        }}),
        json!({"type": "function", "function": {
            "name": "sales_by_product",
            "description": "Sales by product or service for a period, biggest first. Use for: best-selling / top products.",
            "parameters": {"type": "object", "properties": {"period": period}}
        }}),
        json!({"type": "function", "function": {
            "name": "monthly_trend",
            "description": "Income, expenses and profit for each of the last months. Use for: by month, monthly, trend.",
            "parameters": {"type": "object", "properties": {"months": {"type": "integer", "description": "2 to 12, default 6"}}}
        }}),
        json!({"type": "function", "function": {
            "name": "find_documents",
            "description": "Find invoices or bills by status, customer / vendor name or number.",
            "parameters": {"type": "object", "properties": {
                "kind": {"type": "string", "enum": ["invoice", "bill"]},
                "status": {"type": "string", "enum": ["all", "draft", "unpaid", "overdue", "paid", "void"]},
                "name": {"type": "string", "description": "Customer or vendor name, only when the question names one"},
                "number": {"type": "string", "description": "Document number, e.g. INV-9003"}
            }}
        }}),
        json!({"type": "function", "function": {
            "name": "cash_flow",
            "description": "Cash at the start and end of a period and where it came from and went (operations, investing, financing).",
            "parameters": {"type": "object", "properties": {"period": period}}
        }}),
        json!({"type": "function", "function": {
            "name": "compare_profit",
            "description": "Income, expenses and profit for a period next to the period before. Use for: compare, better or worse than, growth.",
            "parameters": {"type": "object", "properties": {"period": period}}
        }}),
        json!({"type": "function", "function": {
            "name": "search_guide",
            "description": "Search the Tabrix user guide. Use for how-to and feature questions that how_to has no topic for.",
            "parameters": {"type": "object", "required": ["query"], "properties": {"query": {"type": "string"}}}
        }}),
        json!({"type": "function", "function": {
            "name": "how_to",
            "description": "Step-by-step guide to doing something in Tabrix, with a button to the screen. Use for every 'how do I…' question.",
            "parameters": {"type": "object", "required": ["topic"], "properties": {
                "topic": {"type": "string", "enum": HOW_TO.iter().map(|g| g.topic).collect::<Vec<_>>()}
            }}
        }}),
        json!({"type": "function", "function": {
            "name": "payments",
            "description": "Payments RECEIVED from customers or MADE to vendors in a period, optionally for one name. Use for: how much did <customer> pay us, what did we pay <vendor>, payments this month.",
            "parameters": {"type": "object", "properties": {
                "direction": {"type": "string", "enum": ["received", "made"], "description": "received = from customers (default); made = to vendors"},
                "name": {"type": "string", "description": "Customer or vendor name, only when the question names one"},
                "period": period.clone()
            }}
        }}),
        json!({"type": "function", "function": {
            "name": "bank_lines_to_review",
            "description": "Imported bank statement lines not yet matched, per bank account.",
            "parameters": {"type": "object", "properties": {}}
        }}),
    ]
    .iter()
    .map(Value::to_string)
    .collect::<Vec<_>>()
    .join("\n")
}

/// The lookups, run as `user`.
pub struct BookTools {
    pub state: AppState,
    pub user: User,
    /// The person's messages in this chat, oldest first (to check details the model copies).
    pub asked: Vec<String>,
}

impl Tools for BookTools {
    fn names(&self) -> Vec<String> {
        specs()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|v| v["function"]["name"].as_str().map(str::to_string))
            .collect()
    }

    fn run(&self, name: &str, args: &Value) -> ToolFuture {
        let (state, user, name) = (self.state.clone(), self.user.clone(), name.to_string());
        let args = if name.starts_with("prepare_new_") { as_typed(&self.asked, &name, args) } else { Ok(args.clone()) };
        Box::pin(async move {
            let args = match args {
                Ok(a) => a,
                Err(message) => return ToolOutput::answer(message),
            };
            match run(&state, &user, &name, &args).await {
                Ok(out) => out,
                Err(e) => {
                    tracing::warn!(tool = %name, error = %e, "AI lookup failed");
                    ToolOutput::answer(format!("The lookup failed: {}", e.user_message()))
                }
            }
        })
    }
}

/// Letters and digits only, lower case, words separated by one space.
fn plain(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// A new customer / vendor card must show the details the person typed. A small model can
/// miscopy them ("risahd 0728024454" became "Rah 080404555"), so each value is checked against
/// the person's messages. When one is not there, the details are cut from the words themselves
/// (as the app's rules do); if that is not possible, the person is asked to type them again.
fn as_typed(asked: &[String], tool: &str, args: &Value) -> Result<Value, String> {
    let said = plain(&asked.join(" \n "));
    let said_digits: Vec<String> = asked.iter().map(|m| m.chars().filter(char::is_ascii_digit).collect()).collect();
    let typed = |k: &str, v: &str| match k {
        "phone" => {
            let d: String = v.chars().filter(char::is_ascii_digit).collect();
            !d.is_empty() && said_digits.iter().any(|s| s.contains(&d))
        }
        _ => {
            let p = plain(v);
            !p.is_empty() && format!(" {said} ").contains(&format!(" {p} "))
        }
    };
    let fields = ["name", "email", "phone", "address", "taxId"];
    let all_typed =
        fields.iter().all(|k| args.get(*k).and_then(Value::as_str).is_none_or(|v| v.trim().is_empty() || typed(k, v)));
    if all_typed {
        return Ok(args.clone());
    }
    tracing::info!(tool, "AI card details were not the person's words; taken from the message instead");
    let words: Vec<&str> = asked.iter().map(String::as_str).collect();
    // The newest message that describes a new customer / vendor, cut by the app's rules.
    for i in (0..words.len()).rev() {
        if let Some((t, a)) = crate::assistant_router::route_conversation(&words[..=i]) {
            if t == tool {
                return Ok(a);
            }
        }
    }
    let word = if tool.ends_with("vendor") { "supplier" } else { "customer" };
    Err(format!("I couldn't read the details exactly. Type them like this: Add {word} Silva Stores, phone 0771234567"))
}

async fn run(s: &AppState, user: &User, name: &str, args: &Value) -> AppResult<ToolOutput> {
    let needs = match name {
        "customer_balances" | "vendor_balances" | "profit_and_loss" | "bank_balances" | "sales_by_customer"
        | "sales_by_product" | "monthly_trend" | "cash_flow" | "compare_profit" => "reports",
        "payments" => "payments",
        "find_documents" => {
            if args.get("kind").and_then(Value::as_str).is_some_and(|k| k.starts_with("bill")) {
                "bills"
            } else {
                "invoices"
            }
        }
        "bank_lines_to_review" => "banking",
        "list_customers" | "prepare_new_customer" => "customers",
        "list_vendors" | "prepare_new_vendor" => "vendors",
        "how_to" => return Ok(how_to(args.get("topic").and_then(Value::as_str).unwrap_or_default())),
        "search_guide" => return Ok(search_guide(args.get("query").and_then(Value::as_str).unwrap_or_default())),
        other => {
            return Ok(ToolOutput::message(format!(
                "There is no tool called {other}; do not call it again. Answer from what you know, or tell the \
person which Tabrix screen shows it."
            )))
        }
    };
    if !user.has_permission(needs) {
        return Ok(ToolOutput::answer(format!(
            "You can't see this: it needs the \"{needs}\" permission. Ask an administrator."
        )));
    }
    let mut out = figures(s, user, name, args).await?;
    // A small model mistypes figures it copies, so the exact ones live only in the table: the
    // sentence above it names who and what, without amounts.
    // Even when told not to, a small model copies figures and mistypes them; so it is not given
    // the amounts at all. It names who and what; the table carries every figure exactly.
    if out.card.is_some() && !name.starts_with("prepare_") && name != "how_to" && name != "search_guide" {
        out.for_model = assistant::figures::mask_amounts(&out.for_model, "the amount shown below");
        out.for_model.push_str(
            "
The amounts are left out on purpose: the table under your answer shows them exactly. Write one or two short sentences naming the customers, vendors, accounts or periods that matter most. Do not write any amounts.",
        );
    }
    Ok(out)
}

/// A text argument; "all", "any" and the like mean "not given".
fn arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).map(str::trim).filter(|v| {
        !v.is_empty() && !["all", "any", "*", "everyone", "none", "null"].contains(&v.to_lowercase().as_str())
    })
}

async fn figures(s: &AppState, user: &User, name: &str, args: &Value) -> AppResult<ToolOutput> {
    let text = |k: &str| arg(args, k);
    match name {
        "customer_balances" | "vendor_balances" => {
            let side = if name == "customer_balances" { Side::Receivable } else { Side::Payable };
            // The name may come under either key.
            let filter = text("customer").or(text("vendor")).or(text("name"));
            let (out, found) = aging(s, side, filter).await?;
            if found || filter.is_none() {
                return Ok(out);
            }
            // A small model sometimes picks the wrong side ("how much does <customer> owe" as a
            // vendor): when the name is not there, look on the other side too.
            let other = if side == Side::Receivable { Side::Payable } else { Side::Receivable };
            let (alt, alt_found) = aging(s, other, filter).await?;
            Ok(if alt_found { alt } else { out })
        }
        "profit_and_loss" => profit_and_loss(s, text("period").unwrap_or("this_year")).await,
        "bank_balances" => bank_balances(s).await,
        "sales_by_customer" => sales_by_customer(s, text("period").unwrap_or("this_year")).await,
        "sales_by_product" => sales_by_product(s, text("period").unwrap_or("this_year")).await,
        "monthly_trend" => monthly_trend(s, args.get("months").and_then(Value::as_u64).map_or(6, |m| m as u32)).await,
        "find_documents" => find_documents(s, user, args).await,
        "cash_flow" => cash_flow(s, text("period").unwrap_or("this_month")).await,
        "compare_profit" => compare_profit(s, text("period").unwrap_or("this_month")).await,
        "payments" => payments(s, args).await,
        "list_customers" => list_parties(s, Kind::Customer, text("search").or(text("name"))).await,
        "list_vendors" => list_parties(s, Kind::Vendor, text("search").or(text("name"))).await,
        "prepare_new_customer" => prepare_party(s, Kind::Customer, args).await,
        "prepare_new_vendor" => prepare_party(s, Kind::Vendor, args).await,
        _ => bank_lines(s).await,
    }
}

/// "1,234,567.89" (whole units for currencies without decimals).
pub fn fmt(m: Money) -> String {
    let cents = m.cents();
    let (sign, abs) = if cents < 0 { ("-", cents.unsigned_abs()) } else { ("", cents.unsigned_abs()) };
    let units = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in units.chars().enumerate() {
        if i > 0 && (units.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    if request_whole_units() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}.{:02}", abs % 100)
    }
}

fn add(a: Money, b: Money) -> AppResult<Money> {
    a.checked_add(b).ok_or_else(|| AppError::internal("total overflow"))
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Receivable,
    Payable,
}

#[derive(Default)]
struct Party {
    total: Money,
    overdue: Money,
    count: usize,
    overdue_count: usize,
    most_days_late: i64,
}

/// What customers owe (AR aging) or what the company owes (AP aging), to today.
/// Also says whether a name filter matched anything.
async fn aging(s: &AppState, side: Side, filter: Option<&str>) -> AppResult<(ToolOutput, bool)> {
    let today = today_local();
    let mut c = s.db.read().acquire().await?;
    let report = match side {
        Side::Receivable => reports::ar_aging(&mut c, today).await?,
        Side::Payable => reports::ap_aging(&mut c, today).await?,
    };
    let (who, doc, screen, path) = match side {
        Side::Receivable => ("customer", "invoice", "AR Aging", "/reports/ar-aging"),
        Side::Payable => ("vendor", "bill", "AP Aging", "/reports/ap-aging"),
    };
    // (name, number, due date, amount, days late)
    let mut items: Vec<(String, String, String, Money, i64)> = Vec::new();
    for bucket in ["current", "days1_30", "days31_60", "days61_90", "days90plus"] {
        for it in report[bucket]["items"].as_array().into_iter().flatten() {
            let amount = Money::from_json(&it["amount"]).unwrap_or(Money::ZERO);
            if amount.cents() <= 0 {
                continue;
            }
            let due = it["dueDate"].as_str().or(it["date"].as_str()).unwrap_or_default().to_string();
            let late = NaiveDate::parse_from_str(&due, "%Y-%m-%d").map_or(0, |d| (today - d).num_days().max(0));
            items.push((
                it["name"].as_str().unwrap_or_default().to_string(),
                it["number"].as_str().unwrap_or_default().to_string(),
                due,
                amount,
                late,
            ));
        }
    }
    let link = Some((format!("Open {screen}"), path.to_string()));

    if let Some(f) = filter {
        let needle = f.to_lowercase();
        let mine: Vec<_> = items.iter().filter(|i| i.0.to_lowercase().contains(&needle)).collect();
        if mine.is_empty() {
            let none = format!("No unpaid {doc}s for a {who} whose name contains \"{f}\".");
            return Ok((ToolOutput::answer(none), false));
        }
        let mut total = Money::ZERO;
        let mut lines = Vec::new();
        let mut rows = Vec::new();
        for (name, number, due, amount, late) in &mine {
            total = add(total, *amount)?;
            let state = if *late > 0 { format!("{late} days overdue") } else { "not due yet".to_string() };
            lines.push(format!("{number} ({name}) due {due}: {} ({state})", fmt(*amount)));
            rows.push(vec![number.clone(), name.clone(), due.clone(), fmt(*amount), state]);
        }
        return Ok((
            ToolOutput {
                final_text: Some({
                    let overdue_n = mine.iter().filter(|i| i.4 > 0).count();
                    let late =
                        if overdue_n == 0 { "none is overdue".to_string() } else { format!("{overdue_n} overdue") };
                    match side {
                        Side::Receivable => {
                            format!("{} has {}; {late}.", mine[0].0, count_of(mine.len(), "unpaid invoice"))
                        }
                        Side::Payable => {
                            format!("You have {} from {}; {late}.", count_of(mine.len(), "unpaid bill"), mine[0].0)
                        }
                    }
                }),
                for_model: format!(
                    "Unpaid {doc}s for {who}s matching \"{f}\": {} in total on {} {doc}(s).\n{}",
                    fmt(total),
                    mine.len(),
                    lines.join("\n")
                ),
                card: Some(Card {
                    title: format!("Unpaid {doc}s: {f}"),
                    columns: vec![doc_title(doc), who_title(who), "Due".into(), "Amount".into(), "Status".into()],
                    rows,
                    note: Some(format!("Total {}", fmt(total))),
                    link,
                    action: None,
                }),
            },
            true,
        ));
    }

    if items.is_empty() {
        let text = match side {
            Side::Receivable => "No customer owes anything: there are no unpaid posted invoices.",
            Side::Payable => "The company owes nothing: there are no unpaid posted bills.",
        };
        return Ok((ToolOutput::answer(text), true));
    }
    let mut parties: BTreeMap<String, Party> = BTreeMap::new();
    let (mut total, mut overdue) = (Money::ZERO, Money::ZERO);
    for (name, _, _, amount, late) in &items {
        let p = parties.entry(if name.is_empty() { "(no name)".into() } else { name.clone() }).or_default();
        p.total = add(p.total, *amount)?;
        p.count += 1;
        p.most_days_late = p.most_days_late.max(*late);
        total = add(total, *amount)?;
        if *late > 0 {
            p.overdue = add(p.overdue, *amount)?;
            p.overdue_count += 1;
            overdue = add(overdue, *amount)?;
        }
    }
    let mut ranked: Vec<(String, Party)> = parties.into_iter().collect();
    ranked.sort_by(|a, b| b.1.total.cents().cmp(&a.1.total.cents()).then(a.0.cmp(&b.0)));
    const SHOWN: usize = 10;
    let mut lines = Vec::new();
    let mut rows = Vec::new();
    for (name, p) in ranked.iter().take(SHOWN) {
        // Counts in words as well as amounts: the model sees no amounts (they are in the table).
        let late = if p.overdue_count > 0 {
            format!(
                "{} of them overdue ({} overdue, up to {} days late)",
                p.overdue_count,
                fmt(p.overdue),
                p.most_days_late
            )
        } else {
            "none overdue".into()
        };
        // Say who owes whom, so the model cannot turn it around.
        let who_line = match side {
            Side::Receivable => format!("{name} owes us"),
            Side::Payable => format!("We owe {name}"),
        };
        lines.push(format!("{who_line}: {} unpaid {doc}(s) totalling {}, {late}", p.count, fmt(p.total)));
        rows.push(vec![name.clone(), p.count.to_string(), fmt(p.total), fmt(p.overdue)]);
    }
    if ranked.len() > SHOWN {
        lines.push(format!("…and {} more {who}s", ranked.len() - SHOWN));
    }
    let head = match side {
        Side::Receivable => format!(
            "Customers owe {} in total on {} unpaid invoice(s); {} of it is overdue.",
            fmt(total),
            items.len(),
            fmt(overdue)
        ),
        Side::Payable => format!(
            "The company owes vendors {} in total on {} unpaid bill(s); {} of it is overdue.",
            fmt(total),
            items.len(),
            fmt(overdue)
        ),
    };
    Ok((
        ToolOutput {
            final_text: Some({
                let late_parties = ranked.iter().filter(|(_, p)| p.overdue_count > 0).count();
                let late = match late_parties {
                    0 => "nothing is overdue".to_string(),
                    1 => "1 of them has overdue items".to_string(),
                    n => format!("{n} of them have overdue items"),
                };
                match side {
                    Side::Receivable => format!(
                        "{} owe you money on {}; {late}. {} owes the most.",
                        count_of(ranked.len(), "customer"),
                        count_of(items.len(), "unpaid invoice"),
                        ranked[0].0
                    ),
                    Side::Payable => format!(
                        "You owe {} on {}; {late}. You owe {} the most.",
                        count_of(ranked.len(), "vendor"),
                        count_of(items.len(), "unpaid bill"),
                        ranked[0].0
                    ),
                }
            }),
            for_model: format!("{head}\nBy {who}:\n{}", lines.join("\n")),
            card: Some(Card {
                title: match side {
                    Side::Receivable => "Owed to you".into(),
                    Side::Payable => "You owe".into(),
                },
                columns: vec![who_title(who), format!("{}s", doc_title(doc)), "Owed".into(), "Overdue".into()],
                rows,
                note: Some(format!("Total {}, overdue {}", fmt(total), fmt(overdue))),
                link,
                action: None,
            }),
        },
        true,
    ))
}

fn doc_title(doc: &str) -> String {
    if doc == "invoice" {
        "Invoice".into()
    } else {
        "Bill".into()
    }
}

fn who_title(who: &str) -> String {
    if who == "customer" {
        "Customer".into()
    } else {
        "Vendor".into()
    }
}

/// First and last day of a named period. Financial years start in the `region.fiscalYearStart`
/// month (1 = January), as on the report screens.
pub fn period_dates(period: &str, today: NaiveDate, fiscal_month: u32) -> (NaiveDate, NaiveDate, String) {
    let month_start = |d: NaiveDate| NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap_or(d);
    let back = |d: NaiveDate, m: u32| d.checked_sub_months(Months::new(m)).unwrap_or(d);
    let fwd = |d: NaiveDate, m: u32| d.checked_add_months(Months::new(m)).unwrap_or(d);
    let day_before = |d: NaiveDate| d.pred_opt().unwrap_or(d);
    let this_month = month_start(today);
    let quarter = month_start(back(this_month, (today.month() - 1) % 3));
    let fy_year = if today.month() >= fiscal_month { today.year() } else { today.year() - 1 };
    let fy = NaiveDate::from_ymd_opt(fy_year, fiscal_month, 1).unwrap_or(today);
    if let Some(named) = named_period(period, today) {
        return named;
    }
    match period {
        "this_month" => (this_month, today, "this month".into()),
        "last_month" => (back(this_month, 1), day_before(this_month), "last month".into()),
        "this_quarter" => (quarter, today, "this quarter".into()),
        "last_quarter" => (back(quarter, 3), day_before(quarter), "last quarter".into()),
        "last_year" => (back(fy, 12), day_before(fy), "last financial year".into()),
        _ => (fy, today.min(day_before(fwd(fy, 12))), "this financial year so far".into()),
    }
}

/// D86: "2026-10" (a month), "2026-Q3" (a calendar quarter) or "2025" (a calendar year), as the
/// app's rules read them from "sales in October", "Q3", "profit for 2025". Never beyond today.
fn named_period(period: &str, today: NaiveDate) -> Option<(NaiveDate, NaiveDate, String)> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let p = period.trim();
    let year: i32 = p.get(..4)?.parse().ok()?;
    let end_of = |from: NaiveDate, months: u32| {
        let next = from.checked_add_months(Months::new(months)).unwrap_or(from);
        next.pred_opt().unwrap_or(next).min(today)
    };
    let rest = p.get(4..).unwrap_or("");
    if rest.is_empty() {
        let from = NaiveDate::from_ymd_opt(year, 1, 1)?;
        return Some((from, end_of(from, 12), format!("{year}")));
    }
    if let Some(q) = rest.strip_prefix("-Q").and_then(|q| q.parse::<u32>().ok()).filter(|q| (1..=4).contains(q)) {
        let from = NaiveDate::from_ymd_opt(year, (q - 1) * 3 + 1, 1)?;
        return Some((from, end_of(from, 3), format!("Q{q} {year}")));
    }
    let month: u32 = rest.strip_prefix('-')?.parse().ok().filter(|m| (1..=12).contains(m))?;
    let from = NaiveDate::from_ymd_opt(year, month, 1)?;
    Some((from, end_of(from, 1), format!("{} {year}", MONTHS[(month - 1) as usize])))
}

/// "1 invoice", "3 invoices".
fn count_of(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// The report screen for these dates, so the card's button shows the same figures.
fn report_link(label: &str, path: &str, from: NaiveDate, to: NaiveDate) -> Option<(String, String)> {
    Some((label.into(), format!("{path}?from={from}&to={to}")))
}

async fn profit_and_loss(s: &AppState, period: &str) -> AppResult<ToolOutput> {
    let settings = database::settings::find_all(&s.db).await?;
    let fiscal = settings
        .get("region.fiscalYearStart")
        .and_then(|m| m.trim().parse::<u32>().ok())
        .filter(|m| (1..=12).contains(m))
        .unwrap_or(1);
    let (from, to, label) = period_dates(period, today_local(), fiscal);
    let mut c = s.db.read().acquire().await?;
    let pl = reports::profit_and_loss(&mut c, &from.to_string(), &to.to_string()).await?;
    let mut expenses: Vec<_> = pl.operating_expenses.iter().filter(|l| l.balance.cents() != 0).collect();
    expenses.sort_by_key(|l| std::cmp::Reverse(l.balance.cents()));
    let top: Vec<String> = expenses.iter().take(5).map(|l| format!("{} {}", l.account.name, fmt(l.balance))).collect();
    let word = if pl.net_income.cents() >= 0 { "Net profit" } else { "Net loss" };
    let result = match pl.net_income.cents() {
        0 => "The period broke even (no profit, no loss).",
        c if c > 0 => "The period made a PROFIT.",
        _ => "The period made a LOSS: expenses were more than income.",
    };
    let for_model = format!(
        "{result}\nProfit & Loss for {label} ({from} to {to}): income {}, cost of sales {}, gross profit {}, expenses {}, \
{} {}.\nLargest expenses: {}.",
        fmt(pl.total_revenue),
        fmt(pl.total_cogs),
        fmt(pl.gross_profit),
        fmt(pl.total_operating_expenses),
        word.to_lowercase(),
        fmt(pl.net_income),
        if top.is_empty() { "none".to_string() } else { top.join(", ") }
    );
    let mut rows = vec![
        vec!["Income".to_string(), fmt(pl.total_revenue)],
        vec!["Cost of sales".into(), fmt(pl.total_cogs)],
        vec!["Gross profit".into(), fmt(pl.gross_profit)],
        vec!["Expenses".into(), fmt(pl.total_operating_expenses)],
    ];
    for l in expenses.iter().take(5) {
        rows.push(vec![format!("   {}", l.account.name), fmt(l.balance)]);
    }
    rows.push(vec![word.into(), fmt(pl.net_income)]);
    Ok(ToolOutput {
        final_text: Some(format!(
            "{}: {}.{}",
            capitalise(&label),
            match pl.net_income.cents() {
                0 => "you broke even".to_string(),
                c if c > 0 =>
                    format!("you made a profit of {} on income of {}", fmt(pl.net_income), fmt(pl.total_revenue)),
                _ => format!("you made a loss of {}", fmt(Money::from_cents(-pl.net_income.cents()))),
            },
            expenses.first().map(|l| format!(" The largest expense was {}.", l.account.name)).unwrap_or_default()
        )),
        for_model,
        card: Some(Card {
            title: format!("Profit & Loss, {label}"),
            columns: vec![format!("{from} to {to}"), "Amount".into()],
            rows,
            note: None,
            link: report_link("Open Profit & Loss", "/reports/profit-loss", from, to),
            action: None,
        }),
    })
}

/// Bank and cash accounts are the active asset accounts with codes 10xx, as on the cash flow
/// report.
async fn bank_balances(s: &AppState) -> AppResult<ToolOutput> {
    let today = today_local().to_string();
    let mut c = s.db.read().acquire().await?;
    let sums = ledger::entries::sums_by_account(&mut c, None, Some(&today)).await?;
    let mut rows = Vec::new();
    let mut lines = Vec::new();
    let mut total = Money::ZERO;
    for a in ledger::entries::active_accounts(&mut c).await? {
        if a.account_type != ledger::AccountType::Asset || !a.code.starts_with("10") {
            continue;
        }
        let (d, cr) = sums.get(&a.id).copied().unwrap_or((Money::ZERO, Money::ZERO));
        let balance = ledger::entries::normal_balance(a.account_type, d, cr)?;
        total = add(total, balance)?;
        let name = match &a.currency {
            Some(cur) => format!("{} {} ({cur} account, shown in home currency)", a.code, a.name),
            None => format!("{} {}", a.code, a.name),
        };
        lines.push(format!("{name}: {}", fmt(balance)));
        rows.push(vec![name, fmt(balance)]);
    }
    if rows.is_empty() {
        return Ok(ToolOutput::answer("There are no bank or cash accounts (asset accounts with codes 10xx)."));
    }
    Ok(ToolOutput {
        final_text: Some(if rows.len() == 1 {
            "Here is your bank and cash account today.".to_string()
        } else {
            format!("Here are your {} bank and cash accounts today.", rows.len())
        }),
        for_model: format!("Bank and cash balances today ({today}), total {}:\n{}", fmt(total), lines.join("\n")),
        card: Some(Card {
            title: "Bank and cash today".into(),
            columns: vec!["Account".into(), "Balance".into()],
            rows,
            note: Some(format!("Total {}", fmt(total))),
            link: Some(("Open Balance Sheet".into(), "/reports/balance-sheet".into())),
            action: None,
        }),
    })
}

async fn bank_lines(s: &AppState) -> AppResult<ToolOutput> {
    let rows = sqlx::query(
        r#"SELECT a."code", a."name", COUNT(*) AS "n",
                  COALESCE(SUM(CASE WHEN b."amount" > 0 THEN b."amount" END), 0) AS "moneyIn",
                  COALESCE(SUM(CASE WHEN b."amount" < 0 THEN -b."amount" END), 0) AS "moneyOut",
                  MIN(b."date") AS "oldest"
           FROM "bank_lines" b JOIN "accounts" a ON a."id" = b."accountId"
           WHERE b."status" = 'UNMATCHED'
           GROUP BY a."id" ORDER BY a."code""#,
    )
    .fetch_all(s.db.read())
    .await?;
    if rows.is_empty() {
        return Ok(ToolOutput::answer("Every imported bank line is matched or ignored; nothing is waiting."));
    }
    let mut lines = Vec::new();
    let mut table = Vec::new();
    let mut count = 0i64;
    for r in &rows {
        let (code, name): (String, String) = (r.try_get("code")?, r.try_get("name")?);
        let n: i64 = r.try_get("n")?;
        let (inn, out) = (Money::from_cents(r.try_get("moneyIn")?), Money::from_cents(r.try_get("moneyOut")?));
        let oldest: String = r.try_get("oldest")?;
        count += n;
        lines.push(format!(
            "{code} {name}: {n} line(s), money in {}, money out {}, oldest {oldest}",
            fmt(inn),
            fmt(out)
        ));
        table.push(vec![format!("{code} {name}"), n.to_string(), fmt(inn), fmt(out), oldest]);
    }
    Ok(ToolOutput {
        final_text: Some(format!(
            "{count} bank line(s) are waiting to be matched under Accounting > Bank Transactions."
        )),
        for_model: format!(
            "{count} bank line(s) wait to be matched under Accounting > Bank Transactions:\n{}",
            lines.join("\n")
        ),
        card: Some(Card {
            title: "Bank lines to match".into(),
            columns: vec!["Account".into(), "Lines".into(), "Money in".into(), "Money out".into(), "Oldest".into()],
            rows: table,
            note: None,
            link: Some(("Open Bank Transactions".into(), "/bank-transactions".into())),
            action: None,
        }),
    })
}

/// A how-to guide: checked against the screens, so a small model never has to invent steps.
pub struct Guide {
    pub topic: &'static str,
    pub title: &'static str,
    pub steps: &'static [&'static str],
    /// (button label, screen path)
    pub screen: (&'static str, &'static str),
}

pub const HOW_TO: &[Guide] = &[
    Guide {
        topic: "import_bank_statement",
        title: "Import a bank statement",
        steps: &[
            "Open Accounting > Import from File.",
            "Choose Bank statement and pick your CSV, Excel or PDF file (a protected PDF asks for its password).",
            "Check that the columns are matched: Date, Description, Money in / Money out, and Balance if there is one.",
            "Choose the bank account the statement is for.",
            "Click Preview to check the lines, then Import.",
            "Match each imported line under Accounting > Bank Transactions.",
        ],
        screen: ("Open Import from File", "/import"),
    },
    Guide {
        topic: "match_bank_lines",
        title: "Match imported bank lines",
        steps: &[
            "Open Accounting > Bank Transactions and choose the bank account.",
            "For each line, take the suggested payment or expense, pay an open invoice or bill, record it as an expense, or ignore it.",
            "Nothing is matched until you click; a match can be undone later.",
        ],
        screen: ("Open Bank Transactions", "/bank-transactions"),
    },
    Guide {
        topic: "reconcile_bank",
        title: "Reconcile a bank account",
        steps: &[
            "Open Accounting > Bank Reconciliation and choose the bank account.",
            "Start a reconciliation with the statement date and the closing balance on your bank statement.",
            "Tick every line that appears on the statement.",
            "Complete it when the difference is 0.00.",
        ],
        screen: ("Open Bank Reconciliation", "/reconcile"),
    },
    Guide {
        topic: "create_invoice",
        title: "Create an invoice",
        steps: &[
            "Open Transactions > Invoices and click + New Invoice.",
            "Choose the customer and the date, and add the lines (description, quantity, price, account).",
            "Save it: it is a draft and changes nothing yet.",
            "Post it (the row's ⋯ menu > Post) to record it in the books.",
        ],
        screen: ("Open Invoices", "/invoices"),
    },
    Guide {
        topic: "enter_bill",
        title: "Enter a vendor bill",
        steps: &[
            "Open Transactions > Bills and start a new bill.",
            "Choose the vendor and the date, and add the lines.",
            "Save it as a draft, then post it to record it in the books.",
        ],
        screen: ("Open Bills", "/bills"),
    },
    Guide {
        topic: "record_expense",
        title: "Record an expense",
        steps: &[
            "Open Transactions > Expenses and start a new expense.",
            "Enter the date, description and amount, the expense account and the account it was paid from.",
            "Save and post it.",
        ],
        screen: ("Open Expenses", "/expenses"),
    },
    Guide {
        topic: "record_payment",
        title: "Record a payment",
        steps: &[
            "Open Transactions > Payments and start a new payment.",
            "Choose money received from a customer or paid to a vendor, and the invoice or bill it is for.",
            "Enter the amount, date and the bank or cash account, then save.",
        ],
        screen: ("Open Payments", "/payments"),
    },
    Guide {
        topic: "add_customer",
        title: "Add a customer",
        steps: &[
            "Open Master Data > Customers and click + New Customer.",
            "Enter the name and, if you like, email, phone, address and tax number.",
            "Save. (You can also ask me to prepare one: you then click Add on the card.)",
        ],
        screen: ("Open Customers", "/customers"),
    },
    Guide {
        topic: "add_vendor",
        title: "Add a vendor",
        steps: &[
            "Open Master Data > Vendors and add a new vendor.",
            "Enter the name and, if you like, the contact details and tax number.",
            "Save. (You can also ask me to prepare one: you then click Add on the card.)",
        ],
        screen: ("Open Vendors", "/vendors"),
    },
    Guide {
        topic: "credit_note",
        title: "Give a customer a credit note",
        steps: &[
            "Open Transactions > Credit Notes and start a new credit note.",
            "Choose the posted invoice, the amount (not more than is still owed) and the reason.",
            "Save: it reduces what the customer owes.",
        ],
        screen: ("Open Credit Notes", "/credit-notes"),
    },
    Guide {
        topic: "customer_statement",
        title: "Send a customer statement",
        steps: &[
            "Open Master Data > Customers and open the customer's Statement.",
            "Choose the dates.",
            "Print it, or save it as a PDF to send.",
        ],
        screen: ("Open Customers", "/customers"),
    },
    Guide {
        topic: "run_payroll",
        title: "Run payroll for a month",
        steps: &[
            "Open People > Payroll.",
            "Choose the month and click Start payroll.",
            "Check each employee's line, then post the run, and pay it when the salaries are paid.",
        ],
        screen: ("Open Payroll", "/payroll"),
    },
    Guide {
        topic: "lock_period",
        title: "Lock a closed period",
        steps: &[
            "Open Settings > Closing (administrators only).",
            "Choose the last date to lock and save.",
            "Nothing can then be posted on or before that date; corrections go into the open period.",
        ],
        screen: ("Open Settings > Closing", "/settings?tab=closing"),
    },
    Guide {
        topic: "backup",
        title: "Back up the books",
        steps: &[
            "Open Settings > Backup & restore (administrators, on the main PC).",
            "The first time, set a backup password and keep it safe.",
            "Click Back up now; you can also switch on a daily backup.",
        ],
        screen: ("Open Backup & restore", "/settings?tab=backup"),
    },
    Guide {
        topic: "tax_codes",
        title: "Set up a tax code",
        steps: &[
            "Open Administration > Taxes and add a tax code.",
            "Enter its name and rate, and the accounts for sales tax and purchase tax.",
            "Choose it on invoice and bill lines; Reports > Tax Return adds it up.",
        ],
        screen: ("Open Taxes", "/taxes"),
    },
];

fn how_to(topic: &str) -> ToolOutput {
    let Some(g) = HOW_TO.iter().find(|g| g.topic == topic) else {
        let topics: Vec<&str> = HOW_TO.iter().map(|g| g.topic).collect();
        return ToolOutput::message(format!(
            "There is no guide called \"{topic}\". The guides are: {}. If none fits, answer from the GUIDE.",
            topics.join(", ")
        ));
    };
    let numbered: Vec<String> = g.steps.iter().enumerate().map(|(i, s)| format!("{}. {s}", i + 1)).collect();
    ToolOutput {
        final_text: Some(format!("Here are the steps to {}:", g.title.to_lowercase())),
        for_model: format!(
            "Guide \"{}\" is shown to the person as numbered steps with a button to the screen. Introduce it in one \
sentence; do not repeat the steps.\n{}",
            g.title,
            numbered.join("\n")
        ),
        card: Some(Card {
            title: format!("How to: {}", g.title),
            columns: vec!["".into(), "".into()],
            rows: g.steps.iter().enumerate().map(|(i, s)| vec![format!("{}.", i + 1), (*s).to_string()]).collect(),
            note: None,
            link: Some((g.screen.0.to_string(), g.screen.1.to_string())),
            action: None,
        }),
    }
}

/// The user guide's answer to a how-to question: the most relevant lines of the best section,
/// shown at once in a card (the guide's own words are already right; a small model rewriting
/// them is slow and adds slips). A button opens the screen the lines name.
fn search_guide(query: &str) -> ToolOutput {
    let found = assistant::guide::search(query, 1);
    let Some(section) = found.first() else {
        return ToolOutput::answer(
            "I couldn't find that in the user guide. Try other words, or ask about a screen (for example Invoices, \
Bank Transactions or Payroll).",
        );
    };
    let lines = assistant::guide::relevant_lines(section, query, 6);
    let link = assistant::chat::screen_links(&lines.join(" ")).into_iter().next();
    ToolOutput {
        final_text: Some(format!("From the user guide, “{}”:", section.title)),
        for_model: format!("From the Tabrix user guide, {}:\n{}", section.title, lines.join("\n")),
        card: Some(Card {
            title: section.title.clone(),
            columns: vec!["".into()],
            rows: lines.into_iter().map(|l| vec![l]).collect(),
            note: None,
            link,
            action: None,
        }),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Customer,
    Vendor,
}

impl Kind {
    fn table(self) -> &'static str {
        if self == Kind::Customer {
            "customers"
        } else {
            "vendors"
        }
    }
    fn word(self) -> &'static str {
        if self == Kind::Customer {
            "customer"
        } else {
            "vendor"
        }
    }
    fn title(self) -> &'static str {
        if self == Kind::Customer {
            "Customer"
        } else {
            "Vendor"
        }
    }
}

/// Active customers or vendors, by name (at most 25 shown).
async fn list_parties(s: &AppState, kind: Kind, search: Option<&str>) -> AppResult<ToolOutput> {
    let pattern = format!("%{}%", search.unwrap_or_default().replace(['%', '_'], ""));
    let sql = format!(
        r#"SELECT "name", COALESCE("email", '') AS "email", COALESCE("phone", '') AS "phone" FROM "{}"
           WHERE "isActive" = 1 AND "name" LIKE ?1 ORDER BY "name" COLLATE NOCASE"#,
        kind.table()
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(&pattern).fetch_all(s.db.read()).await?;
    let (word, path) = (kind.word(), format!("/{}", kind.table()));
    if rows.is_empty() {
        return Ok(ToolOutput::answer(match search {
            Some(q) => format!("There is no active {word} whose name contains \"{q}\"."),
            None => format!("There are no {word}s yet. They can be added under Master Data, or ask to add one."),
        }));
    }
    const SHOWN: usize = 25;
    let mut table = Vec::new();
    for r in rows.iter().take(SHOWN) {
        let (name, email, phone): (String, String, String) =
            (r.try_get("name")?, r.try_get("email")?, r.try_get("phone")?);
        table.push(vec![name, email, phone]);
    }
    let names: Vec<&str> = table.iter().map(|r| r[0].as_str()).collect();
    let more = rows.len().saturating_sub(SHOWN);
    Ok(ToolOutput {
        final_text: Some(format!(
            "You have {} active {}(s){}.",
            rows.len(),
            kind.word(),
            search.map(|q| format!(" matching \"{q}\"")).unwrap_or_default()
        )),
        for_model: format!(
            "{} active {word}(s){}: {}{}",
            rows.len(),
            search.map(|q| format!(" matching \"{q}\"")).unwrap_or_default(),
            names.join(", "),
            if more > 0 { format!(" …and {more} more") } else { String::new() }
        ),
        card: Some(Card {
            title: format!("{}s", kind.title()),
            columns: vec!["Name".into(), "Email".into(), "Phone".into()],
            rows: table,
            note: (more > 0).then(|| format!("…and {more} more")),
            link: Some((format!("Open {}s", kind.title()), path)),
            action: None,
        }),
    })
}

/// A card to add a customer or vendor. Nothing is saved here: the fields are checked with the
/// same rules as the app's form, and the card's button sends the normal request when clicked.
async fn prepare_party(s: &AppState, kind: Kind, args: &Value) -> AppResult<ToolOutput> {
    let field = |k: &str| args.get(k).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty());
    let Some(name) = field("name") else {
        return Ok(ToolOutput::message(format!("Ask the person for the new {}'s name.", kind.word())));
    };
    let mut body = serde_json::Map::new();
    body.insert("name".into(), json!(name));
    for k in ["email", "phone", "address", "taxId"] {
        if let Some(v) = field(k) {
            body.insert(k.into(), json!(v));
        }
    }
    if let Err(e) = crate::validate::ops::party(body.clone(), false) {
        return Ok(ToolOutput::answer(format!(
            "These details cannot be saved: {}. Please correct them and ask again.",
            e.user_message()
        )));
    }
    let sql = format!(r#"SELECT COUNT(*) FROM "{}" WHERE lower("name") = lower(?1)"#, kind.table());
    let existing: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).bind(name).fetch_one(s.db.read()).await?;
    let label = |k: &str| match k {
        "taxId" => "Tax number".to_string(),
        other => {
            let mut c = other.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    };
    let rows: Vec<Vec<String>> =
        body.iter().map(|(k, v)| vec![label(k), v.as_str().unwrap_or_default().to_string()]).collect();
    let (word, title, path) = (kind.word(), kind.title(), format!("/{}", kind.table()));
    let warning =
        if existing > 0 { format!(" Note: a {word} called \"{name}\" already exists.") } else { String::new() };
    Ok(ToolOutput {
        final_text: Some(format!(
            "Check the details below and click Add {word} to save {name}.{}",
            if existing > 0 { format!(" Note: a {word} with this name already exists.") } else { String::new() }
        )),
        for_model: format!(
            "A card to add the {word} \"{name}\" is now shown to the person. NOTHING IS SAVED YET: they must check it \
and click \"Add {word}\". Tell them that in one sentence.{warning}"
        ),
        card: Some(Card {
            title: format!("New {word}"),
            columns: vec!["".into(), "".into()],
            rows,
            note: (existing > 0).then(|| format!("A {word} with this name already exists.")),
            link: None,
            action: Some(assistant::Action {
                label: format!("Add {word}"),
                path: path.clone(),
                body: Value::Object(body),
                done: (format!("{title} added. Open {title}s"), path),
            }),
        }),
    })
}

// ─── More lookups (#8): sales by customer / product, monthly trend, documents, cash flow,
// comparing periods. Same rules as the report screens: POSTED / PAID documents by their date,
// home-currency amounts as booked, ledger figures for profit and cash.

async fn fiscal_month(s: &AppState) -> AppResult<u32> {
    Ok(database::settings::find_all(&s.db)
        .await?
        .get("region.fiscalYearStart")
        .and_then(|m| m.trim().parse::<u32>().ok())
        .filter(|m| (1..=12).contains(m))
        .unwrap_or(1))
}

/// Sales by customer: POSTED / PAID invoices dated in the period, at their home-currency totals.
async fn sales_by_customer(s: &AppState, period: &str) -> AppResult<ToolOutput> {
    let (from, to, label) = period_dates(period, today_local(), fiscal_month(s).await?);
    let rows = sqlx::query(
        r#"SELECT COALESCE(NULLIF(c."name", ''), i."billToName", '(no name)') AS "name",
                  COUNT(*) AS "n", SUM(i."baseTotal") AS "total"
           FROM "invoices" i LEFT JOIN "customers" c ON c."id" = i."customerId"
           WHERE i."status" IN ('POSTED','PAID') AND i."date" BETWEEN ?1 AND ?2
           GROUP BY 1 ORDER BY 3 DESC, 1 LIMIT 10"#,
    )
    .bind(from.to_string())
    .bind(to.to_string())
    .fetch_all(s.db.read())
    .await?;
    if rows.is_empty() {
        return Ok(ToolOutput::answer(format!("No posted invoices in {label} ({from} to {to}).")));
    }
    let mut table = Vec::new();
    let mut lines = Vec::new();
    let mut total = Money::ZERO;
    for (i, r) in rows.iter().enumerate() {
        let (name, n, cents): (String, i64, i64) = (r.try_get("name")?, r.try_get("n")?, r.try_get("total")?);
        let m = Money::from_cents(cents);
        total = add(total, m)?;
        lines.push(format!("{}. {name}: {n} invoice(s), {}", i + 1, fmt(m)));
        table.push(vec![name, n.to_string(), fmt(m)]);
    }
    Ok(ToolOutput {
        final_text: Some(format!("{} was your biggest customer {label}.", table[0][0])),
        for_model: format!("Sales by customer for {label} ({from} to {to}), biggest first:\n{}", lines.join("\n")),
        card: Some(Card {
            title: format!("Sales by customer, {label}"),
            columns: vec!["Customer".into(), "Invoices".into(), "Sales".into()],
            rows: table,
            note: Some(format!("Top {} total {}", rows.len(), fmt(total))),
            link: Some(("Open Invoices".into(), "/invoices".into())),
            action: None,
        }),
    })
}

/// Sales by product or service: lines of POSTED / PAID invoices in the period, at home-currency
/// amounts (line amount × the invoice's rate), before tax.
async fn sales_by_product(s: &AppState, period: &str) -> AppResult<ToolOutput> {
    let (from, to, label) = period_dates(period, today_local(), fiscal_month(s).await?);
    let rows = sqlx::query(
        r#"SELECT COALESCE(NULLIF(it."name", ''), NULLIF(l."description", ''), '(no description)') AS "name",
                  SUM(l."quantity") AS "qty",
                  SUM((l."amount" * i."exchangeRate" + 50000000) / 100000000) AS "total"
           FROM "invoice_lines" l
           JOIN "invoices" i ON i."id" = l."invoiceId"
           LEFT JOIN "items" it ON it."id" = l."itemId"
           WHERE i."status" IN ('POSTED','PAID') AND i."date" BETWEEN ?1 AND ?2
           GROUP BY 1 ORDER BY 3 DESC, 1 LIMIT 10"#,
    )
    .bind(from.to_string())
    .bind(to.to_string())
    .fetch_all(s.db.read())
    .await?;
    if rows.is_empty() {
        return Ok(ToolOutput::answer(format!("No posted invoices in {label} ({from} to {to}).")));
    }
    let mut table = Vec::new();
    let mut lines = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let (name, qty, cents): (String, i64, i64) = (r.try_get("name")?, r.try_get("qty")?, r.try_get("total")?);
        let qty_text =
            if qty % 100 == 0 { (qty / 100).to_string() } else { format!("{}.{:02}", qty / 100, (qty % 100).abs()) };
        lines.push(format!("{}. {name}: quantity {qty_text}, {}", i + 1, fmt(Money::from_cents(cents))));
        table.push(vec![name, qty_text, fmt(Money::from_cents(cents))]);
    }
    Ok(ToolOutput {
        final_text: Some(format!("{} sold the most {label}.", table[0][0])),
        for_model: format!(
            "Best-selling products and services for {label} ({from} to {to}), before tax, biggest first:\n{}",
            lines.join("\n")
        ),
        card: Some(Card {
            title: format!("Sales by product, {label}"),
            columns: vec!["Product / service".into(), "Quantity".into(), "Sales".into()],
            rows: table,
            note: Some("Before tax".into()),
            link: Some(("Open Products & Services".into(), "/items".into())),
            action: None,
        }),
    })
}

/// Income, expenses and profit for each of the last `months` months (this month so far last).
async fn monthly_trend(s: &AppState, months: u32) -> AppResult<ToolOutput> {
    let months = months.clamp(2, 12);
    let today = today_local();
    let this_month = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
    let mut c = s.db.read().acquire().await?;
    let mut table = Vec::new();
    let mut lines = Vec::new();
    for back in (0..months).rev() {
        let from = this_month.checked_sub_months(Months::new(back)).unwrap_or(this_month);
        let to = if back == 0 {
            today
        } else {
            from.checked_add_months(Months::new(1)).and_then(|d| d.pred_opt()).unwrap_or(from)
        };
        let pl = reports::profit_and_loss(&mut c, &from.to_string(), &to.to_string()).await?;
        let costs = add(pl.total_cogs, pl.total_operating_expenses)?;
        let month = from.format("%b %Y").to_string();
        let word = if pl.net_income.cents() >= 0 { "profit" } else { "loss" };
        lines.push(format!(
            "{month}: income {}, expenses {}, {word} {}",
            fmt(pl.total_revenue),
            fmt(costs),
            fmt(pl.net_income)
        ));
        table.push(vec![month, fmt(pl.total_revenue), fmt(costs), fmt(pl.net_income)]);
    }
    Ok(ToolOutput {
        final_text: Some(format!("Here are income, expenses and profit for the last {months} months.")),
        for_model: format!("Income, expenses and profit by month (the last month is so far):\n{}", lines.join("\n")),
        card: Some(Card {
            title: format!("By month, last {months} months"),
            columns: vec!["Month".into(), "Income".into(), "Expenses".into(), "Profit".into()],
            rows: table,
            note: Some("Expenses include cost of sales; the last month is so far".into()),
            link: report_link(
                "Open Profit & Loss",
                "/reports/profit-loss",
                this_month.checked_sub_months(Months::new(months - 1)).unwrap_or(this_month),
                today,
            ),
            action: None,
        }),
    })
}

/// Invoices or bills by status, customer / vendor name or number (newest first, at most 15).
/// D86: payments received from customers (AR) or made to vendors (AP) in a period, voided ones
/// left out, optionally for one customer / vendor (named on the payment or on its invoice / bill).
async fn payments(s: &AppState, args: &Value) -> AppResult<ToolOutput> {
    let made = arg(args, "direction").is_some_and(|d| d.starts_with("made") || d.starts_with("paid") || d == "out");
    let period = arg(args, "period").unwrap_or("this_year");
    let name = arg(args, "name").or(arg(args, "customer")).or(arg(args, "vendor")).map(str::to_lowercase);
    let (from, to, label) = period_dates(period, today_local(), fiscal_month(s).await?);
    let rows = sqlx::query(
        r#"SELECT p."paymentNumber" AS "number", p."date",
                  COALESCE(p."baseAmount", p."amount") AS "amount",
                  COALESCE(c."name", ci."name", v."name", vb."name", '') AS "name"
           FROM "payments" p
           LEFT JOIN "customers" c ON c."id" = p."customerId"
           LEFT JOIN "invoices" i ON i."id" = p."invoiceId"
           LEFT JOIN "customers" ci ON ci."id" = i."customerId"
           LEFT JOIN "vendors" v ON v."id" = p."vendorId"
           LEFT JOIN "bills" b ON b."id" = p."billId"
           LEFT JOIN "vendors" vb ON vb."id" = b."vendorId"
           WHERE p."type" = ?1 AND p."status" <> 'VOID' AND p."date" >= ?2 AND p."date" <= ?3
           ORDER BY p."date" DESC, p.rowid DESC"#,
    )
    .bind(if made { "AP" } else { "AR" })
    .bind(from.to_string())
    .bind(to.to_string())
    .fetch_all(s.db.read())
    .await?;
    let mut table = Vec::new();
    let mut total = 0i64;
    let mut count = 0usize;
    let mut who_seen: Option<String> = None;
    for r in rows {
        let (num, date, amount, who): (String, String, i64, String) =
            (r.try_get("number")?, r.try_get("date")?, r.try_get("amount")?, r.try_get("name")?);
        if name.as_ref().is_some_and(|n| !who.to_lowercase().contains(n)) {
            continue;
        }
        count += 1;
        total += amount;
        who_seen.get_or_insert_with(|| who.clone());
        if table.len() < 15 {
            table.push(vec![num, who, date, fmt(Money::from_cents(amount))]);
        }
    }
    let side = if made { "vendor" } else { "customer" };
    let named = name.as_ref().and(who_seen.clone());
    if count == 0 {
        return Ok(ToolOutput::answer(match (&name, made) {
            (Some(n), false) => format!("No payments received from a customer named \"{n}\" {label}."),
            (Some(n), true) => format!("No payments made to a vendor named \"{n}\" {label}."),
            (None, false) => format!("No payments were received from customers {label}."),
            (None, true) => format!("No payments were made to vendors {label}."),
        }));
    }
    let sum = fmt(Money::from_cents(total));
    let sentence = match (named, made) {
        (Some(w), false) => format!("{w} paid you {sum} in {} {label}.", count_of(count, "payment")),
        (Some(w), true) => format!("You paid {w} {sum} in {} {label}.", count_of(count, "payment")),
        (None, false) => format!("Customers paid you {sum} in {} {label}.", count_of(count, "payment")),
        (None, true) => format!("You paid vendors {sum} in {} {label}.", count_of(count, "payment")),
    };
    Ok(ToolOutput {
        final_text: Some(sentence.clone()),
        for_model: format!(
            "{sentence} ({from} to {to}).\n{}",
            table.iter().map(|r| format!("{} {} {}: {}", r[0], r[1], r[2], r[3])).collect::<Vec<_>>().join("\n")
        ),
        card: Some(Card {
            title: format!("Payments {}, {label}", if made { "made" } else { "received" }),
            columns: vec!["#".into(), who_title(side), "Date".into(), "Amount".into()],
            rows: table,
            note: Some(format!(
                "Total {sum}{}",
                if count > 15 { format!(" ({count} payments; the newest 15 are shown)") } else { String::new() }
            )),
            link: Some(("Open Payments".into(), "/payments".into())),
            action: None,
        }),
    })
}

async fn find_documents(s: &AppState, user: &User, args: &Value) -> AppResult<ToolOutput> {
    let bills = args.get("kind").and_then(Value::as_str).is_some_and(|k| k.starts_with("bill"));
    let status = arg(args, "status").unwrap_or("all").to_lowercase();
    let name = arg(args, "name").or(arg(args, "customer")).or(arg(args, "vendor")).map(str::to_lowercase);
    let number = arg(args, "number").map(str::to_lowercase);
    let sql = if bills {
        r#"SELECT b."billNumber" AS "number", COALESCE(v."name", '') AS "name", b."date", b."dueDate", b."status",
                  b."baseTotal" AS "total", b."baseTotal" - b."baseAmountPaid" - b."baseAmountCredited" AS "open"
           FROM "bills" b LEFT JOIN "vendors" v ON v."id" = b."vendorId" ORDER BY b."date" DESC, b.rowid DESC"#
    } else {
        r#"SELECT i."invoiceNumber" AS "number", COALESCE(NULLIF(c."name", ''), i."billToName", '') AS "name", i."date",
                  i."dueDate", i."status", i."baseTotal" AS "total",
                  i."baseTotal" - i."baseAmountPaid" - i."baseAmountCredited" AS "open"
           FROM "invoices" i LEFT JOIN "customers" c ON c."id" = i."customerId"
           WHERE ?1 OR i."createdById" = ?2 ORDER BY i."date" DESC, i.rowid DESC"#
    };
    // Invoices follow the same visibility as the Invoices screen: only Admin / `invoices:all`
    // see other people's (bills have no such scope).
    let sees_all = user.is_admin() || user.role.as_ref().is_some_and(|r| r.grants("invoices:all"));
    let query = if bills { sqlx::query(sql) } else { sqlx::query(sql).bind(sees_all).bind(&user.id) };
    let today = today_local().to_string();
    let doc = if bills { "bill" } else { "invoice" };
    let mut table = Vec::new();
    let mut lines = Vec::new();
    let mut matched = 0usize;
    for r in query.fetch_all(s.db.read()).await? {
        let (num, who, date, due, st): (String, String, String, Option<String>, String) =
            (r.try_get("number")?, r.try_get("name")?, r.try_get("date")?, r.try_get("dueDate")?, r.try_get("status")?);
        let (total, open) = (Money::from_cents(r.try_get("total")?), Money::from_cents(r.try_get("open")?));
        let posted = st == "POSTED";
        let overdue = posted && open.cents() > 0 && due.as_deref().unwrap_or(&date) < today.as_str();
        let keep_status = match status.as_str() {
            "draft" | "drafts" => st == "DRAFT",
            "unpaid" | "open" | "outstanding" => posted && open.cents() > 0,
            "overdue" | "late" => overdue,
            "paid" => st == "PAID",
            "void" | "voided" => st == "VOID",
            _ => true,
        };
        let keep_name = name.as_ref().is_none_or(|n| who.to_lowercase().contains(n));
        let keep_number = number.as_ref().is_none_or(|n| num.to_lowercase().contains(n));
        if !(keep_status && keep_name && keep_number) {
            continue;
        }
        matched += 1;
        if table.len() < 15 {
            let state = if overdue { "OVERDUE".to_string() } else { st.clone() };
            lines.push(format!("{num} {who} dated {date}: {state}, total {}, still owed {}", fmt(total), fmt(open)));
            table.push(vec![num, who, date, state, fmt(total)]);
        }
    }
    if matched == 0 {
        return Ok(ToolOutput::answer(format!("No {doc}s match (status {status}).")));
    }
    let path = if bills { "/bills" } else { "/invoices" };
    Ok(ToolOutput {
        final_text: Some(format!(
            "{} found{}.",
            count_of(matched, doc),
            if matched > 15 { "; the newest 15 are shown" } else { "" }
        )),
        for_model: format!(
            "{matched} {doc}(s) found (status {status}), newest first{}:\n{}",
            if matched > 15 { ", first 15 listed" } else { "" },
            lines.join("\n")
        ),
        card: Some(Card {
            title: format!("{}s ({status})", if bills { "Bill" } else { "Invoice" }),
            columns: vec![
                "#".into(),
                if bills { "Vendor".into() } else { "Customer".into() },
                "Date".into(),
                "Status".into(),
                "Total".into(),
            ],
            rows: table,
            note: (matched > 15).then(|| format!("{matched} found; the newest 15 are shown")),
            link: Some((format!("Open {}s", if bills { "Bills" } else { "Invoices" }), path.into())),
            action: None,
        }),
    })
}

/// Cash flow (direct method from the ledger) for a period, as on Reports > Cash Flow.
async fn cash_flow(s: &AppState, period: &str) -> AppResult<ToolOutput> {
    let (from, to, label) = period_dates(period, today_local(), fiscal_month(s).await?);
    let mut c = s.db.read().acquire().await?;
    let ids = reports::cash_flow::default_cash_accounts(&mut c).await?;
    let v = reports::cash_flow::cash_flow(&mut c, &from.to_string(), &to.to_string(), &ids).await?;
    let money = |x: &Value| Money::from_json(x).unwrap_or(Money::ZERO);
    let rows = vec![
        vec!["Cash at the start".to_string(), fmt(money(&v["openingCash"]))],
        vec!["From operations".into(), fmt(money(&v["operating"]["total"]))],
        vec!["From investing".into(), fmt(money(&v["investing"]["total"]))],
        vec!["From financing".into(), fmt(money(&v["financing"]["total"]))],
        vec!["Net change".into(), fmt(money(&v["netChange"]))],
        vec!["Cash at the end".into(), fmt(money(&v["closingCash"]))],
    ];
    let direction = match money(&v["netChange"]).cents() {
        0 => "Cash stayed the same.",
        c if c > 0 => "Cash went UP over the period.",
        _ => "Cash went DOWN over the period.",
    };
    let for_model = format!(
        "{direction}\nCash flow for {label} ({from} to {to}): {}",
        rows.iter().map(|r| format!("{} {}", r[0], r[1])).collect::<Vec<_>>().join(", ")
    );
    Ok(ToolOutput {
        final_text: Some(format!("{} ({label})", direction.trim_end_matches('.'))),
        for_model,
        card: Some(Card {
            title: format!("Cash flow, {label}"),
            columns: vec![format!("{from} to {to}"), "Amount".into()],
            rows,
            note: None,
            link: report_link("Open Cash Flow", "/reports/cash-flow", from, to),
            action: None,
        }),
    })
}

/// The period before: the month before, the quarter before, the year before.
fn previous_period(period: &str, today: NaiveDate, fiscal: u32) -> (NaiveDate, NaiveDate, String) {
    let (from, _, _) = period_dates(period, today, fiscal);
    let months = match period {
        "this_month" | "last_month" => 1,
        "this_quarter" | "last_quarter" => 3,
        _ => 12,
    };
    let start = from.checked_sub_months(Months::new(months)).unwrap_or(from);
    let end = from.pred_opt().unwrap_or(from);
    let label = match period {
        "this_month" => "last month",
        "last_month" => "the month before",
        "this_quarter" => "last quarter",
        "last_quarter" => "the quarter before",
        "last_year" => "the year before",
        _ => "last financial year",
    };
    (start, end, label.to_string())
}

/// Profit & Loss for a period next to the period before.
async fn compare_profit(s: &AppState, period: &str) -> AppResult<ToolOutput> {
    let fiscal = fiscal_month(s).await?;
    let today = today_local();
    let (from, to, label) = period_dates(period, today, fiscal);
    let (pfrom, pto, plabel) = previous_period(period, today, fiscal);
    let mut c = s.db.read().acquire().await?;
    let now = reports::profit_and_loss(&mut c, &from.to_string(), &to.to_string()).await?;
    let before = reports::profit_and_loss(&mut c, &pfrom.to_string(), &pto.to_string()).await?;
    let change = |a: Money, b: Money| -> AppResult<String> {
        let d = a.checked_sub(b).ok_or_else(|| AppError::internal("overflow"))?;
        Ok(if d.cents() > 0 { format!("+{}", fmt(d)) } else { fmt(d) })
    };
    let costs_now = add(now.total_cogs, now.total_operating_expenses)?;
    let costs_before = add(before.total_cogs, before.total_operating_expenses)?;
    let rows = vec![
        vec![
            "Income".to_string(),
            fmt(now.total_revenue),
            fmt(before.total_revenue),
            change(now.total_revenue, before.total_revenue)?,
        ],
        vec!["Expenses".into(), fmt(costs_now), fmt(costs_before), change(costs_now, costs_before)?],
        vec!["Profit".into(), fmt(now.net_income), fmt(before.net_income), change(now.net_income, before.net_income)?],
    ];
    let verdict = match now.net_income.cents().cmp(&before.net_income.cents()) {
        std::cmp::Ordering::Greater => format!("Profit for {label} is BETTER than {plabel}."),
        std::cmp::Ordering::Less => format!("Profit for {label} is WORSE than {plabel}."),
        std::cmp::Ordering::Equal => format!("Profit for {label} is the same as {plabel}."),
    };
    let income_word = match now.total_revenue.cents().cmp(&before.total_revenue.cents()) {
        std::cmp::Ordering::Greater => "Income went up.",
        std::cmp::Ordering::Less => "Income went down.",
        std::cmp::Ordering::Equal => "Income stayed the same.",
    };
    Ok(ToolOutput {
        final_text: Some(format!("{verdict} {income_word}")),
        for_model: format!(
            "{verdict} {income_word}\n{label} ({from} to {to}) against {plabel} ({pfrom} to {pto}): {}",
            rows.iter().map(|r| format!("{} {} vs {} ({})", r[0], r[1], r[2], r[3])).collect::<Vec<_>>().join("; ")
        ),
        card: Some(Card {
            title: format!("{} against {plabel}", capitalise(&label)),
            columns: vec!["".into(), capitalise(&label), capitalise(&plabel), "Change".into()],
            rows,
            note: None,
            link: report_link("Open Profit & Loss", "/reports/profit-loss", from, to),
            action: None,
        }),
    })
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chat from the bug report: the model miscopied the name and phone; the card gets the
    /// person's own words. Details that were typed pass unchanged.
    #[test]
    fn card_details_are_the_persons_words() {
        let asked: Vec<String> = ["what is a credit note", "in  customer add risahd 0728024454", "no  u  add for me"]
            .map(String::from)
            .to_vec();
        let fixed = as_typed(&asked, "prepare_new_customer", &json!({"name": "Rah", "phone": "080404555"}));
        assert_eq!(fixed, Ok(json!({"name": "risahd", "phone": "0728024454"})));
        let good = json!({"name": "Risahd", "phone": "072 802 4454"});
        assert_eq!(as_typed(&asked, "prepare_new_customer", &good), Ok(good.clone()), "case and spaces don't matter");
        // Nothing in the person's words to take the details from: they are asked to type them.
        let vague: Vec<String> = vec!["add him please".into()];
        assert!(as_typed(&vague, "prepare_new_customer", &json!({"name": "Rah"}))
            .is_err_and(|m| m.contains("Add customer Silva Stores")));
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("date")
    }

    #[test]
    fn periods() {
        let t = d("2026-11-13");
        let p = |name: &str, fm: u32| {
            let (a, b, _) = period_dates(name, t, fm);
            (a.to_string(), b.to_string())
        };
        assert_eq!(p("this_month", 1), ("2026-11-01".into(), "2026-11-13".into()));
        assert_eq!(p("last_month", 1), ("2026-10-01".into(), "2026-10-31".into()));
        assert_eq!(p("this_quarter", 1), ("2026-10-01".into(), "2026-11-13".into()));
        assert_eq!(p("last_quarter", 1), ("2026-07-01".into(), "2026-09-30".into()));
        assert_eq!(p("this_year", 1), ("2026-01-01".into(), "2026-11-13".into()));
        assert_eq!(p("last_year", 1), ("2025-01-01".into(), "2025-12-31".into()));
        assert_eq!(p("this_year", 4), ("2026-04-01".into(), "2026-11-13".into()));
        assert_eq!(p("last_year", 4), ("2025-04-01".into(), "2026-03-31".into()));
        assert_eq!(p("nonsense", 1), p("this_year", 1));
        let (a, b, _) = period_dates("last_month", d("2026-03-31"), 1);
        assert_eq!((a.to_string(), b.to_string()), ("2026-02-01".into(), "2026-02-28".into()));
    }

    #[test]
    fn formats_amounts() {
        assert_eq!(fmt(Money::from_cents(123_456_789)), "1,234,567.89");
        assert_eq!(fmt(Money::from_cents(-5)), "-0.05");
        assert_eq!(fmt(Money::from_cents(100_000)), "1,000.00");
        assert_eq!(fmt(Money::ZERO), "0.00");
    }

    #[test]
    fn specs_are_valid_json_lines() {
        for line in specs().lines() {
            let v: Value = serde_json::from_str(line).expect("json");
            assert!(v["function"]["name"].is_string());
        }
        assert_eq!(specs().lines().count(), 18);
    }

    #[test]
    fn every_guide_has_steps_and_a_screen() {
        for g in HOW_TO {
            assert!(!g.steps.is_empty() && g.screen.1.starts_with('/'), "{}", g.topic);
            let out = how_to(g.topic);
            let card = out.card.expect("card");
            assert_eq!(card.rows.len(), g.steps.len());
            assert_eq!(card.link.map(|l| l.1), Some(g.screen.1.to_string()));
        }
        assert!(how_to("nonsense").card.is_none());
    }
}
