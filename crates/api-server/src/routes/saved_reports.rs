//! D88: saved reports — a shared list of report screens with their dates. Saving keeps only the
//! address of the screen, so opening it later shows live figures from the ledger. Everyone with
//! the `reports` right sees and opens the list; the person who saved one, or an Administrator,
//! may delete it.

use crate::body::JsonBody;
use crate::extract::{perm, Authorized};
use crate::state::AppState;
use app_core::ids::new_id;
use app_core::time::now_iso;
use app_core::{AppError, AppResult};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde_json::{json, Value};
use sqlx::Row;

/// Report screens that can be saved (the address without its query).
const SCREENS: &[&str] =
    &["/reports/profit-loss", "/reports/balance-sheet", "/reports/cash-flow", "/reports/ar-aging", "/reports/ap-aging"];

/// A report address the app itself makes: a known screen, then only `key=value` pairs of plain
/// characters (dates, words), so a saved report can never point anywhere else.
fn check_path(path: &str) -> Result<(), AppError> {
    let bad = || {
        AppError::bad_request("path must be a report screen, e.g. /reports/profit-loss?from=2026-08-01&to=2026-08-31")
    };
    if path.len() > 300 {
        return Err(bad());
    }
    let (screen, query) = path.split_once('?').unwrap_or((path, ""));
    if !SCREENS.contains(&screen) {
        return Err(bad());
    }
    let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !query.is_empty() && !query.split('&').all(|p| p.split_once('=').is_some_and(|(k, v)| plain(k) && plain(v))) {
        return Err(bad());
    }
    Ok(())
}

fn row_json(r: &sqlx::sqlite::SqliteRow) -> Result<Value, sqlx::Error> {
    Ok(json!({
        "id": r.try_get::<String, _>("id")?,
        "name": r.try_get::<String, _>("name")?,
        "path": r.try_get::<String, _>("path")?,
        "createdById": r.try_get::<String, _>("createdById")?,
        "createdBy": r.try_get::<Option<String>, _>("createdBy")?,
        "createdAt": r.try_get::<String, _>("createdAt")?,
    }))
}

const SELECT: &str = r#"SELECT s."id", s."name", s."path", s."createdById", u."username" AS "createdBy", s."createdAt"
  FROM "saved_reports" s LEFT JOIN "users" u ON u."id" = s."createdById""#;

/// `GET /api/saved-reports`: newest first.
pub async fn list(State(s): State<AppState>, _a: Authorized<perm::Reports>) -> AppResult<Json<Value>> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(r#"{SELECT} ORDER BY s."createdAt" DESC, s."id""#)))
        .fetch_all(s.db.read())
        .await?;
    Ok(Json(Value::Array(rows.iter().map(row_json).collect::<Result<_, _>>()?)))
}

/// `POST /api/saved-reports` `{name, path}` → 201 the saved report.
pub async fn create(
    State(s): State<AppState>,
    a: Authorized<perm::Reports>,
    body: JsonBody,
) -> AppResult<(StatusCode, Json<Value>)> {
    let body = body.object();
    let name = body.get("name").and_then(Value::as_str).map(str::trim).unwrap_or("");
    if name.is_empty() || name.chars().count() > 100 {
        return Err(AppError::bad_request("name must be 1 to 100 characters"));
    }
    let path = body.get("path").and_then(Value::as_str).unwrap_or("");
    check_path(path)?;
    let id = new_id();
    let mut tx = s.db.begin().await?;
    sqlx::query(
        r#"INSERT INTO "saved_reports" ("id","name","path","createdById","createdAt") VALUES (?1,?2,?3,?4,?5)"#,
    )
    .bind(&id)
    .bind(name)
    .bind(path)
    .bind(&a.user().id)
    .bind(now_iso())
    .execute(&mut *tx)
    .await?;
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(r#"{SELECT} WHERE s."id" = ?1"#)))
        .bind(&id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(row_json(&row)?)))
}

/// `DELETE /api/saved-reports/{id}`: by the person who saved it or an Administrator.
pub async fn remove(
    State(s): State<AppState>,
    a: Authorized<perm::Reports>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let mut tx = s.db.begin().await?;
    let row = sqlx::query(r#"SELECT "name", "createdById" FROM "saved_reports" WHERE "id" = ?1"#)
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Saved report {id} not found")))?;
    let owner: String = row.try_get("createdById")?;
    if owner != a.user().id && !a.user().is_admin() {
        return Err(AppError::Forbidden(
            "Only the person who saved this report or an administrator can delete it".into(),
        ));
    }
    sqlx::query(r#"DELETE FROM "saved_reports" WHERE "id" = ?1"#).bind(&id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "name": row.try_get::<String, _>("name")? })))
}

#[cfg(test)]
mod tests {
    use super::check_path;

    #[test]
    fn only_report_screens_with_plain_dates() {
        assert!(check_path("/reports/profit-loss?from=2026-08-01&to=2026-08-31").is_ok());
        assert!(check_path("/reports/ar-aging").is_ok());
        assert!(check_path("/reports/balance-sheet?asOf=2026-09-30").is_ok());
        for bad in [
            "https://example.com/reports/profit-loss",
            "/reports/../users",
            "/reports/profit-loss?from=<script>",
            "/reports/profit-loss?x",
            "/invoices",
            "//evil.example/reports/profit-loss",
            "/reports/profit-loss?from=2026-08-01&to=2026-08-31#x",
        ] {
            assert!(check_path(bad).is_err(), "{bad}");
        }
    }
}
