//! Users (reference `users.service.ts` and the user-facing parts of `auth.service.ts`).

//!
//! Multiple companies (stage 1): a person's sign-in details live in the [`directory`] and are
//! copied onto their user record here; the role and on / off stay with each company's books.
//! Every change to sign-in details is written to both, the directory first (see its notes).

use crate::directory::{self, Directory, Person};
use crate::password;
use crate::roles::{self, Role};
use app_core::ids::new_id;
use app_core::time::now_iso;
use app_core::{AppError, AppResult};
use database::{Db, Tx};
use serde::Serialize;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};

#[derive(Debug, Clone)]
pub struct User {
    pub id: String,
    pub username: String,
    /// D84: the email the user signs in with (optional for users made before it existed).
    pub email: Option<String>,
    pub password_hash: String,
    pub two_factor_secret: Option<String>,
    pub is_two_factor_enabled: bool,
    pub role_id: Option<String>,
    pub role: Option<Role>,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// A user as the API returns it: the reference's `sanitize()` drops `passwordHash` and
/// `twoFactorSecret` and keeps the eager-loaded `role`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserView {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub is_two_factor_enabled: bool,
    pub role_id: Option<String>,
    pub role: Option<Role>,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl From<User> for UserView {
    fn from(u: User) -> Self {
        UserView {
            id: u.id,
            username: u.username,
            email: u.email,
            is_two_factor_enabled: u.is_two_factor_enabled,
            role_id: u.role_id,
            role: u.role,
            is_active: u.is_active,
            created_at: u.created_at,
            updated_at: u.updated_at,
        }
    }
}

impl User {
    pub fn is_admin(&self) -> bool {
        self.role.as_ref().is_some_and(Role::is_admin)
    }

    /// Admin bypasses every check, as in the reference `PermissionsGuard`.
    pub fn has_permission(&self, permission: &str) -> bool {
        self.is_admin() || self.role.as_ref().is_some_and(|r| r.grants(permission))
    }
}

const COLUMNS: &str = r#""id","username","email","passwordHash","twoFactorSecret","isTwoFactorEnabled","roleId","isActive","createdAt","updatedAt""#;

fn from_row(row: &SqliteRow) -> AppResult<User> {
    Ok(User {
        id: row.try_get("id")?,
        username: row.try_get("username")?,
        email: row.try_get("email")?,
        password_hash: row.try_get("passwordHash")?,
        two_factor_secret: row.try_get("twoFactorSecret")?,
        is_two_factor_enabled: row.try_get::<i64, _>("isTwoFactorEnabled")? != 0,
        role_id: row.try_get("roleId")?,
        role: None,
        is_active: row.try_get::<i64, _>("isActive")? != 0,
        created_at: row.try_get("createdAt")?,
        updated_at: row.try_get("updatedAt")?,
    })
}

async fn with_role(conn: &mut SqliteConnection, mut user: User) -> AppResult<User> {
    if let Some(role_id) = user.role_id.clone() {
        user.role = roles::get(conn, &role_id).await?;
    }
    Ok(user)
}

async fn fetch_one_by(conn: &mut SqliteConnection, column: &'static str, value: &str) -> AppResult<Option<User>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT {COLUMNS} FROM "users" WHERE "{column}" = ?1"#)))
        .bind(value)
        .fetch_optional(&mut *conn)
        .await?;
    match row {
        Some(r) => Ok(Some(with_role(conn, from_row(&r)?).await?)),
        None => Ok(None),
    }
}

pub async fn find_by_id(conn: &mut SqliteConnection, id: &str) -> AppResult<Option<User>> {
    fetch_one_by(conn, "id", id).await
}

pub async fn find_by_username(conn: &mut SqliteConnection, username: &str) -> AppResult<Option<User>> {
    fetch_one_by(conn, "username", username).await
}

/// D84: the user with this email, whatever its letter case.
pub async fn find_by_email(conn: &mut SqliteConnection, email: &str) -> AppResult<Option<User>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT {COLUMNS} FROM "users" WHERE "email" IS NOT NULL AND lower("email") = lower(?1)"#
    )))
    .bind(email.trim())
    .fetch_optional(&mut *conn)
    .await?;
    match row {
        Some(r) => Ok(Some(with_role(conn, from_row(&r)?).await?)),
        None => Ok(None),
    }
}

/// D84: the user someone signs in as, found in the directory by email or username, with this
/// company's role and on / off and the directory's sign-in details. `None` when either the
/// directory or the books don't know them.
pub async fn get_for_sign_in(dir: &Directory, db: &Db, identifier: &str) -> AppResult<Option<User>> {
    match directory::get_for_sign_in(dir, identifier).await? {
        Some(person) => with_person(db, person).await,
        None => Ok(None),
    }
}

/// The signed-in user `id`: the books' record with the directory's sign-in details (they are
/// the ones that count). `None` when either doesn't know them.
pub async fn get_signed_in(dir: &Directory, db: &Db, id: &str) -> AppResult<Option<User>> {
    match directory::get(dir, id).await? {
        Some(person) => with_person(db, person).await,
        None => Ok(None),
    }
}

async fn with_person(db: &Db, person: Person) -> AppResult<Option<User>> {
    let Some(mut user) = get_by_id(db, &person.id).await? else { return Ok(None) };
    person.apply_to(&mut user);
    Ok(Some(user))
}

/// Copies the person's sign-in details to the books, reads their record and commits both,
/// the books first; then copies them to every other company's books.
async fn finish(dir: &Directory, mut dtx: Tx, mut btx: Tx, id: &str) -> AppResult<User> {
    directory::mirror_in(&mut dtx, &mut btx, id).await?;
    let user = require(&mut btx, id).await?;
    btx.commit().await?;
    dtx.commit().await?;
    directory::copy_out(dir, None, id).await;
    Ok(user)
}

async fn email_taken(conn: &mut SqliteConnection, email: &str, except: Option<&str>) -> AppResult<()> {
    if let Some(u) = find_by_email(conn, email).await? {
        if Some(u.id.as_str()) != except {
            return Err(AppError::Conflict(format!("A user with the email {} already exists", email.trim())));
        }
    }
    Ok(())
}

pub async fn get_by_id(db: &Db, id: &str) -> AppResult<Option<User>> {
    let mut conn = db.read().acquire().await?;
    find_by_id(&mut conn, id).await
}

pub async fn get_by_username(db: &Db, username: &str) -> AppResult<Option<User>> {
    let mut conn = db.read().acquire().await?;
    find_by_username(&mut conn, username).await
}

pub(crate) async fn require(conn: &mut SqliteConnection, id: &str) -> AppResult<User> {
    find_by_id(conn, id).await?.ok_or_else(|| AppError::NotFound(format!("User {id} not found")))
}

pub async fn find_all(db: &Db) -> AppResult<Vec<User>> {
    let mut conn = db.read().acquire().await?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT {COLUMNS} FROM "users" ORDER BY "createdAt" ASC, rowid ASC"#
    )))
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        out.push(with_role(&mut conn, from_row(r)?).await?);
    }
    Ok(out)
}

/// Argon2 is deliberately slow; keep it off the async executor threads.
pub async fn hash_password(password: &str) -> AppResult<String> {
    let p = password.to_string();
    tokio::task::spawn_blocking(move || password::hash(&p)).await.map_err(AppError::internal)?
}

pub async fn verify_password(password: &str, stored: &str) -> AppResult<password::Verified> {
    let (p, h) = (password.to_string(), stored.to_string());
    tokio::task::spawn_blocking(move || password::verify(&p, &h)).await.map_err(AppError::internal)
}

pub async fn burn_equivalent_time(password: &str) -> AppResult<()> {
    let p = password.to_string();
    tokio::task::spawn_blocking(move || password::burn_equivalent_time(&p)).await.map_err(AppError::internal)
}

async fn insert(
    conn: &mut SqliteConnection,
    id: &str,
    username: &str,
    email: Option<&str>,
    password_hash: &str,
    role_id: Option<&str>,
) -> AppResult<()> {
    let now = now_iso();
    sqlx::query(
        r#"INSERT INTO "users" ("id","username","email","passwordHash","isTwoFactorEnabled","roleId","isActive","createdAt","updatedAt")
           VALUES (?1,?2,?3,?4,0,?5,1,?6,?6)"#,
    )
    .bind(id)
    .bind(username)
    .bind(email.map(str::trim))
    .bind(password_hash)
    .bind(role_id)
    .bind(&now)
    .execute(conn)
    .await?;
    Ok(())
}

pub struct CreateUser {
    /// Empty = made from the email (D84).
    pub username: String,
    pub email: Option<String>,
    pub password: String,
    pub role_id: Option<String>,
}

/// A 409 when the username is taken in the directory or in these books.
async fn username_free(dtx: &mut Tx, btx: &mut Tx, username: &str, except: Option<&str>) -> AppResult<()> {
    directory::username_free(dtx, username, except).await?;
    if let Some(u) = find_by_username(btx, username).await? {
        if Some(u.id.as_str()) != except {
            return Err(AppError::Conflict(format!("User {username} already exists")));
        }
    }
    Ok(())
}

/// A 409 when the email is taken in the directory or in these books.
async fn email_free(dtx: &mut Tx, btx: &mut Tx, email: &str, except: Option<&str>) -> AppResult<()> {
    directory::email_free(dtx, email, except).await?;
    email_taken(btx, email, except).await
}

pub async fn create_user(dir: &Directory, db: &Db, dto: CreateUser) -> AppResult<User> {
    let hash = hash_password(&dto.password).await?;
    let mut dtx = dir.begin().await?;
    let mut btx = db.begin().await?;
    if let Some(email) = &dto.email {
        email_free(&mut dtx, &mut btx, email, None).await?;
    }
    let username = match (dto.username.trim(), &dto.email) {
        ("", Some(email)) => directory::username_from_email(&mut dtx, email).await?,
        (name, _) => name.to_string(),
    };
    username_free(&mut dtx, &mut btx, &username, None).await?;
    if let Some(role_id) = &dto.role_id {
        roles::find_by_id(&mut btx, role_id).await?;
    }
    let id = new_id();
    directory::insert_in(&mut dtx, &id, &username, dto.email.as_deref(), &hash).await?;
    insert(&mut btx, &id, &username, dto.email.as_deref(), &hash, dto.role_id.as_deref()).await?;
    finish(dir, dtx, btx, &id).await
}

#[derive(Default)]
pub struct UpdateUser {
    pub username: Option<String>,
    /// D84: `Some(None)` removes the email.
    pub email: Option<Option<String>>,
    pub role_id: Option<String>,
    pub is_active: Option<bool>,
}

pub async fn update_user(dir: &Directory, db: &Db, id: &str, dto: UpdateUser) -> AppResult<User> {
    let mut dtx = dir.begin().await?;
    let mut btx = db.begin().await?;
    let user = require(&mut btx, id).await?;

    let currently_active_admin = user.is_admin() && user.is_active;
    let will_be_deactivated = dto.is_active == Some(false);
    let will_lose_admin = dto.role_id.as_ref().is_some_and(|r| Some(r) != user.role_id.as_ref());
    if currently_active_admin && (will_be_deactivated || will_lose_admin) {
        assert_another_active_admin_exists(&mut btx, id).await?;
    }

    let mut username = user.username.clone();
    if let Some(new_name) = dto.username.filter(|n| *n != user.username) {
        username_free(&mut dtx, &mut btx, &new_name, Some(id)).await?;
        username = new_name;
    }
    let mut email = user.email.clone();
    if let Some(new_email) = dto.email {
        if let Some(e) = &new_email {
            email_free(&mut dtx, &mut btx, e, Some(id)).await?;
        }
        email = new_email.map(|e| e.trim().to_string());
    }
    let mut role_id = user.role_id.clone();
    if let Some(r) = dto.role_id {
        roles::find_by_id(&mut btx, &r).await?;
        role_id = Some(r);
    }
    let is_active = dto.is_active.unwrap_or(user.is_active);

    if username != user.username || email != user.email || role_id != user.role_id || is_active != user.is_active {
        sqlx::query(
            r#"UPDATE "users" SET "username" = ?1, "roleId" = ?2, "isActive" = ?3, "updatedAt" = ?4, "email" = ?6 WHERE "id" = ?5"#,
        )
        .bind(&username)
        .bind(&role_id)
        .bind(i64::from(is_active))
        .bind(now_iso())
        .bind(id)
        .bind(&email)
        .execute(&mut *btx)
        .await?;
    }
    if let Some(person) = directory::find_by_id(&mut dtx, id).await? {
        if person.username != username || person.email != email {
            directory::set_names_in(&mut dtx, id, &username, email.as_deref()).await?;
        }
    }
    let updated = finish(dir, dtx, btx, id).await?;
    // D49 / D52: switching a user off also cancels their recovery key (so turning them on again
    // later does not bring back a key that may have left with them) and ends their sign-ins —
    // once no company has them switched on any more (D95: another company's work goes on).
    if user.is_active && !is_active {
        let elsewhere = directory::memberships(dir, id).await?.iter().any(|m| m.active);
        if !elsewhere {
            directory::end_person(dir, Some(db), id).await?;
            return require(&mut *db.read().acquire().await?, id).await;
        }
    }
    Ok(updated)
}

async fn assert_another_active_admin_exists(conn: &mut SqliteConnection, exclude_user_id: &str) -> AppResult<()> {
    let count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM "users" u JOIN "roles" r ON u."roleId" = r."id"
           WHERE r."name" = 'Admin' AND u."isActive" = 1 AND u."id" <> ?1"#,
    )
    .bind(exclude_user_id)
    .fetch_one(conn)
    .await?;
    if count == 0 {
        return Err(AppError::bad_request("Cannot remove or deactivate the last active Admin"));
    }
    Ok(())
}

pub async fn reset_password(dir: &Directory, db: &Db, id: &str, new_password: &str) -> AppResult<User> {
    // Reference order: the user must exist before the password is hashed.
    {
        let mut conn = db.read().acquire().await?;
        require(&mut conn, id).await?;
    }
    let hash = hash_password(new_password).await?;
    let mut dtx = dir.begin().await?;
    let mut btx = db.begin().await?;
    require(&mut btx, id).await?;
    directory::set_password_hash_in(&mut dtx, id, &hash).await?;
    set_password_hash_in(&mut btx, id, &hash).await?;
    for conn in [&mut dtx, &mut btx] {
        // D49: an administrator's reset cancels the user's recovery key (it may be why the reset
        // was needed, e.g. a leaked printout); the user makes a new one under File.
        crate::recovery::revoke_in(conn, id).await?;
        // D52: whoever was signed in as this user is signed out.
        crate::sessions::end_all_in(conn, id).await?;
    }
    finish(dir, dtx, btx, id).await
}

pub(crate) async fn set_password_hash_in(conn: &mut SqliteConnection, id: &str, hash: &str) -> AppResult<()> {
    sqlx::query(r#"UPDATE "users" SET "passwordHash" = ?1, "updatedAt" = ?2 WHERE "id" = ?3"#)
        .bind(hash)
        .bind(now_iso())
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Replaces a legacy bcrypt hash with Argon2id after a successful login.
pub async fn upgrade_password_hash(dir: &Directory, db: &Db, id: &str, password: &str) -> AppResult<()> {
    let hash = hash_password(password).await?;
    let mut dtx = dir.begin().await?;
    let mut btx = db.begin().await?;
    directory::set_password_hash_in(&mut dtx, id, &hash).await?;
    set_password_hash_in(&mut btx, id, &hash).await?;
    finish(dir, dtx, btx, id).await?;
    Ok(())
}

pub async fn reset_two_factor(dir: &Directory, db: &Db, id: &str) -> AppResult<User> {
    let mut dtx = dir.begin().await?;
    let mut btx = db.begin().await?;
    require(&mut btx, id).await?;
    sqlx::query(
        r#"UPDATE "users" SET "isTwoFactorEnabled" = 0, "twoFactorSecret" = NULL, "updatedAt" = ?1 WHERE "id" = ?2"#,
    )
    .bind(now_iso())
    .bind(id)
    .execute(&mut *btx)
    .await?;
    directory::set_two_factor_secret_in(&mut dtx, id, None).await?;
    directory::set_two_factor_enabled_in(&mut dtx, id, false).await?;
    // D52: sessions made with the old second factor end too.
    for conn in [&mut dtx, &mut btx] {
        crate::sessions::end_all_in(conn, id).await?;
    }
    finish(dir, dtx, btx, id).await
}

/// Rewrites the stored two-step sign-in secrets in `"users"` in one transaction: `f(id, stored)`
/// gives the new value, or `None` to keep it (sealing them, or moving them to another key after a
/// restore). `updatedAt` is left alone: the person changed nothing. Returns how many changed.
pub async fn rewrite_two_factor_secrets(
    db: &Db,
    f: impl Fn(&str, &str) -> AppResult<Option<String>>,
) -> AppResult<usize> {
    let mut tx = db.begin().await?;
    let rows: Vec<(String, String)> =
        sqlx::query_as(r#"SELECT "id", "twoFactorSecret" FROM "users" WHERE "twoFactorSecret" IS NOT NULL"#)
            .fetch_all(&mut *tx)
            .await?;
    let mut changed = 0;
    for (id, stored) in rows {
        if let Some(new) = f(&id, &stored)? {
            sqlx::query(r#"UPDATE "users" SET "twoFactorSecret" = ?1 WHERE "id" = ?2"#)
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

pub async fn set_two_factor_secret(dir: &Directory, db: &Db, id: &str, secret: &str) -> AppResult<()> {
    let mut dtx = dir.begin().await?;
    let mut btx = db.begin().await?;
    directory::set_two_factor_secret_in(&mut dtx, id, Some(secret)).await?;
    sqlx::query(r#"UPDATE "users" SET "twoFactorSecret" = ?1, "updatedAt" = ?2 WHERE "id" = ?3"#)
        .bind(secret)
        .bind(now_iso())
        .bind(id)
        .execute(&mut *btx)
        .await?;
    finish(dir, dtx, btx, id).await?;
    Ok(())
}

pub async fn enable_two_factor(dir: &Directory, db: &Db, id: &str) -> AppResult<()> {
    let mut dtx = dir.begin().await?;
    let mut btx = db.begin().await?;
    directory::set_two_factor_enabled_in(&mut dtx, id, true).await?;
    sqlx::query(r#"UPDATE "users" SET "isTwoFactorEnabled" = 1, "updatedAt" = ?1 WHERE "id" = ?2"#)
        .bind(now_iso())
        .bind(id)
        .execute(&mut *btx)
        .await?;
    finish(dir, dtx, btx, id).await?;
    Ok(())
}

/// D95: gives a person who is already in the directory a user record in these books, with
/// `role_id` and switched on; their sign-in details are copied from the directory.
pub async fn add_member(dir: &Directory, db: &Db, person_id: &str, role_id: Option<&str>) -> AppResult<User> {
    let mut dtx = dir.begin().await?;
    let mut btx = db.begin().await?;
    let person = directory::require_in(&mut dtx, person_id).await?;
    if find_by_id(&mut btx, person_id).await?.is_some() {
        return Err(AppError::Conflict(format!("{} is already a user of this company", person.username)));
    }
    username_free(&mut dtx, &mut btx, &person.username, Some(person_id)).await?;
    if let Some(e) = &person.email {
        email_free(&mut dtx, &mut btx, e, Some(person_id)).await?;
    }
    if let Some(r) = role_id {
        roles::find_by_id(&mut btx, r).await?;
    }
    insert(&mut btx, person_id, &person.username, person.email.as_deref(), &person.password_hash, role_id).await?;
    finish(dir, dtx, btx, person_id).await
}

/// First-run admin (reference `AuthService.onModuleInit`): creates `username` with the Admin
/// role unless that username already exists. Returns whether a user was created.
pub async fn bootstrap_admin(dir: &Directory, db: &Db, username: &str, password: &str) -> AppResult<bool> {
    let in_directory = {
        let mut conn = dir.read().acquire().await?;
        directory::find_by_username(&mut conn, username).await?.is_some()
    };
    if in_directory || get_by_username(db, username).await?.is_some() {
        return Ok(false);
    }
    let hash = hash_password(password).await?;
    let mut dtx = dir.begin().await?;
    let mut btx = db.begin().await?;
    if directory::find_by_username(&mut dtx, username).await?.is_some()
        || find_by_username(&mut btx, username).await?.is_some()
    {
        return Ok(false);
    }
    let admin = roles::find_by_name(&mut btx, app_core::permissions::ADMIN_ROLE).await?;
    let id = new_id();
    directory::insert_in(&mut dtx, &id, username, None, &hash).await?;
    insert(&mut btx, &id, username, None, &hash, admin.as_ref().map(|r| r.id.as_str())).await?;
    finish(dir, dtx, btx, &id).await?;
    Ok(true)
}

/// Whether these books have any users (D20: a fresh install gets the default chart).
pub async fn any_users(db: &Db) -> AppResult<bool> {
    let n: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "users""#).fetch_one(db.read()).await?;
    Ok(n > 0)
}

/// First-run setup (D17): creates the first user with the Admin role, but only while nobody
/// exists yet, in the directory or the books. The checks and the inserts share the writer
/// transactions, so two simultaneous requests cannot both succeed. Returns the new user, or
/// `None` if someone exists.
pub async fn create_first_admin(
    dir: &Directory,
    db: &Db,
    username: &str,
    email: Option<&str>,
    password: &str,
) -> AppResult<Option<User>> {
    if directory::any_people(dir).await? || any_users(db).await? {
        return Ok(None);
    }
    let hash = hash_password(password).await?;
    let mut dtx = dir.begin().await?;
    let mut btx = db.begin().await?;
    let people: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "people""#).fetch_one(&mut *dtx).await?;
    let users: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "users""#).fetch_one(&mut *btx).await?;
    if people > 0 || users > 0 {
        return Ok(None);
    }
    let admin = roles::find_by_name(&mut btx, app_core::permissions::ADMIN_ROLE)
        .await?
        .ok_or_else(|| AppError::internal("Admin role missing"))?;
    let username = match (username.trim(), email) {
        ("", Some(e)) => directory::username_from_email(&mut dtx, e).await?,
        (name, _) => name.to_string(),
    };
    let id = new_id();
    directory::insert_in(&mut dtx, &id, &username, email, &hash).await?;
    insert(&mut btx, &id, &username, email, &hash, Some(admin.id.as_str())).await?;
    finish(dir, dtx, btx, &id).await.map(Some)
}

#[cfg(test)]
mod tests;
