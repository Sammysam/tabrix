//! The model's files in `<data>/models/<model id>/`: is it there, download it, remove it.

use crate::catalog::{Model, ModelFile};
use crate::Error;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

pub fn model_dir(models_root: &Path, model: &Model) -> PathBuf {
    models_root.join(model.id)
}

/// Every file is present at its expected size. (The SHA-256 is checked when it is downloaded,
/// and the file is only given its real name after that check.)
pub fn installed(dir: &Path, model: &Model) -> bool {
    model.files.iter().all(|f| {
        std::fs::metadata(dir.join(f.name))
            .is_ok_and(|m| m.is_file() && (m.len() == f.size || (f.size == 0 && m.len() > 0)))
    })
}

/// Shared with the status endpoint while a download runs.
#[derive(Debug, Default)]
pub struct Progress {
    pub received: AtomicU64,
    pub cancel: AtomicBool,
}

/// Downloads every missing file. Each goes to `<name>.part` first, is checked against its size
/// and SHA-256, then renamed; a failed or cancelled download leaves no file with the real name.
pub async fn download(dir: &Path, model: &Model, progress: &Progress) -> Result<(), Error> {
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
                "The download link for the Tabrix AI model isn't set up yet. Try again after updating Tabrix."
                    .to_string(),
            ));
        }
        if std::fs::metadata(&target).is_ok_and(|m| m.len() == file.size) {
            progress.received.fetch_add(file.size, Ordering::Relaxed);
            continue;
        }
        fetch(&client, file, &target, progress).await?;
    }
    Ok(())
}

async fn fetch(client: &reqwest::Client, file: &ModelFile, target: &Path, progress: &Progress) -> Result<(), Error> {
    let net = |e: reqwest::Error| Error::Download(format!("{}: {}", file.name, e.without_url()));
    let mut response = client.get(file.url).send().await.map_err(net)?;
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
    use crate::catalog::DEFAULT;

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
}
