//! D98: control accounts. Accounts Receivable (1100), Accounts Payable (2000) and the inventory
//! accounts of counted products (D38). Another liability a bill is owed on (D33, e.g. Telephone
//! Payable) stays open to accruals and direct payments, as D33 intends. The three each stand
//! for a list kept elsewhere — the open invoices, the open bills, the stock list.
//! Posting to them any other way (a manual journal entry, an expense, a bill or invoice line,
//! paying the account directly, a debit note, a stock adjustment's other side, a bank transfer)
//! makes the ledger and that list disagree, so those are refused. Documents, payments, notes,
//! stock moves and Move books in (D59) post to them as before.

use app_core::{AppError, AppResult};
use ledger::Account;
use serde::Serialize;
use sqlx::SqliteConnection;

/// Which list a control account stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Receivable,
    Payable,
    Inventory,
}

pub const RECEIVABLE_CODE: &str = "1100";
pub const PAYABLE_CODE: &str = "2000";

/// What `account` stands for, if it is a control account.
pub async fn kind_of(conn: &mut SqliteConnection, account: &Account) -> AppResult<Option<Control>> {
    if account.code == RECEIVABLE_CODE {
        return Ok(Some(Control::Receivable));
    }
    if account.code == PAYABLE_CODE {
        return Ok(Some(Control::Payable));
    }
    let stock: i64 = sqlx::query_scalar(
        r#"SELECT EXISTS(SELECT 1 FROM "items" WHERE "type" = 'INVENTORY' AND "inventoryAccountId" = ?1)"#,
    )
    .bind(&account.id)
    .fetch_one(&mut *conn)
    .await?;
    Ok((stock != 0).then_some(Control::Inventory))
}

/// The message for posting to a control account directly.
pub fn refusal(account: &Account, kind: Control) -> AppError {
    let name = format!("{} {}", account.code, account.name);
    AppError::bad_request(match kind {
        Control::Receivable => format!(
            "{name} is what customers owe you: it changes only through invoices, customer payments and credit notes. \
             To bring in what customers owed before Tabrix, use File → Move books in."
        ),
        Control::Payable => format!(
            "{name} holds what you owe on bills: it changes only through bills, bill payments and debit notes. \
             To bring in what you owed before Tabrix, use File → Move books in."
        ),
        Control::Inventory => format!(
            "{name} holds the value of counted stock: it changes only through bills, invoices and stock adjustments \
             (Products & Services → Adjust stock)."
        ),
    })
}

/// Refuses `account` if it is a control account.
pub async fn refuse(conn: &mut SqliteConnection, account: &Account) -> AppResult<()> {
    match kind_of(conn, account).await? {
        Some(kind) => Err(refusal(account, kind)),
        None => Ok(()),
    }
}

/// The same, by account id (an unknown id is a 404, as elsewhere).
pub async fn refuse_id(conn: &mut SqliteConnection, account_id: &str) -> AppResult<()> {
    let account = ledger::accounts::find_one(&mut *conn, account_id).await?;
    refuse(conn, &account).await
}

/// One line of the books health check: a control account group's ledger balance against the
/// list it stands for.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HealthRow {
    /// RECEIVABLE | PAYABLE | INVENTORY
    pub kind: &'static str,
    pub accounts: Vec<String>,
    /// Ledger balance in its normal direction, cents.
    pub ledger: i64,
    /// What the list adds up to, cents.
    pub list: i64,
    pub difference: i64,
}

/// D98: Receivables against what open invoices still owe (as booked, D30), Payables against
/// what open bills owed on 2000 still owe, Inventory against the stock list's value. All posted entries
/// count (D1).
pub async fn health(conn: &mut SqliteConnection) -> AppResult<Vec<HealthRow>> {
    let mut rows = Vec::new();

    // Receivables.
    let ar: Vec<(String, String)> = sqlx::query_as(r#"SELECT "id","code" FROM "accounts" WHERE "code" = ?1"#)
        .bind(RECEIVABLE_CODE)
        .fetch_all(&mut *conn)
        .await?;
    let ar_ledger = balance(conn, &ar, true).await?;
    let ar_list = open_invoices(conn).await?;
    rows.push(row("RECEIVABLE", &ar, ar_ledger, ar_list));

    // Payables: 2000 against the bills owed on it.
    let ap: Vec<(String, String)> = sqlx::query_as(r#"SELECT "id","code" FROM "accounts" WHERE "code" = ?1"#)
        .bind(PAYABLE_CODE)
        .fetch_all(&mut *conn)
        .await?;
    let ap_ledger = balance(conn, &ap, false).await?;
    let ap_list = open_bills(conn, ap.first().map(|(id, _)| id.as_str()).unwrap_or("")).await?;
    rows.push(row("PAYABLE", &ap, ap_ledger, ap_list));

    // Inventory: the accounts of counted products against their stock value.
    let inv: Vec<(String, String)> = sqlx::query_as(
        r#"SELECT "id","code" FROM "accounts"
           WHERE "id" IN (SELECT "inventoryAccountId" FROM "items" WHERE "type" = 'INVENTORY')
           ORDER BY "code""#,
    )
    .fetch_all(&mut *conn)
    .await?;
    if !inv.is_empty() {
        let inv_ledger = balance(conn, &inv, true).await?;
        let inv_list: i64 =
            sqlx::query_scalar(r#"SELECT COALESCE(SUM("stockValue"),0) FROM "items" WHERE "type" = 'INVENTORY'"#)
                .fetch_one(&mut *conn)
                .await?;
        rows.push(row("INVENTORY", &inv, inv_ledger, inv_list));
    }
    Ok(rows)
}

fn row(kind: &'static str, accounts: &[(String, String)], ledger: i64, list: i64) -> HealthRow {
    HealthRow {
        kind,
        accounts: accounts.iter().map(|(_, c)| c.clone()).collect(),
        ledger,
        list,
        difference: ledger - list,
    }
}

/// Sum of debits − credits (or credits − debits) on the accounts, every posted entry (D1).
async fn balance(conn: &mut SqliteConnection, accounts: &[(String, String)], debit_normal: bool) -> AppResult<i64> {
    let mut total = 0i64;
    for (id, _) in accounts {
        let (debit, credit): (i64, i64) = sqlx::query_as(
            r#"SELECT COALESCE(SUM("debit"),0), COALESCE(SUM("credit"),0) FROM "journal_lines" WHERE "accountId" = ?1"#,
        )
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
        total += if debit_normal { debit - credit } else { credit - debit };
    }
    Ok(total)
}

/// What posted invoices still owe, in the home currency as booked — the AR Aging total.
async fn open_invoices(conn: &mut SqliteConnection) -> AppResult<i64> {
    Ok(sqlx::query_scalar(
        r#"SELECT COALESCE(SUM("baseTotal" - "baseAmountPaid" - "baseAmountCredited"), 0) FROM "invoices"
           WHERE "status" = 'POSTED' AND "baseTotal" - "baseAmountPaid" - "baseAmountCredited" > 0"#,
    )
    .fetch_one(&mut *conn)
    .await?)
}

/// What posted bills owed on 2000 still owe, in the home currency as booked (the AP Aging
/// total, less bills owed on other payables).
async fn open_bills(conn: &mut SqliteConnection, payable_id: &str) -> AppResult<i64> {
    Ok(sqlx::query_scalar(
        r#"SELECT COALESCE(SUM("baseTotal" - "baseAmountPaid" - "baseAmountCredited"), 0) FROM "bills"
           WHERE "status" = 'POSTED' AND ("payableAccountId" IS NULL OR "payableAccountId" = ?1)"#,
    )
    .bind(payable_id)
    .fetch_one(&mut *conn)
    .await?)
}

/// Every control account now: (account id, RECEIVABLE | PAYABLE | INVENTORY), for the screens'
/// account lists.
pub async fn list(conn: &mut SqliteConnection) -> AppResult<Vec<(String, &'static str)>> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        r#"SELECT "id", 0 FROM "accounts" WHERE "code" = ?1
           UNION SELECT "id", 1 FROM "accounts" WHERE "code" = ?2
           UNION SELECT "inventoryAccountId", 2 FROM "items" WHERE "type" = 'INVENTORY' AND "inventoryAccountId" IS NOT NULL"#,
    )
    .bind(RECEIVABLE_CODE)
    .bind(PAYABLE_CODE)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|(id, k)| (id, ["RECEIVABLE", "PAYABLE", "INVENTORY"][k.clamp(0, 2) as usize])).collect())
}
