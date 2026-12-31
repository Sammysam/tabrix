use crate::create::{create_backup, remove_partials};
use crate::keys::{self, Kek};
use crate::restore::{apply_pending_restore, stage_restore, verify_backup, BackupKey};
use crate::schedule;
use crate::{BackupError, BackupResult};
use database::Db;
use documents::{FileStore, StorageKey};
use std::fs;
use std::path::Path;

const PASSWORD: &str = "office backup 2026";

struct Install {
    dir: tempfile::TempDir,
    db: Db,
    files: FileStore,
}

impl Install {
    fn data(&self) -> &Path {
        self.dir.path()
    }

    fn company(&self) -> crate::Company {
        crate::Company::installation(self.data())
    }
}

async fn install() -> BackupResult<Install> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("accounting.db")).await?;
    let raw =
        app_core::secrets::load_or_create(&dir.path().join("secrets").join(app_core::secrets::STORAGE_KEY_FILE), 32)?;
    let key = StorageKey::from_bytes(&raw).map_err(|e| BackupError::Refused(e.to_string()))?;
    let files = FileStore::new(dir.path().join("files"), key);
    Ok(Install { dir, db, files })
}

async fn add_employee_with_document(i: &Install, code: &str) -> BackupResult<String> {
    let e = employees::records::create(
        &i.db,
        employees::records::EmployeeFields {
            employee_id: Some(code.into()),
            name: Some(format!("Person {code}")),
            ..Default::default()
        },
    )
    .await?;
    employees::docs::add(
        &i.db,
        &i.files,
        &e.id,
        employees::docs::DocFields { title: Some("Contract".into()), ..Default::default() },
        Some(employees::Upload {
            original_name: "contract.pdf".into(),
            mime_type: "application/pdf".into(),
            bytes: format!("%PDF-1.4 contract of {code}").into_bytes(),
        }),
        &employees::Actor::default(),
    )
    .await?;
    Ok(e.id)
}

async fn count(db: &Db, table: &str) -> BackupResult<i64> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM \"{table}\"")))
        .fetch_one(db.read())
        .await?)
}

#[tokio::test]
async fn a_backup_restores_on_a_new_pc_with_only_the_password() -> BackupResult<()> {
    let old = install().await?;
    let emp = add_employee_with_document(&old, "CEN-001").await?;
    let kek = Kek::from_new_password(PASSWORD)?;
    keys::save(&old.data().join("secrets"), &kek)?;
    let dest = tempfile::tempdir()?;
    let info = create_backup(&old.db, &old.company(), dest.path(), &kek).await?;
    assert_eq!(info.files, 2, "the document and its content-type sidecar");
    assert!(info.missing_files.is_empty());
    let raw = fs::read(&info.file)?;
    assert_eq!(&raw[..4], b"QBAK");
    assert!(!raw.windows(8).any(|w| w == b"CEN-001\0" || w == b"Person C"), "no plaintext in the backup");
    assert!(fs::read_dir(dest.path())?.flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".partial")));

    // A new PC: different DPAPI key store, empty data folder, only the file and the password.
    let new_pc = tempfile::tempdir()?;
    let wrong = stage_restore(
        Path::new(&info.file),
        &BackupKey::Password("not the password".into()),
        &crate::Company::installation(new_pc.path()),
    )
    .await;
    assert!(matches!(wrong, Err(BackupError::Key(keys::KeyError::WrongPassword))));
    let manifest = stage_restore(
        Path::new(&info.file),
        &BackupKey::Password(PASSWORD.into()),
        &crate::Company::installation(new_pc.path()),
    )
    .await?;
    assert_eq!(manifest.counts.get("employees"), Some(&1));
    assert!(apply_pending_restore(new_pc.path())?.is_some());
    assert!(apply_pending_restore(new_pc.path())?.is_none(), "applies once");

    let db = Db::open(&new_pc.path().join("accounting.db")).await?;
    assert_eq!(count(&db, "employee_documents").await?, 1);
    let raw = app_core::secrets::load_or_create(
        &new_pc.path().join("secrets").join(app_core::secrets::STORAGE_KEY_FILE),
        32,
    )?;
    let store = FileStore::new(
        new_pc.path().join("files"),
        StorageKey::from_bytes(&raw).map_err(|e| BackupError::Refused(e.to_string()))?,
    );
    let doc =
        employees::docs::list(&db, &emp).await?.into_iter().next().ok_or_else(|| BackupError::Refused("doc".into()))?;
    assert_eq!(
        store.get(&doc.file_key)?.bytes,
        b"%PDF-1.4 contract of CEN-001",
        "documents decrypt with the restored key"
    );
    Ok(())
}

#[tokio::test]
async fn restore_replaces_live_data_and_keeps_the_old_copy() -> BackupResult<()> {
    let i = install().await?;
    add_employee_with_document(&i, "CEN-001").await?;
    let kek = Kek::from_new_password(PASSWORD)?;
    let dest = tempfile::tempdir()?;
    let info = create_backup(&i.db, &i.company(), dest.path(), &kek).await?;
    add_employee_with_document(&i, "CEN-002").await?;
    assert_eq!(count(&i.db, "employees").await?, 2);

    stage_restore(Path::new(&info.file), &BackupKey::Kek(kek.clone()), &crate::Company::installation(i.data())).await?;
    i.db.close().await;
    let previous = apply_pending_restore(i.data())?.ok_or_else(|| BackupError::Refused("not applied".into()))?;
    let db = Db::open(&i.data().join("accounting.db")).await?;
    assert_eq!(count(&db, "employees").await?, 1, "back to the backup's state");
    assert!(previous.join("accounting.db").exists(), "the replaced database is kept");
    Ok(())
}

#[tokio::test]
async fn damaged_backups_are_refused_and_nothing_is_staged() -> BackupResult<()> {
    let i = install().await?;
    add_employee_with_document(&i, "CEN-001").await?;
    let kek = Kek::from_new_password(PASSWORD)?;
    let dest = tempfile::tempdir()?;
    let info = create_backup(&i.db, &i.company(), dest.path(), &kek).await?;
    let mut bytes = fs::read(&info.file)?;
    let n = bytes.len();
    bytes[n - 40] ^= 0x55;
    let bad = dest.path().join("bad.qbak");
    fs::write(&bad, &bytes)?;
    assert!(verify_backup(&bad, &BackupKey::Kek(kek.clone())).await.is_err());
    let cut = dest.path().join("cut.qbak");
    fs::write(&cut, &bytes[..n / 2])?;
    assert!(verify_backup(&cut, &BackupKey::Kek(kek.clone())).await.is_err());
    let target = tempfile::tempdir()?;
    assert!(stage_restore(&bad, &BackupKey::Kek(kek.clone()), &crate::Company::installation(target.path()))
        .await
        .is_err());
    assert!(!target.path().join(crate::restore::STAGING_DIR).exists());
    assert!(apply_pending_restore(target.path())?.is_none());
    Ok(())
}

#[tokio::test]
async fn interrupted_backups_and_restores_recover() -> BackupResult<()> {
    let i = install().await?;
    add_employee_with_document(&i, "CEN-001").await?;
    let kek = Kek::from_new_password(PASSWORD)?;
    let dest = tempfile::tempdir()?;
    fs::write(dest.path().join("cenango-accounting-20260101-000000.qbak.partial"), b"half")?;
    let info = create_backup(&i.db, &i.company(), dest.path(), &kek).await?;
    assert_eq!(remove_partials(dest.path(), &i.company())?, 0, "the stale partial was removed by the backup run");

    // Simulate a crash half-way through the swap: marker written, database already moved.
    let target = tempfile::tempdir()?;
    stage_restore(Path::new(&info.file), &BackupKey::Kek(kek.clone()), &crate::Company::installation(target.path()))
        .await?;
    let staging = target.path().join(crate::restore::STAGING_DIR);
    fs::write(staging.join("APPLYING"), "pre-restore-crash")?;
    fs::rename(staging.join("accounting.db"), target.path().join("accounting.db"))?;
    let previous = apply_pending_restore(target.path())?;
    assert_eq!(previous.as_deref(), Some(target.path().join("pre-restore-crash").as_path()));
    let db = Db::open(&target.path().join("accounting.db")).await?;
    assert_eq!(count(&db, "employees").await?, 1);
    assert!(target.path().join("files").exists(), "the rest of the swap was completed");
    Ok(())
}

#[tokio::test]
async fn scheduled_backups_need_a_password_and_keep_the_newest() -> BackupResult<()> {
    let i = install().await?;
    let dest = tempfile::tempdir()?;
    schedule::save_settings(
        i.data(),
        &schedule::Settings {
            enabled: true,
            folder: Some(dest.path().to_string_lossy().into()),
            keep: 2,
            every_days: 1,
        },
    )?;
    assert!(matches!(schedule::run_if_due(&i.db, &i.company()).await, Some(Err(_))), "no password yet");
    assert!(schedule::load_status(i.data()).last_error.is_some());
    keys::save(&i.data().join("secrets"), &Kek::from_new_password(PASSWORD)?)?;
    assert!(matches!(schedule::run_if_due(&i.db, &i.company()).await, Some(Ok(_))));
    assert!(schedule::run_if_due(&i.db, &i.company()).await.is_none(), "not due again within a day");
    let dir = dest.path().join(schedule::SCHEDULED_DIR);
    let made: Vec<_> = fs::read_dir(&dir)?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert!(made.iter().all(|n| n.starts_with("Tabrix-backup-")), "{made:?}");
    // Copies made before D76 and D90 carry the old names and are still pruned, oldest first.
    fs::write(dir.join("cenango-accounting-20200101-000000.qbak"), b"old")?;
    fs::write(dir.join("TallyCheck-backup-20200102-000000.qbak"), b"old")?;
    fs::write(dir.join("my-own-copy.qbak"), b"keep me")?;
    let removed = schedule::prune(&dir, 2, &i.company())?;
    assert_eq!(removed.len(), 1);
    assert!(dir.join("my-own-copy.qbak").exists(), "files made by hand are never deleted");
    assert!(!dir.join("cenango-accounting-20200101-000000.qbak").exists(), "oldest goes first");
    Ok(())
}

/// D95: two companies backing up into the same folder. Each company's files carry their own
/// names, each keeps its own number of copies, and neither removes the other's (nor its
/// half-written file).
#[tokio::test]
async fn companies_sharing_a_backup_folder_keep_their_own_copies() -> BackupResult<()> {
    let first = install().await?;
    let other_home = tempfile::tempdir()?;
    let other_db = Db::open(&other_home.path().join("accounting.db")).await?;
    let other = crate::Company {
        home: other_home.path().to_path_buf(),
        storage_key_dir: first.data().join("secrets"),
        tag: "4a090d90".into(),
    };
    let shared = tempfile::tempdir()?;
    for (home, keep) in [(first.data(), 3), (other.home.as_path(), 1)] {
        schedule::save_settings(
            home,
            &schedule::Settings {
                enabled: true,
                folder: Some(shared.path().to_string_lossy().into()),
                keep,
                every_days: 1,
            },
        )?;
    }
    // Each company has its own backup password.
    keys::save(&first.company().secrets(), &Kek::from_new_password(PASSWORD)?)?;
    keys::save(&other.secrets(), &Kek::from_new_password("another company 2026")?)?;
    let dir = shared.path().join(schedule::SCHEDULED_DIR);
    fs::create_dir_all(&dir)?;
    // Older copies of both, and a half-written one of the first company.
    fs::write(dir.join("Tabrix-backup-20200101-000000.qbak"), b"old")?;
    fs::write(dir.join("Tabrix-4a090d90-backup-20200101-000000.qbak"), b"old")?;
    fs::write(dir.join("Tabrix-4a090d90-backup-20200102-000000.qbak"), b"old")?;
    fs::write(dir.join("Tabrix-backup-20200103-000000.qbak.partial"), b"half")?;

    let made =
        schedule::run_if_due(&other_db, &other).await.ok_or_else(|| BackupError::Refused("not due".into()))??;
    assert!(Path::new(&made.file)
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("Tabrix-4a090d90-backup-")));
    let names = || -> std::io::Result<Vec<String>> {
        let mut v: Vec<String> =
            fs::read_dir(&dir)?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        v.sort();
        Ok(v)
    };
    let after_other = names()?;
    assert!(after_other.contains(&"Tabrix-backup-20200101-000000.qbak".to_string()), "the first company's copy stays");
    assert!(
        after_other.contains(&"Tabrix-backup-20200103-000000.qbak.partial".to_string()),
        "and its half-written one"
    );
    assert_eq!(after_other.iter().filter(|n| n.starts_with("Tabrix-4a090d90-")).count(), 1, "{after_other:?}");

    schedule::run_if_due(&first.db, &first.company()).await.ok_or_else(|| BackupError::Refused("not due".into()))??;
    let after_first = names()?;
    assert_eq!(
        after_first.iter().filter(|n| n.starts_with("Tabrix-4a090d90-")).count(),
        1,
        "the other company's copy stays"
    );
    assert_eq!(after_first.iter().filter(|n| n.starts_with("Tabrix-backup-") && n.ends_with(".qbak")).count(), 2);
    assert!(!after_first.iter().any(|n| n.ends_with(".partial")), "its own half-written file is cleared");
    // The other company's settings and status are its own.
    assert!(schedule::load_status(other_home.path()).last_success_at.is_some());
    assert_eq!(schedule::load_settings(other_home.path()).keep, 1);
    Ok(())
}

/// D95: the file-encryption key is shared by every company on a PC, so a backup from another PC
/// keeps this PC's key: its files are re-encrypted with it, and the key file is not replaced.
#[tokio::test]
async fn files_from_another_pc_are_re_encrypted_with_this_pcs_key() -> BackupResult<()> {
    let old = install().await?;
    let emp = add_employee_with_document(&old, "CEN-001").await?;
    // A user with two-step sign-in, its secret sealed with the old PC's key.
    let old_key = app_core::secrets::load(&old.data().join("secrets").join(app_core::secrets::STORAGE_KEY_FILE))?
        .ok_or_else(|| BackupError::Refused("key".into()))?;
    let old_key = StorageKey::from_bytes(&old_key).map_err(|e| BackupError::Refused(e.to_string()))?;
    let user = "6f1c2a0e-2222-4c3d-9e8f-000000000003";
    let sealed = documents::seal_text("JBSWY3DPEHPK3PXP", &old_key, &documents::two_factor_context(user))
        .map_err(|e| BackupError::Refused(e.to_string()))?;
    sqlx::query(
        r#"INSERT INTO "users" ("id","username","passwordHash","isActive","twoFactorSecret","isTwoFactorEnabled")
           VALUES (?1,'with-2fa','x',1,?2,1)"#,
    )
    .bind(user)
    .bind(&sealed)
    .execute(old.db.write())
    .await?;
    let kek = Kek::from_new_password(PASSWORD)?;
    let dest = tempfile::tempdir()?;
    let info = create_backup(&old.db, &old.company(), dest.path(), &kek).await?;

    // This PC already has its own key (another company's files use it).
    let here = install().await?;
    let key_file = here.data().join("secrets").join(app_core::secrets::STORAGE_KEY_FILE);
    let ours = app_core::secrets::load(&key_file)?.ok_or_else(|| BackupError::Refused("key".into()))?;
    let theirs = app_core::secrets::load(&old.data().join("secrets").join(app_core::secrets::STORAGE_KEY_FILE))?;
    assert_ne!(Some(ours.clone()), theirs, "two PCs, two keys");
    here.db.close().await;
    stage_restore(Path::new(&info.file), &BackupKey::Password(PASSWORD.into()), &here.company()).await?;
    apply_pending_restore(here.data())?.ok_or_else(|| BackupError::Refused("not applied".into()))?;
    assert_eq!(app_core::secrets::load(&key_file)?, Some(ours.clone()), "this PC's key is kept");

    let db = Db::open(&here.data().join("accounting.db")).await?;
    let store = FileStore::new(
        here.data().join("files"),
        StorageKey::from_bytes(&ours).map_err(|e| BackupError::Refused(e.to_string()))?,
    );
    let doc =
        employees::docs::list(&db, &emp).await?.into_iter().next().ok_or_else(|| BackupError::Refused("doc".into()))?;
    assert_eq!(store.get(&doc.file_key)?.bytes, b"%PDF-1.4 contract of CEN-001", "opens with this PC's key");
    let moved: String = sqlx::query_scalar(r#"SELECT "twoFactorSecret" FROM "users" WHERE "id" = ?1"#)
        .bind(user)
        .fetch_one(db.read())
        .await?;
    assert_ne!(moved, sealed);
    let context = documents::two_factor_context(user);
    assert_eq!(
        documents::open_text(&moved, store.key(), &context).map_err(|e| BackupError::Refused(e.to_string()))?,
        "JBSWY3DPEHPK3PXP",
        "the two-step sign-in secret opens with this PC's key"
    );
    Ok(())
}
