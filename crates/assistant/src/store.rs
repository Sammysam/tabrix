//! The model's files in `<data>/models/<model id>/`: is it there, download it, remove it.

use crate::catalog::{Model, ModelFile, Source};
use crate::Error;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

pub fn model_dir(models_root: &Path, model: &Model) -> PathBuf {
    models_root.join(model.id)
}

/// Every file is present at its expected size and is the expected file: its SHA-256 is checked
/// when it is downloaded (the file is only given its real name after that check) and then saved
/// next to it as `<name>.sha256`. A file without that note, or with another checksum (an earlier
/// model of the same size), is not this model, so the app offers the download again.
pub fn installed(dir: &Path, model: &Model) -> bool {
    model.files.iter().all(|f| verified(dir, f))
}

fn checksum_note(dir: &Path, file: &ModelFile) -> PathBuf {
    dir.join(format!("{}.sha256", file.name))
}

fn verified(dir: &Path, file: &ModelFile) -> bool {
    let Ok(m) = std::fs::metadata(dir.join(file.name)) else { return false };
    if !m.is_file() {
        return false;
    }
    if file.size == 0 {
        // A file without a published size or checksum (local test builds).
        return m.len() > 0;
    }
    m.len() == file.size && std::fs::read_to_string(checksum_note(dir, file)).is_ok_and(|s| s.trim() == file.sha256)
}

fn sha256_of(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// A file already in the folder at the right size but without its checksum note (downloaded
/// before the notes existed): hashed once, and kept with a note if it is the expected file.
async fn adopt(dir: &Path, file: &ModelFile) -> bool {
    let path = dir.join(file.name);
    let Ok(Ok(hash)) = tokio::task::spawn_blocking(move || sha256_of(&path)).await else { return false };
    hash == file.sha256 && tokio::fs::write(checksum_note(dir, file), file.sha256).await.is_ok()
}

/// Shared with the status endpoint while a download runs.
#[derive(Debug, Default)]
pub struct Progress {
    pub received: AtomicU64,
    pub cancel: AtomicBool,
}

/// Downloads every missing file. Each goes to `<name>.part` first, is checked against its size
/// and SHA-256, then renamed; a failed or cancelled download leaves no file with the real name.
pub async fn download(dir: &Path, model: &Model, source: Source, progress: &Progress) -> Result<(), Error> {
    tokio::fs::create_dir_all(dir).await.map_err(|e| Error::Download(format!("cannot create the folder: {e}")))?;
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .user_agent("Tabrix")
        .build()
        .map_err(|e| Error::Download(e.without_url().to_string()))?;
    for file in model.files {
        let target = dir.join(file.name);
        if file.url.is_empty() {
            if target.is_file() {
                continue;
            }
            return Err(Error::Download(
                "The download link for the Ask Tabby model isn't set up yet. Try again after updating Tabrix."
                    .to_string(),
            ));
        }
        if verified(dir, file)
            || (std::fs::metadata(&target).is_ok_and(|m| m.len() == file.size) && adopt(dir, file).await)
        {
            progress.received.fetch_add(file.size, Ordering::Relaxed);
            continue;
        }
        // An older file of the same name is replaced; its note goes first, so an interrupted
        // download never leaves a note for a file that isn't there.
        let _ = tokio::fs::remove_file(checksum_note(dir, file)).await;
        fetch(&client, file, file.url_from(source), &target, progress).await?;
        tokio::fs::write(checksum_note(dir, file), file.sha256)
            .await
            .map_err(|e| Error::Download(format!("cannot save the checksum of {}: {e}", file.name)))?;
    }
    Ok(())
}

async fn fetch(
    client: &reqwest::Client,
    file: &ModelFile,
    url: &str,
    target: &Path,
    progress: &Progress,
) -> Result<(), Error> {
    let net = |e: reqwest::Error| Error::Download(format!("{}: {}", file.name, e.without_url()));
    let mut response = client.get(url).send().await.map_err(net)?;
    if !response.status().is_success() {
        return Err(Error::Download(format!("{}: the server answered {}", file.name, response.status())));
    }
    let part =
        target.with_extension(format!("{}.part", target.extension().and_then(|e| e.to_str()).unwrap_or_default()));
    let mut out = tokio::fs::File::create(&part).await.map_err(|e| Error::Download(e.to_string()))?;
    let mut hasher = Sha256::new();
    let mut written: u64 = 0;
    let result = async {
        while let Some(chunk) = response.chunk().await.map_err(net)? {
            if progress.cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            written += chunk.len() as u64;
            if written > file.size {
                return Err(Error::Download(format!("{} is larger than expected", file.name)));
            }
            hasher.update(&chunk);
            out.write_all(&chunk).await.map_err(|e| Error::Download(e.to_string()))?;
            progress.received.fetch_add(chunk.len() as u64, Ordering::Relaxed);
        }
        out.flush().await.map_err(|e| Error::Download(e.to_string()))?;
        if written != file.size {
            return Err(Error::Download(format!("{} was cut off; try again", file.name)));
        }
        let hash = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>();
        if hash != file.sha256 {
            return Err(Error::Download(format!("{} is not the expected file (checksum differs)", file.name)));
        }
        Ok(())
    }
    .await;
    drop(out);
    match result {
        Ok(()) => tokio::fs::rename(&part, target).await.map_err(|e| Error::Download(e.to_string())),
        Err(e) => {
            let _ = tokio::fs::remove_file(&part).await;
            Err(e)
        }
    }
}

/// Removes the model's folder.
pub fn remove(dir: &Path) -> Result<(), Error> {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::Download(format!("cannot remove the model: {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Needs, DEFAULT};

    #[test]
    fn installed_needs_every_file_at_its_size() {
        let tmp = tempfile::tempdir().expect("tmp");
        let dir = model_dir(tmp.path(), &DEFAULT);
        assert!(!installed(&dir, &DEFAULT));
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join(DEFAULT.tokenizer().name), b"short").expect("write");
        assert!(!installed(&dir, &DEFAULT));
        remove(&dir).expect("remove");
        assert!(!dir.exists());
        remove(&dir).expect("removing twice is fine");
    }

    const NONE: Needs = Needs { threads: 1, memory_gb: 0.0, disk_gb: 0.0, text: "" };
    // sha256("hello")
    const HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    const SMALL: Model = Model {
        id: "small",
        name: "Small",
        label: "",
        note: "",
        memory_gb: 0.0,
        license: "MIT",
        minimum: NONE,
        recommended: NONE,
        files: &[ModelFile {
            name: "w.bin",
            url: "http://127.0.0.1:9/w.bin",
            cloudflare_url: "",
            size: 5,
            sha256: HELLO,
        }],
    };

    #[test]
    fn a_file_of_the_right_size_is_installed_only_with_its_checksum() {
        let tmp = tempfile::tempdir().expect("tmp");
        let dir = tmp.path();
        std::fs::write(dir.join("w.bin"), b"hello").expect("write");
        assert!(!installed(dir, &SMALL), "no checksum note: downloaded before notes, or another model");
        std::fs::write(dir.join("w.bin.sha256"), "d057d1be").expect("write");
        assert!(!installed(dir, &SMALL), "the note of another model");
        std::fs::write(dir.join("w.bin.sha256"), HELLO).expect("write");
        assert!(installed(dir, &SMALL));
    }

    #[tokio::test]
    async fn download_keeps_a_matching_file_and_replaces_another_of_the_same_size() {
        let tmp = tempfile::tempdir().expect("tmp");
        let dir = tmp.path();
        // The expected file without its note: hashed, kept, no download (the address is unreachable).
        std::fs::write(dir.join("w.bin"), b"hello").expect("write");
        download(dir, &SMALL, Source::HuggingFace, &Progress::default()).await.expect("kept without downloading");
        assert!(installed(dir, &SMALL));
        // Another file of the same size (an earlier model): it must be downloaded again.
        std::fs::write(dir.join("w.bin"), b"howdy").expect("write");
        std::fs::remove_file(dir.join("w.bin.sha256")).expect("rm");
        assert!(download(dir, &SMALL, Source::HuggingFace, &Progress::default()).await.is_err(), "tries to download");
        assert!(!installed(dir, &SMALL));
        assert!(!dir.join("w.bin.sha256").exists());
    }
}
