//! Two-step sign-in secrets are sealed before they are stored, in the directory and in every
//! company's books: AES-256-GCM under the installation's file-encryption key (itself protected by
//! DPAPI / the Keychain), bound to the user's id (`documents::seal_text`). Secrets saved by
//! earlier versions are sealed at start-up; a restore from another PC moves them to this PC's key.

use app_core::{AppError, AppResult};
use database::Db;
use documents::{is_sealed_text, open_text, seal_text, StorageKey};

/// What a sealed secret is bound to: the purpose and the user's id (the same in the directory
/// and in each company's books, D95), so it can't be moved to another user.
pub fn context(user_id: &str) -> String {
    documents::two_factor_context(user_id)
}

pub fn seal(key: &StorageKey, user_id: &str, secret: &str) -> AppResult<String> {
    seal_text(secret, key, &context(user_id)).map_err(AppError::internal)
}

/// The secret as the authenticator app has it (a value saved before sealing is returned as is).
pub fn open(key: &StorageKey, user_id: &str, stored: &str) -> AppResult<String> {
    open_text(stored, key, &context(user_id))
        .map_err(|e| AppError::internal(format!("two-step sign-in secret could not be opened: {e}")))
}

/// Seals every secret still stored in plain text. Returns how many were sealed.
pub async fn seal_stored(directory: &auth::Directory, books: &[&Db], key: &StorageKey) -> AppResult<usize> {
    let f = |id: &str, stored: &str| -> AppResult<Option<String>> {
        if is_sealed_text(stored) {
            Ok(None)
        } else {
            seal(key, id, stored).map(Some)
        }
    };
    let mut sealed = auth::directory::rewrite_two_factor_secrets(directory, f).await?;
    for db in books {
        sealed += auth::users::rewrite_two_factor_secrets(db, f).await?;
    }
    Ok(sealed)
}
