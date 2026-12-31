//! Multiple companies, stage 1: the directory — one sign-in for every company on this PC.
//!
//! Each company's books keep their own `users` rows: the person's role there and whether they
//! are switched on there. The directory (`directory.db` in the data folder) holds what belongs
//! to the person in every company: username, email, password, two-step sign-in, recovery key
//! and the time before which their sign-ins have ended. **The directory is the source of truth
//! for those**; every change is written there first and then copied onto the person's `users`
//! row in the books ([`mirror_in`]), so a backup of one company — or an older Tabrix opening
//! it — still signs people in.
//!
//! [`sync`] runs at every start: people found in the books but not in the directory are added
//! (the first start after updating, a restore, books moved in from elsewhere), people no
//! company knows any more are removed, and every copy is brought up to date. So the directory
//! is always the people of the books, with the directory's sign-in details.
//!
//! Lock order: a change that touches both opens the directory's transaction first, then the
//! books', and commits the books first. Nothing else opens the directory, so the two writers
//! can't wait on each other.

use crate::User;
use app_core::time::now_iso;
use app_core::{AppError, AppResult};
use database::{Db, Tx};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection, SqlitePool};
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, RwLock};

/// The directory's file name in the data folder.
pub const FILE_NAME: &str = "directory.db";

/// The directory database, and the books of every company open on this PC (stage 3), so a
/// change to a person's sign-in reaches the copy in each of them. A type of its own, so it can
/// never be passed where books are meant.
#[derive(Clone, Debug)]
pub struct Directory {
    db: Db,
    books: Arc<RwLock<Vec<(String, Db)>>>,
}

impl Directory {
    /// Opens (creating if needed) the directory at `path` and applies its migrations.
    pub async fn open(path: &Path) -> AppResult<Directory> {
        Ok(Directory { db: Db::open_directory(path).await?, books: Arc::default() })
    }

    pub fn read(&self) -> &SqlitePool {
        self.db.read()
    }

    pub async fn begin(&self) -> AppResult<Tx> {
        self.db.begin().await
    }

    pub async fn close(&self) {
        self.db.close().await;
    }

    /// Adds (or replaces) the open books of company `id`.
    pub fn attach(&self, id: &str, books: Db) {
        let mut all = self.books.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        all.retain(|(k, _)| k != id);
        all.push((id.to_string(), books));
    }

    /// Replaces the open books (company id, books).
    pub fn set_books(&self, books: Vec<(String, Db)>) {
        *self.books.write().unwrap_or_else(std::sync::PoisonError::into_inner) = books;
    }

    /// The open books, as (company id, books), in the order they were attached.
    pub fn books(&self) -> Vec<(String, Db)> {
        self.books.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }
}

/// A person's sign-in details, the same in every company.
#[derive(Debug, Clone)]
pub struct Person {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub password_hash: String,
    pub two_factor_secret: Option<String>,
    pub is_two_factor_enabled: bool,
}

impl Person {
    /// Puts the person's sign-in details on their user record from the books: the directory's
    /// are the ones that count (the copy in the books can lag behind after a failed write).
    pub fn apply_to(&self, user: &mut User) {
        user.username.clone_from(&self.username);
        user.email.clone_from(&self.email);
        user.password_hash.clone_from(&self.password_hash);
        user.two_factor_secret.clone_from(&self.two_factor_secret);
        user.is_two_factor_enabled = self.is_two_factor_enabled;
    }
}

const COLUMNS: &str = r#""id","username","email","passwordHash","twoFactorSecret","isTwoFactorEnabled""#;

fn from_row(row: &SqliteRow) -> AppResult<Person> {
    Ok(Person {
        id: row.try_get("id")?,
        username: row.try_get("username")?,
        email: row.try_get("email")?,
        password_hash: row.try_get("passwordHash")?,
        two_factor_secret: row.try_get("twoFactorSecret")?,
        is_two_factor_enabled: row.try_get::<i64, _>("isTwoFactorEnabled")? != 0,
    })
}

async fn fetch_by(conn: &mut SqliteConnection, column: &'static str, value: &str) -> AppResult<Option<Person>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT {COLUMNS} FROM "people" WHERE "{column}" = ?1"#)))
        .bind(value)
        .fetch_optional(conn)
        .await?;
    row.as_ref().map(from_row).transpose()
}

pub async fn find_by_id(conn: &mut SqliteConnection, id: &str) -> AppResult<Option<Person>> {
    fetch_by(conn, "id", id).await
}

pub async fn find_by_username(conn: &mut SqliteConnection, username: &str) -> AppResult<Option<Person>> {
    fetch_by(conn, "username", username).await
}

/// The person with this email, whatever its letter case (D84).
pub async fn find_by_email(conn: &mut SqliteConnection, email: &str) -> AppResult<Option<Person>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT {COLUMNS} FROM "people" WHERE "email" IS NOT NULL AND lower("email") = lower(?1)"#
    )))
    .bind(email.trim())
    .fetch_optional(conn)
    .await?;
    row.as_ref().map(from_row).transpose()
}

/// The person someone signs in as — by email or by username (D84, same order as before).
pub async fn find_for_sign_in(conn: &mut SqliteConnection, identifier: &str) -> AppResult<Option<Person>> {
    let id = identifier.trim();
    if id.contains('@') {
        if let Some(p) = find_by_email(conn, id).await? {
            return Ok(Some(p));
        }
    }
    if let Some(p) = find_by_username(conn, id).await? {
        return Ok(Some(p));
    }
    find_by_email(conn, id).await
}

pub(crate) async fn require_in(conn: &mut SqliteConnection, id: &str) -> AppResult<Person> {
    find_by_id(conn, id).await?.ok_or_else(|| AppError::NotFound(format!("User {id} not found")))
}

pub async fn get(dir: &Directory, id: &str) -> AppResult<Option<Person>> {
    let mut conn = dir.read().acquire().await?;
    find_by_id(&mut conn, id).await
}

pub async fn get_for_sign_in(dir: &Directory, identifier: &str) -> AppResult<Option<Person>> {
    let mut conn = dir.read().acquire().await?;
    find_for_sign_in(&mut conn, identifier).await
}

/// Whether anyone can sign in yet (D17: until then the first administrator is created).
pub async fn any_people(dir: &Directory) -> AppResult<bool> {
    let n: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "people""#).fetch_one(dir.read()).await?;
    Ok(n > 0)
}

/// D84: a free username made from an email ("anna.perera@example.com" → "anna.perera", then
/// "anna.perera2", …), for people who give only their email.
pub async fn username_from_email(conn: &mut SqliteConnection, email: &str) -> AppResult<String> {
    let local = email.split('@').next().unwrap_or("");
    let mut base: String =
        local.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')).collect();
    if base.chars().count() < 3 {
        base = format!("user{base}");
    }
    let base: String = base.chars().take(60).collect();
    let mut name = base.clone();
    let mut n = 2;
    while find_by_username(conn, &name).await?.is_some() {
        name = format!("{base}{n}");
        n += 1;
    }
    Ok(name)
}

/// A 409 when another person has this email.
pub(crate) async fn email_free(conn: &mut SqliteConnection, email: &str, except: Option<&str>) -> AppResult<()> {
    if let Some(p) = find_by_email(conn, email).await? {
        if Some(p.id.as_str()) != except {
            return Err(AppError::Conflict(format!("A user with the email {} already exists", email.trim())));
        }
    }
    Ok(())
}

/// A 409 when another person has this username.
pub(crate) async fn username_free(conn: &mut SqliteConnection, username: &str, except: Option<&str>) -> AppResult<()> {
    if let Some(p) = find_by_username(conn, username).await? {
        if Some(p.id.as_str()) != except {
            return Err(AppError::Conflict(format!("User {username} already exists")));
        }
    }
    Ok(())
}

pub(crate) async fn insert_in(
    conn: &mut SqliteConnection,
    id: &str,
    username: &str,
    email: Option<&str>,
    password_hash: &str,
) -> AppResult<()> {
    let now = now_iso();
    sqlx::query(
        r#"INSERT INTO "people" ("id","username","email","passwordHash","isTwoFactorEnabled","createdAt","updatedAt")
           VALUES (?1,?2,?3,?4,0,?5,?5)"#,
    )
    .bind(id)
    .bind(username)
    .bind(email.map(str::trim))
    .bind(password_hash)
    .bind(&now)
    .execute(conn)
    .await?;
    Ok(())
}

pub(crate) async fn set_names_in(
    conn: &mut SqliteConnection,
    id: &str,
    username: &str,
    email: Option<&str>,
) -> AppResult<()> {
    sqlx::query(r#"UPDATE "people" SET "username" = ?1, "email" = ?2, "updatedAt" = ?3 WHERE "id" = ?4"#)
        .bind(username)
        .bind(email)
        .bind(now_iso())
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

pub(crate) async fn set_password_hash_in(conn: &mut SqliteConnection, id: &str, hash: &str) -> AppResult<()> {
    sqlx::query(r#"UPDATE "people" SET "passwordHash" = ?1, "updatedAt" = ?2 WHERE "id" = ?3"#)
        .bind(hash)
        .bind(now_iso())
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Rewrites the stored two-step sign-in secrets in `"people"` in one transaction: `f(id, stored)`
/// gives the new value, or `None` to keep it (sealing them, or moving them to another key after a
/// restore). `updatedAt` is left alone: the person changed nothing. Returns how many changed.
pub async fn rewrite_two_factor_secrets(
    dir: &Directory,
    f: impl Fn(&str, &str) -> AppResult<Option<String>>,
) -> AppResult<usize> {
    let mut tx = dir.begin().await?;
    let rows: Vec<(String, String)> =
        sqlx::query_as(r#"SELECT "id", "twoFactorSecret" FROM "people" WHERE "twoFactorSecret" IS NOT NULL"#)
            .fetch_all(&mut *tx)
            .await?;
    let mut changed = 0;
    for (id, stored) in rows {
        if let Some(new) = f(&id, &stored)? {
            sqlx::query(r#"UPDATE "people" SET "twoFactorSecret" = ?1 WHERE "id" = ?2"#)
                .bind(new)
                .bind(&id)
                .execute(&mut *tx)
                .await?;
            changed += 1;
        }
    }
    tx.commit().await?;
    Ok(changed)
}

pub(crate) async fn set_two_factor_secret_in(
    conn: &mut SqliteConnection,
    id: &str,
    secret: Option<&str>,
) -> AppResult<()> {
    sqlx::query(r#"UPDATE "people" SET "twoFactorSecret" = ?1, "updatedAt" = ?2 WHERE "id" = ?3"#)
        .bind(secret)
        .bind(now_iso())
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

pub(crate) async fn set_two_factor_enabled_in(conn: &mut SqliteConnection, id: &str, enabled: bool) -> AppResult<()> {
    sqlx::query(r#"UPDATE "people" SET "isTwoFactorEnabled" = ?1, "updatedAt" = ?2 WHERE "id" = ?3"#)
        .bind(i64::from(enabled))
        .bind(now_iso())
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Copies the person's sign-in details, recovery key and sign-in cut-off from the directory
/// (as seen inside `dir`'s transaction) onto their user record in the books. Nothing happens
/// when they have no user record there; the record's `updatedAt` changes only if a detail did.
pub(crate) async fn mirror_in(dir: &mut SqliteConnection, books: &mut SqliteConnection, id: &str) -> AppResult<()> {
    let Some(p) = find_by_id(dir, id).await? else { return Ok(()) };
    let has_row: Option<i64> =
        sqlx::query_scalar(r#"SELECT 1 FROM "users" WHERE "id" = ?1"#).bind(id).fetch_optional(&mut *books).await?;
    if has_row.is_none() {
        return Ok(());
    }
    sqlx::query(
        r#"UPDATE "users" SET "username" = ?1, "email" = ?2, "passwordHash" = ?3, "twoFactorSecret" = ?4,
                  "isTwoFactorEnabled" = ?5, "updatedAt" = ?6
           WHERE "id" = ?7 AND ("username" IS NOT ?1 OR "email" IS NOT ?2 OR "passwordHash" IS NOT ?3
                  OR "twoFactorSecret" IS NOT ?4 OR "isTwoFactorEnabled" IS NOT ?5)"#,
    )
    .bind(&p.username)
    .bind(&p.email)
    .bind(&p.password_hash)
    .bind(&p.two_factor_secret)
    .bind(i64::from(p.is_two_factor_enabled))
    .bind(now_iso())
    .bind(id)
    .execute(&mut *books)
    .await?;

    let key: Option<(String, String)> =
        sqlx::query_as(r#"SELECT "keyHash","createdAt" FROM "recovery_keys" WHERE "userId" = ?1"#)
            .bind(id)
            .fetch_optional(&mut *dir)
            .await?;
    match key {
        Some((hash, created)) => {
            sqlx::query(
                r#"INSERT INTO "recovery_keys" ("userId","keyHash","createdAt") VALUES (?1,?2,?3)
                   ON CONFLICT ("userId") DO UPDATE SET "keyHash" = excluded."keyHash", "createdAt" = excluded."createdAt""#,
            )
            .bind(id)
            .bind(hash)
            .bind(created)
            .execute(&mut *books)
            .await?;
        }
        None => {
            sqlx::query(r#"DELETE FROM "recovery_keys" WHERE "userId" = ?1"#).bind(id).execute(&mut *books).await?;
        }
    }

    let cutoff: Option<i64> = sqlx::query_scalar(r#"SELECT "validFrom" FROM "session_cutoffs" WHERE "userId" = ?1"#)
        .bind(id)
        .fetch_optional(&mut *dir)
        .await?;
    match cutoff {
        Some(from) => {
            sqlx::query(
                r#"INSERT INTO "session_cutoffs" ("userId","validFrom") VALUES (?1,?2)
                   ON CONFLICT ("userId") DO UPDATE SET "validFrom" = excluded."validFrom""#,
            )
            .bind(id)
            .bind(from)
            .execute(&mut *books)
            .await?;
        }
        None => {
            sqlx::query(r#"DELETE FROM "session_cutoffs" WHERE "userId" = ?1"#).bind(id).execute(&mut *books).await?;
        }
    }
    Ok(())
}

/// Copies the person's sign-in details to `also` (if given) and to the books of every open
/// company, each in its own transaction, after the change was committed in the directory.
/// Best effort: a copy that fails is put right at the next start ([`sync`]); sign-in never
/// reads the copies.
pub async fn copy_out(dir: &Directory, also: Option<&Db>, id: &str) {
    let mut targets: Vec<Db> = dir.books().into_iter().map(|(_, db)| db).collect();
    if let Some(db) = also {
        targets.insert(0, db.clone());
    }
    for books in targets {
        let result: AppResult<()> = async {
            let mut conn = dir.read().acquire().await?;
            let mut btx = books.begin().await?;
            mirror_in(&mut conn, &mut btx, id).await?;
            btx.commit().await?;
            Ok(())
        }
        .await;
        if let Err(e) = result {
            tracing::warn!(person = %id, "could not copy sign-in details to a company's books: {e}");
        }
    }
}

/// A person's place in one company: whether they are switched on there and an Administrator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    pub company_id: String,
    pub active: bool,
    pub admin: bool,
}

/// The open companies whose books have a user record for the person, in the order attached.
pub async fn memberships(dir: &Directory, id: &str) -> AppResult<Vec<Membership>> {
    let mut out = Vec::new();
    for (company_id, books) in dir.books() {
        let row: Option<(i64, Option<String>)> = sqlx::query_as(
            r#"SELECT u."isActive", r."name" FROM "users" u LEFT JOIN "roles" r ON r."id" = u."roleId" WHERE u."id" = ?1"#,
        )
        .bind(id)
        .fetch_optional(books.read())
        .await?;
        if let Some((active, role)) = row {
            out.push(Membership {
                company_id,
                active: active != 0,
                admin: role.as_deref() == Some(app_core::permissions::ADMIN_ROLE),
            });
        }
    }
    Ok(out)
}

/// The company the person opened last, if any.
pub async fn last_company(dir: &Directory, id: &str) -> AppResult<Option<String>> {
    Ok(sqlx::query_scalar::<_, Option<String>>(r#"SELECT "lastCompanyId" FROM "people" WHERE "id" = ?1"#)
        .bind(id)
        .fetch_optional(dir.read())
        .await?
        .flatten())
}

pub async fn set_last_company(dir: &Directory, id: &str, company_id: &str) -> AppResult<()> {
    let mut tx = dir.begin().await?;
    sqlx::query(r#"UPDATE "people" SET "lastCompanyId" = ?1 WHERE "id" = ?2"#)
        .bind(company_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Cancels the person's recovery key and ends their sign-ins everywhere (no company has them
/// switched on any more), in the directory and every copy.
pub async fn end_person(dir: &Directory, also: Option<&Db>, id: &str) -> AppResult<()> {
    let mut tx = dir.begin().await?;
    crate::recovery::revoke_in(&mut tx, id).await?;
    crate::sessions::end_all_in(&mut tx, id).await?;
    tx.commit().await?;
    copy_out(dir, also, id).await;
    Ok(())
}

/// What [`sync`] did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SyncReport {
    /// People found in the books and added to the directory.
    pub added: usize,
    /// People no company knows any more, taken out of the directory.
    pub removed: usize,
    /// Users whose username or email another company's person already has: they can't sign in
    /// until one of the two is renamed (cannot happen with one company).
    pub conflicts: Vec<String>,
}

type BooksUser = (String, String, Option<String>, String, Option<String>, i64, String, String);
/// A user of the books with their recovery key (hash, created) and sign-in cut-off.
type FoundUser = (BooksUser, Option<(String, String)>, Option<i64>);

/// Brings the directory and the books in step (see the module notes). `books` is every
/// company on this PC: a person none of them knows is removed from the directory — unless
/// `complete` is false (a company's books couldn't be opened, so its people would look unknown).
pub async fn sync(dir: &Directory, books: &[&Db], complete: bool) -> AppResult<SyncReport> {
    if books.is_empty() {
        // Without any books every person would look unknown and be removed.
        return Err(AppError::internal("directory sync needs at least one company"));
    }
    let mut report = SyncReport::default();
    let mut dtx = dir.begin().await?;

    let mut known: HashSet<String> = HashSet::new();
    let mut found: Vec<FoundUser> = Vec::new();
    for db in books {
        let mut conn = db.read().acquire().await?;
        let users: Vec<BooksUser> = sqlx::query_as(
            r#"SELECT "id","username","email","passwordHash","twoFactorSecret","isTwoFactorEnabled","createdAt","updatedAt"
               FROM "users" ORDER BY "createdAt", rowid"#,
        )
        .fetch_all(&mut *conn)
        .await?;
        for u in users {
            known.insert(u.0.clone());
            let key: Option<(String, String)> =
                sqlx::query_as(r#"SELECT "keyHash","createdAt" FROM "recovery_keys" WHERE "userId" = ?1"#)
                    .bind(&u.0)
                    .fetch_optional(&mut *conn)
                    .await?;
            let cutoff: Option<i64> =
                sqlx::query_scalar(r#"SELECT "validFrom" FROM "session_cutoffs" WHERE "userId" = ?1"#)
                    .bind(&u.0)
                    .fetch_optional(&mut *conn)
                    .await?;
            found.push((u, key, cutoff));
        }
    }

    // People no company knows any more (a restore replaced the books, say) go first, so the
    // books' own people can take their usernames and emails.
    let everyone: Vec<String> = sqlx::query_scalar(r#"SELECT "id" FROM "people""#).fetch_all(&mut *dtx).await?;
    for id in everyone.iter().filter(|id| complete && !known.contains(*id)) {
        sqlx::query(r#"DELETE FROM "people" WHERE "id" = ?1"#).bind(id).execute(&mut *dtx).await?;
        report.removed += 1;
    }

    for ((id, username, email, hash, secret, two_factor, created, updated), key, cutoff) in &found {
        if find_by_id(&mut dtx, id).await?.is_some() {
            continue;
        }
        let name_taken = find_by_username(&mut dtx, username).await?.is_some();
        let email_taken = match email {
            Some(e) => find_by_email(&mut dtx, e).await?.is_some(),
            None => false,
        };
        if name_taken || email_taken {
            tracing::warn!(user = %username, "a user of the books has a username or email someone else already has");
            report.conflicts.push(username.clone());
            continue;
        }
        sqlx::query(
            r#"INSERT INTO "people" ("id","username","email","passwordHash","twoFactorSecret","isTwoFactorEnabled","createdAt","updatedAt")
               VALUES (?1,?2,?3,?4,?5,?6,?7,?8)"#,
        )
        .bind(id)
        .bind(username)
        .bind(email)
        .bind(hash)
        .bind(secret)
        .bind(two_factor)
        .bind(created)
        .bind(updated)
        .execute(&mut *dtx)
        .await?;
        if let Some((key_hash, key_created)) = key {
            sqlx::query(r#"INSERT INTO "recovery_keys" ("userId","keyHash","createdAt") VALUES (?1,?2,?3)"#)
                .bind(id)
                .bind(key_hash)
                .bind(key_created)
                .execute(&mut *dtx)
                .await?;
        }
        if let Some(from) = cutoff {
            sqlx::query(r#"INSERT INTO "session_cutoffs" ("userId","validFrom") VALUES (?1,?2)"#)
                .bind(id)
                .bind(from)
                .execute(&mut *dtx)
                .await?;
        }
        report.added += 1;
    }

    // Every copy in the books follows the directory.
    for db in books {
        let mut btx = db.begin().await?;
        let ids: Vec<String> = sqlx::query_scalar(r#"SELECT "id" FROM "users""#).fetch_all(&mut *btx).await?;
        for id in &ids {
            mirror_in(&mut dtx, &mut btx, id).await?;
        }
        btx.commit().await?;
    }
    dtx.commit().await?;
    Ok(report)
}

/// A company on this PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Company {
    pub id: String,
    pub name: String,
    /// Relative to the data folder; empty = the data folder itself.
    pub folder: String,
}

/// Registers the books in `folder` (relative to the data folder; '' = the data folder itself)
/// under `name`, or updates the name of the company already registered there. Returns its id.
pub async fn register_company(dir: &Directory, folder: &str, name: &str) -> AppResult<String> {
    let mut tx = dir.begin().await?;
    let existing: Option<(String, String)> =
        sqlx::query_as(r#"SELECT "id","name" FROM "companies" WHERE "folder" = ?1"#)
            .bind(folder)
            .fetch_optional(&mut *tx)
            .await?;
    let id = match existing {
        Some((id, old)) => {
            if old != name {
                sqlx::query(r#"UPDATE "companies" SET "name" = ?1 WHERE "id" = ?2"#)
                    .bind(name)
                    .bind(&id)
                    .execute(&mut *tx)
                    .await?;
            }
            id
        }
        None => {
            let id = app_core::ids::new_id();
            sqlx::query(r#"INSERT INTO "companies" ("id","name","folder","createdAt") VALUES (?1,?2,?3,?4)"#)
                .bind(&id)
                .bind(name)
                .bind(folder)
                .bind(now_iso())
                .execute(&mut *tx)
                .await?;
            id
        }
    };
    tx.commit().await?;
    Ok(id)
}

/// Registers a new company `id` whose books are in `folder`.
pub async fn add_company(dir: &Directory, id: &str, folder: &str, name: &str) -> AppResult<()> {
    let mut tx = dir.begin().await?;
    sqlx::query(r#"INSERT INTO "companies" ("id","name","folder","createdAt") VALUES (?1,?2,?3,?4)"#)
        .bind(id)
        .bind(name)
        .bind(folder)
        .bind(now_iso())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Renames company `id` (its books' company name changed).
pub async fn rename_company(dir: &Directory, id: &str, name: &str) -> AppResult<()> {
    let mut tx = dir.begin().await?;
    sqlx::query(r#"UPDATE "companies" SET "name" = ?1 WHERE "id" = ?2"#).bind(name).bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

/// The companies on this PC, oldest first.
pub async fn companies(dir: &Directory) -> AppResult<Vec<Company>> {
    let rows: Vec<(String, String, String)> =
        sqlx::query_as(r#"SELECT "id","name","folder" FROM "companies" ORDER BY "createdAt", rowid"#)
            .fetch_all(dir.read())
            .await?;
    Ok(rows.into_iter().map(|(id, name, folder)| Company { id, name, folder }).collect())
}

#[cfg(test)]
pub(crate) mod tests;
