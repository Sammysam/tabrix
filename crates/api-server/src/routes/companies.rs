//! D95 multiple companies: the companies a person works in, opening another one and adding a
//! company. A Claude key works in its own company only, so these refuse keys.

use crate::body::JsonBody;
use crate::extract::{Books, CurrentUser};
use crate::state::AppState;
use app_core::{AppError, AppResult};
use auth::{directory, users, Stage};
use axum::extract::Path;
use axum::http::StatusCode;
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;

const MAX_NAME_CHARS: usize = 200;

fn no_keys(me: &CurrentUser) -> AppResult<()> {
    if me.via_key.is_some() {
        return Err(AppError::Forbidden("Claude works in the company its key was made in".into()));
    }
    Ok(())
}

/// A company's name: as registered, else the name its books give it.
async fn name_of(state: &AppState, names: &HashMap<String, String>, id: &str) -> AppResult<String> {
    if let Some(n) = names.get(id) {
        return Ok(n.clone());
    }
    let books = state.for_company(Some(id))?;
    let settings = database::settings::find_all(&books.db).await?;
    Ok(settings.get("company.name").cloned().unwrap_or_default())
}

/// `GET /api/companies` → `[{id, name, current}]`: the companies where the signed-in person is
/// switched on, in the order they were opened, the one this request is for marked `current`.
pub async fn list(Books(state): Books, me: CurrentUser) -> AppResult<Json<Value>> {
    let names: HashMap<String, String> =
        directory::companies(&state.directory).await?.into_iter().map(|c| (c.id, c.name)).collect();
    let mut out = Vec::new();
    for m in directory::memberships(&state.directory, &me.user.id).await? {
        if m.active {
            let name = name_of(&state, &names, &m.company_id).await?;
            out.push(json!({ "id": m.company_id, "name": name, "current": m.company_id == state.company_id }));
        }
    }
    Ok(Json(Value::Array(out)))
}

/// `POST /api/companies/{id}/open` → 201 `{accessToken, companyId}`: a sign-in for another
/// company the person is switched on in (no password again: they are signed in already). The
/// app opens it with the new token; the old one keeps working until it expires.
pub async fn open(
    Books(state): Books,
    me: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<(StatusCode, Json<Value>)> {
    no_keys(&me)?;
    let member = directory::memberships(&state.directory, &me.user.id)
        .await?
        .into_iter()
        .any(|m| m.active && m.company_id == id);
    if !member {
        return Err(AppError::NotFound(format!("Company {id} not found")));
    }
    let target = state.for_company(Some(&id))?;
    let user = users::get_signed_in(&target.directory, &target.db, &me.user.id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Company {id} not found")))?;
    let token = target.jwt.sign_for(&user.id, &user.username, Stage::Authenticated, Some(&id))?;
    directory::set_last_company(&target.directory, &user.id, &id).await?;
    Ok((StatusCode::CREATED, Json(json!({ "accessToken": token, "companyId": id }))))
}

/// `POST /api/companies` `{name}` → 201 `{id, name, accessToken}`: an Administrator adds a
/// company with its own books; they become its Administrator, and the token opens it.
pub async fn create(Books(state): Books, me: CurrentUser, body: JsonBody) -> AppResult<(StatusCode, Json<Value>)> {
    no_keys(&me)?;
    if !me.user.is_admin() {
        return Err(AppError::Forbidden("Only an administrator can add a company".into()));
    }
    let name = body.object().get("name").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("Enter the company's name"));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::bad_request(format!("The company's name can have at most {MAX_NAME_CHARS} characters")));
    }
    let company = crate::companies::create(&state, &name, &me.user.id).await?;
    let token = state.jwt.sign_for(&me.user.id, &me.user.username, Stage::Authenticated, Some(&company.id))?;
    // The new company is the one they are working in now, so it opens at the next sign-in.
    directory::set_last_company(&state.directory, &me.user.id, &company.id).await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": company.id, "name": name, "accessToken": token }))))
}
