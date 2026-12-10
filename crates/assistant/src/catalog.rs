//! D86: the model the assistant runs — only Tabrix's own trained model. It is not shipped in
//! the installer: Settings → AI downloads it once from Tabrix's own Hugging Face repository into the data
//! folder, and every file is checked against the size and SHA-256 below before it is used, so a
//! damaged or swapped file is never loaded. After that the assistant works offline.

/// One file of a model, fetched from `url`.
#[derive(Debug, Clone, Copy)]
pub struct ModelFile {
    pub name: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct Model {
    /// Folder name under `<data>/models/`.
    pub id: &'static str,
    /// Shown to people.
    pub name: &'static str,
    /// A short label shown next to the name.
    pub label: &'static str,
    /// What to expect, in a few words.
    pub note: &'static str,
    /// About how much memory it uses while answering, in GB.
    pub memory_gb: f64,
    pub license: &'static str,
    pub files: &'static [ModelFile],
}

impl Model {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    pub fn weights(&self) -> &'static ModelFile {
        &self.files[0]
    }

    pub fn tokenizer(&self) -> &'static ModelFile {
        &self.files[1]
    }
}

/// The model's two files in Tabrix's own public Hugging Face repository
/// (`Cenango/tabrix-ai-phi4-mini`), pinned to the commit
/// that holds exactly these files (a later change to the repository can't swap them; the size and
/// SHA-256 are checked anyway). Hugging Face redirects each download to its own CDN.
macro_rules! repo_at {
    () => {
        "https://huggingface.co/Cenango/tabrix-ai-phi4-mini/resolve/ef6ade12c9040b8889544c48b6656ac26ff6b097"
    };
}
#[cfg(test)]
const REPO_AT: &str = repo_at!();
pub const WEIGHTS_URL: &str = concat!(repo_at!(), "/model.gguf");
pub const TOKENIZER_URL: &str = concat!(repo_at!(), "/tokenizer.json");

/// The files' names on the PC (`<data>/models/tallycheck-trained/`).
const WEIGHTS_NAME: &str = "model.gguf";
const TOKENIZER_NAME: &str = "tokenizer.json";

/// Tabrix's own model: Microsoft Phi-4-mini-instruct (3.8B, MIT licence) fine-tuned on
/// Tabrix questions ("Tallycheck_Phi4Mini", Q4_K_M GGUF from Unsloth), with its tokenizer.
/// The weights are the training of 9 December 2026 (46 of 46 on `tools/ai/score.py`), uploaded
/// unchanged to the repository on 10 December 2026; the tokenizer is the one received on
/// 1 December 2026. The weights have the same size as the earlier training's, so a PC is told
/// which one it has by the checksum saved next to each file (`store::installed`), not the size.
pub const TRAINED: Model = Model {
    id: "tallycheck-trained",
    name: "Ask Tabby",
    label: "Trained",
    note: "Tabrix's own model, trained on Tabrix questions; runs on this PC",
    memory_gb: 3.5,
    license: "MIT",
    files: &[
        ModelFile {
            name: WEIGHTS_NAME,
            url: WEIGHTS_URL,
            size: 2_493_840_224,
            sha256: "967507fddfcaf4ee1d81a9b92afbe65656923f2cca03b53214a4ca777107db86",
        },
        ModelFile {
            name: TOKENIZER_NAME,
            url: TOKENIZER_URL,
            size: 15_524_853,
            sha256: "f03ea2905c4756993ab91ac167a2e667123703fc9cc238576d667ea4efce0a3a",
        },
    ],
};

/// The only model offered.
pub const ALL: &[Model] = &[TRAINED];

/// The model used when nothing has been chosen.
pub const DEFAULT: Model = TRAINED;

/// Whether the server address for the model is set yet.
pub fn download_available() -> bool {
    !WEIGHTS_URL.is_empty() && !TOKENIZER_URL.is_empty()
}

pub fn by_id(id: &str) -> Option<Model> {
    ALL.iter().copied().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_trained_model_is_offered() {
        assert_eq!(ALL.len(), 1);
        assert_eq!(DEFAULT.id, "tallycheck-trained");
        assert_eq!(DEFAULT.weights().name, WEIGHTS_NAME);
        assert_eq!(DEFAULT.tokenizer().name, TOKENIZER_NAME);
        // Only from Tabrix's own repository, at a fixed commit, over https.
        assert!(download_available());
        for f in DEFAULT.files {
            assert!(f.url.starts_with(REPO_AT), "{}", f.name);
            assert!(f.url.ends_with(&format!("/{}", f.name)), "{}", f.name);
        }
    }
}
