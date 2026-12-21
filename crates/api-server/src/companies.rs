//! D95 multiple companies: opening the books of every company registered in the directory, and
//! adding a company.
//!
//! The books from before multiple companies stay in the data folder itself (folder ''). Every
//! company added since has its own folder `companies/<id>` with `accounting.db` and `files/`;
//! its files are encrypted with the same storage key as the first company's.

use crate::state::{AppState, OpenCompany};
use app_core::{AppError, AppResult};
use auth::directory::{self, Company};
use database::Db;
use documents::FileStore;
use std::path::{Path, PathBuf};

/// A company's books file in its folder.
pub const BOOKS_FILE: &str = "accounting.db";

/// The folder a registered company keeps its books in. Only '' (the data folder) and
/// `companies/<uuid>` are accepted, so an edited directory can't point outside the data folder.
pub fn folder_path(data_dir: &Path, folder: &str) -> Option<PathBuf> {
    if folder.is_empty() {
        return Some(data_dir.to_path_buf());
    }
    let id = folder.strip_prefix("companies/")?;
    let uuid_like = id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    uuid_like.then(|| data_dir.join("companies").join(id))
}

/// Opens a registered company's books (migrating them like the first company's, with a copy
/// kept before an upgrade). `None` when its folder or books are missing: they are never created
/// here, so a folder moved away doesn't come back empty.
pub async fn open_books(data_dir: &Path, company: &Company, files: &FileStore) -> AppResult<Option<OpenCompany>> {
    let Some(folder) = folder_path(data_dir, &company.folder) else {
        tracing::warn!(company = %company.id, "a company's folder in the directory is not one Tabrix makes; left closed");
        return Ok(None);
    };
    // A restore staged in this company is swapped in before its books open (D95 stage 7).
    if let Some(previous) = backup::apply_pending_restore(&folder).map_err(AppError::internal)? {
        tracing::warn!(company = %company.id, kept = %previous.display(), "restore applied; the replaced books were kept");
    }
    let path = folder.join(BOOKS_FILE);
    if !path.is_file() {
        tracing::warn!(company = %company.id, "a company's books are missing; left closed");
        return Ok(None);
    }
    if let Some(copy) = Db::snapshot_before_upgrade(&path, &folder.join("pre-upgrade")).await? {
        tracing::info!(company = %company.id, copy = %copy.display(), "books copied before the schema upgrade");
    }
    let db = Db::open(&path).await?;
    Ok(Some(OpenCompany { id: company.id.clone(), db, files: files.at(folder.join("files")), home: Some(folder) }))
}

/// Adds a company named `name`: its own folder and books (the default chart of accounts, its
/// name saved), `creator` as its Administrator, registered in the directory and opened in the
/// running server.
pub async fn create(state: &AppState, name: &str, creator: &str) -> AppResult<OpenCompany> {
    let data_dir = state
        .data_dir
        .clone()
        .ok_or_else(|| AppError::bad_request("Companies can be added only in the Tabrix app on the main PC"))?;
    let id = app_core::ids::new_id();
    let folder = format!("companies/{id}");
    let path = folder_path(&data_dir, &folder).ok_or_else(|| AppError::internal("company folder"))?;
    let db = Db::open(&path.join(BOOKS_FILE)).await?;
    // D20: a new company starts with the default chart of accounts.
    crate::server::seed_fresh_install(&db).await?;
    let mut tx = db.begin().await?;
    database::settings::upsert(&mut tx, "company.name", name).await?;
    tx.commit().await?;
    let admin = {
        let mut conn = db.read().acquire().await?;
        auth::roles::find_by_name(&mut conn, app_core::permissions::ADMIN_ROLE)
            .await?
            .ok_or_else(|| AppError::internal("Admin role missing"))?
    };
    auth::users::add_member(&state.directory, &db, creator, Some(&admin.id)).await?;
    directory::add_company(&state.directory, &id, &folder, name).await?;
    let company = OpenCompany { id, db, files: state.files.at(path.join("files")), home: Some(path) };
    state.add_company(company.clone());
    Ok(company)
}
