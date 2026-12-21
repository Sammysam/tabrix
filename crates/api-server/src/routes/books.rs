//! D19: the books lock date. Nothing can be posted to the ledger on or before it (the check
//! lives in `ledger::entries`). Anyone signed in may read it; only an Administrator may move it.

use crate::body::JsonBody;
use crate::extract::{Books, CurrentUser};
use app_core::time::{is_date_format, today_local};
use app_core::{AppError, AppResult};
use axum::Json;
use ledger::entries;
use serde_json::{json, Value};

pub async fn lock_get(Books(s): Books, _user: CurrentUser) -> AppResult<Json<Value>> {
    let mut conn = s.db.read().acquire().await?;
    Ok(Json(json!({ "lockedThrough": entries::locked_through(&mut conn).await? })))
}

/// Body `{"lockedThrough": "YYYY-MM-DD"}` locks everything up to and including that date;
/// `{"lockedThrough": null}` unlocks. The date may not be after today.
pub async fn lock_set(Books(s): Books, user: CurrentUser, body: JsonBody) -> AppResult<Json<Value>> {
    if !user.user.is_admin() {
        return Err(AppError::Forbidden("Only an administrator can change the lock date".into()));
    }
    let body = body.object();
    let date = match body.get("lockedThrough") {
        Some(Value::Null) => None,
        Some(Value::String(d)) if is_date_format(d) => Some(d.clone()),
        _ => {
            return Err(AppError::bad_request(
                "lockedThrough must be a valid date in YYYY-MM-DD format, or null to unlock",
            ))
        }
    };
    let today = today_local().to_string();
    if date.as_deref().is_some_and(|d| d > today.as_str()) {
        return Err(AppError::bad_request("The lock date cannot be after today"));
    }
    let mut tx = s.db.begin().await?;
    entries::set_locked_through(&mut tx, date.as_deref()).await?;
    tx.commit().await?;
    // `name` is what the activity log shows next to "Changed the books lock date".
    let shown = date.clone().map_or_else(|| "Unlocked".to_string(), |d| format!("Locked through {d}"));
    Ok(Json(json!({ "lockedThrough": date, "name": shown })))
}

/// D98: the books health check — Receivables, Payables and counted stock in the ledger against
/// the AR Aging, AP Aging and stock list totals (`ledger` permission).
pub async fn health(
    Books(s): Books,
    _auth: crate::extract::Authorized<crate::extract::perm::Ledger>,
) -> AppResult<Json<Value>> {
    let mut conn = s.db.read().acquire().await?;
    let rows = operations::control::health(&mut conn).await?;
    let money = |c: i64| app_core::money::Money::from_cents(c).to_json_number();
    let checks: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "kind": r.kind, "accounts": r.accounts, "ledger": money(r.ledger), "list": money(r.list),
                "difference": money(r.difference), "ok": r.difference == 0,
            })
        })
        .collect();
    Ok(Json(json!({ "ok": rows.iter().all(|r| r.difference == 0), "checks": checks })))
}

/// D98: the accounts the screens leave out of their account lists (any signed-in user).
pub async fn control_accounts(Books(s): Books, _user: CurrentUser) -> AppResult<Json<Value>> {
    let mut conn = s.db.read().acquire().await?;
    let rows = operations::control::list(&mut conn).await?;
    Ok(Json(Value::Array(rows.into_iter().map(|(id, kind)| json!({ "id": id, "kind": kind })).collect())))
}
