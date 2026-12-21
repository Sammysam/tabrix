use super::*;
use crate::password::{self, Verified};
use crate::users;

/// A directory and one company's books in `path`, as the server opens them.
pub(crate) async fn open(path: &Path) -> AppResult<(Directory, Db)> {
    let people = Directory::open(&path.join(FILE_NAME)).await?;
    let db = Db::open(&path.join("t.db")).await?;
    people.attach("first", db.clone());
    Ok((people, db))
}

fn matches(password: &str, hash: &str) -> bool {
    matches!(password::verify(password, hash), Verified::Match { .. })
}

async fn books_hash(db: &Db, username: &str) -> AppResult<String> {
    Ok(users::get_by_username(db, username).await?.map(|u| u.password_hash).unwrap_or_default())
}

#[tokio::test]
async fn the_first_start_after_updating_brings_the_books_people_in() -> AppResult<()> {
    // Books made before the directory existed: their users are only in the books.
    let old = tempfile::tempdir().map_err(AppError::internal)?;
    let (scratch, db) = open(old.path()).await?;
    let owner = users::create_first_admin(&scratch, &db, "owner", Some("owner@example.com"), "owner-pass")
        .await?
        .ok_or_else(|| AppError::internal("none"))?;
    let key = crate::recovery::issue(&scratch, &db, &owner.id).await?;
    let mut tx = db.begin().await?;
    crate::sessions::end_all_in(&mut tx, &owner.id).await?;
    tx.commit().await?;
    scratch.close().await;

    let fresh = tempfile::tempdir().map_err(AppError::internal)?;
    let people = Directory::open(&fresh.path().join(FILE_NAME)).await?;
    assert!(!any_people(&people).await?);
    let report = sync(&people, &[&db], true).await?;
    assert_eq!(report, SyncReport { added: 1, removed: 0, conflicts: vec![] });

    // Same person, same id, same password, recovery key and sign-in cut-off; by email too.
    let p = get_for_sign_in(&people, "OWNER@example.com").await?.ok_or_else(|| AppError::internal("none"))?;
    assert_eq!(p.id, owner.id);
    assert!(matches("owner-pass", &p.password_hash));
    let (u, _) = crate::recovery::reset_with_key(&people, "owner", &key, "new-pass")
        .await?
        .ok_or_else(|| AppError::internal("the key came along"))?;
    assert!(matches("new-pass", &u.password_hash));
    assert!(!crate::sessions::still_valid(&people, &owner.id, 0).await?, "the cut-off came along");

    // A second start changes nothing.
    assert_eq!(sync(&people, &[&db], true).await?, SyncReport::default());
    Ok(())
}

#[tokio::test]
async fn restored_books_replace_the_people_of_the_books_they_replaced() -> AppResult<()> {
    let here = tempfile::tempdir().map_err(AppError::internal)?;
    let (people, db) = open(here.path()).await?;
    let mine = users::create_first_admin(&people, &db, "owner", None, "mine")
        .await?
        .ok_or_else(|| AppError::internal("none"))?;

    // A backup from another PC: also an "owner", but another person.
    let other = tempfile::tempdir().map_err(AppError::internal)?;
    let (their_people, restored) = open(other.path()).await?;
    let theirs = users::create_first_admin(&their_people, &restored, "owner", None, "theirs")
        .await?
        .ok_or_else(|| AppError::internal("none"))?;
    users::create_user(
        &their_people,
        &restored,
        users::CreateUser { username: "clerk".into(), email: None, password: "clerk-pass".into(), role_id: None },
    )
    .await?;

    let report = sync(&people, &[&restored], true).await?;
    assert_eq!(report, SyncReport { added: 2, removed: 1, conflicts: vec![] });
    assert!(get(&people, &mine.id).await?.is_none(), "nobody's books know the old owner now");
    let p = get_for_sign_in(&people, "owner").await?.ok_or_else(|| AppError::internal("none"))?;
    assert_eq!(p.id, theirs.id);
    assert!(matches("theirs", &p.password_hash));
    assert!(get_for_sign_in(&people, "clerk").await?.is_some());
    Ok(())
}

#[tokio::test]
async fn the_directory_counts_and_the_books_copy_follows_it() -> AppResult<()> {
    let here = tempfile::tempdir().map_err(AppError::internal)?;
    let (people, db) = open(here.path()).await?;
    let owner = users::create_first_admin(&people, &db, "owner", None, "first")
        .await?
        .ok_or_else(|| AppError::internal("none"))?;

    // Every change lands in both.
    users::reset_password(&people, &db, &owner.id, "second").await?;
    assert!(matches("second", &books_hash(&db, "owner").await?));
    users::update_user(
        &people,
        &db,
        &owner.id,
        users::UpdateUser { email: Some(Some("boss@example.com".into())), ..Default::default() },
    )
    .await?;
    assert!(get_for_sign_in(&people, "boss@example.com").await?.is_some());
    assert_eq!(users::get_by_id(&db, &owner.id).await?.and_then(|u| u.email).as_deref(), Some("boss@example.com"));

    // A copy that fell behind (or was edited by hand) doesn't decide how anyone signs in…
    let stale = password::hash("stale")?;
    sqlx::query(r#"UPDATE "users" SET "passwordHash" = ?1 WHERE "id" = ?2"#)
        .bind(&stale)
        .bind(&owner.id)
        .execute(db.write())
        .await?;
    let u = users::get_for_sign_in(&people, &db, "owner").await?.ok_or_else(|| AppError::internal("none"))?;
    assert!(matches("second", &u.password_hash));
    assert!(u.is_admin(), "the role still comes from the books");
    // …and the next start puts it right.
    sync(&people, &[&db], true).await?;
    assert!(matches("second", &books_hash(&db, "owner").await?));
    Ok(())
}

#[tokio::test]
async fn a_user_switched_off_in_the_books_keeps_their_record_but_cannot_sign_in() -> AppResult<()> {
    let here = tempfile::tempdir().map_err(AppError::internal)?;
    let (people, db) = open(here.path()).await?;
    users::create_first_admin(&people, &db, "owner", None, "owner-pass").await?;
    let clerk = users::create_user(
        &people,
        &db,
        users::CreateUser {
            username: String::new(),
            email: Some("clerk@example.com".into()),
            password: "clerk-pass".into(),
            role_id: None,
        },
    )
    .await?;
    assert_eq!(clerk.username, "clerk", "made from the email, as before");
    let key = crate::recovery::issue(&people, &db, &clerk.id).await?;
    users::update_user(&people, &db, &clerk.id, users::UpdateUser { is_active: Some(false), ..Default::default() })
        .await?;

    let u =
        users::get_for_sign_in(&people, &db, "clerk@example.com").await?.ok_or_else(|| AppError::internal("none"))?;
    assert!(!u.is_active);
    assert!(crate::recovery::created_at(&people, &clerk.id).await?.is_none(), "the key was cancelled");
    assert!(crate::recovery::person_for_key(&people, &key).await?.is_none());
    // Still known to the books, so a restart keeps them in the directory.
    assert_eq!(sync(&people, &[&db], true).await?, SyncReport::default());
    Ok(())
}

#[tokio::test]
async fn names_stay_unique_across_the_directory_and_the_books() -> AppResult<()> {
    let here = tempfile::tempdir().map_err(AppError::internal)?;
    let (people, db) = open(here.path()).await?;
    users::create_first_admin(&people, &db, "owner", Some("owner@example.com"), "owner-pass").await?;
    let same_name = users::create_user(
        &people,
        &db,
        users::CreateUser { username: "owner".into(), email: None, password: "x-password".into(), role_id: None },
    )
    .await;
    assert!(matches!(same_name, Err(AppError::Conflict(m)) if m == "User owner already exists"));
    let same_email = users::create_user(
        &people,
        &db,
        users::CreateUser {
            username: "other".into(),
            email: Some("Owner@Example.com".into()),
            password: "x-password".into(),
            role_id: None,
        },
    )
    .await;
    assert!(matches!(same_email, Err(AppError::Conflict(m)) if m.contains("already exists")));
    // A refused user is in neither.
    assert!(get_for_sign_in(&people, "other").await?.is_none());
    assert!(users::get_by_username(&db, "other").await?.is_none());
    Ok(())
}

#[tokio::test]
async fn sync_needs_a_company_and_companies_are_registered_once() -> AppResult<()> {
    let here = tempfile::tempdir().map_err(AppError::internal)?;
    let (people, db) = open(here.path()).await?;
    users::create_first_admin(&people, &db, "owner", None, "owner-pass").await?;
    assert!(sync(&people, &[], true).await.is_err());
    assert!(any_people(&people).await?, "nobody was removed");

    let id = register_company(&people, "", "Example Trading LLC").await?;
    assert_eq!(register_company(&people, "", "Example Trading Inc").await?, id);
    let all = companies(&people).await?;
    assert_eq!(all, vec![Company { id, name: "Example Trading Inc".into(), folder: String::new() }]);
    Ok(())
}
