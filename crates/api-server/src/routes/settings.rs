//! Reference `settings.controller.ts`: reading is open to any signed-in user (invoice PDFs
//! need the signatory); changing needs the `settings` permission. `payroll.*` and
//! `integration.*` keys are left out for callers without those permissions.

use crate::body::JsonBody;
use crate::extract::{perm, Authorized, Books, CurrentUser};
use crate::middleware::AuditDetail;
use crate::validate;
use app_core::AppResult;
use axum::{Extension, Json};
use database::settings::{self, SettingsMap};

pub async fn find_all(Books(state): Books, user: CurrentUser) -> AppResult<Json<SettingsMap>> {
    Ok(Json(visible_to(&user, settings::find_all(&state.db).await?)))
}

/// Everyone reads the company, region, tax and signatory settings. Payroll settings (rates,
/// statutory numbers) need the `payroll` permission and the connector settings the `settings`
/// permission; a Claude key sees neither.
fn visible_to(user: &CurrentUser, mut map: SettingsMap) -> SettingsMap {
    let by_key = user.via_key.is_some();
    let payroll = !by_key && user.user.has_permission("payroll");
    let integrations = !by_key && user.user.has_permission("settings");
    map.retain(|k, _| (payroll || !k.starts_with("payroll.")) && (integrations || !k.starts_with("integration.")));
    map
}

/// Values are trimmed before saving, as `String(value).trim()` in the reference. A `null`
/// value is ignored (the reference would have stored the text "null").
pub async fn update(
    Books(state): Books,
    auth: Authorized<perm::Settings>,
    body: JsonBody,
) -> AppResult<(Extension<AuditDetail>, Json<SettingsMap>)> {
    let entries = validate::update_settings(body.object())?;
    let before = settings::find_all(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let mut changed = Vec::new();
    for (key, value) in &entries {
        if before.get(key.as_str()).map(|v| v.as_str()) != Some(value.trim()) {
            changed.push(key.clone());
        }
        settings::upsert(&mut tx, key, value.trim()).await?;
    }
    tx.commit().await?;
    // D29 / D95: a currency without decimals rounds this company's amounts to whole units
    // from now on; the books read their currency whenever they work an amount out.
    // D95: the company list shows the name the company gave itself.
    if let Some((_, name)) = entries.iter().find(|(k, _)| k == "company.name") {
        let name = name.trim();
        if !name.is_empty() && !state.company_id.is_empty() {
            auth::directory::rename_company(&state.directory, &state.company_id, name).await?;
        }
    }
    // D99: the activity log names the settings changed (never their values).
    let detail = AuditDetail(audit::settings_detail(&changed));
    Ok((Extension(detail), Json(visible_to(&auth.current, settings::find_all(&state.db).await?))))
}
