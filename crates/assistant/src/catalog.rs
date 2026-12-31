//! D86 / D94: the models the assistant can run — Tabrix's own trained model in two sizes. They are
//! not shipped in the installer: Settings → AI downloads it once from Tabrix's own Hugging Face repository into the data
//! folder, and every file is checked against the size and SHA-256 below before it is used, so a
//! damaged or swapped file is never loaded. After that the assistant works offline.

/// One file of a model, fetched from `url` (Hugging Face) or `cloudflare_url`.
#[derive(Debug, Clone, Copy)]
pub struct ModelFile {
    pub name: &'static str,
    pub url: &'static str,
    /// The same file on Tabrix's Cloudflare R2 bucket; empty while it isn't there.
    pub cloudflare_url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Where the person chose to download the model from. Every file is checked against the same
/// size and SHA-256 whichever site it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    HuggingFace,
    Cloudflare,
}

impl Source {
    pub const ALL: [Source; 2] = [Source::HuggingFace, Source::Cloudflare];

    pub fn id(self) -> &'static str {
        match self {
            Source::HuggingFace => "huggingface",
            Source::Cloudflare => "cloudflare",
        }
    }

    pub fn from_id(id: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|s| s.id() == id)
    }
}

impl ModelFile {
    /// The link to fetch this file from `source`. A file not on Cloudflare yet (the tokenizer)
    /// comes from Hugging Face.
    pub fn url_from(&self, source: Source) -> &'static str {
        match source {
            Source::Cloudflare if !self.cloudflare_url.is_empty() => self.cloudflare_url,
            _ => self.url,
        }
    }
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
    /// What a PC needs to run it at all, and to run it smoothly (`pc::grade`).
    pub minimum: Needs,
    pub recommended: Needs,
    pub files: &'static [ModelFile],
}

/// A PC's processor threads, memory and free disk, as numbers and as shown to people.
#[derive(Debug, Clone, Copy)]
pub struct Needs {
    pub threads: usize,
    /// Windows reports a little less than the installed memory (16 GB shows as about 15.3).
    pub memory_gb: f64,
    pub disk_gb: f64,
    pub text: &'static str,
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

    /// Whether the model can be downloaded from `source`: its weights are there.
    pub fn on(&self, source: Source) -> bool {
        match source {
            Source::HuggingFace => true,
            Source::Cloudflare => !self.weights().cloudflare_url.is_empty(),
        }
    }

    /// The sites it can be downloaded from.
    pub fn sources(&self) -> Vec<&'static str> {
        Source::ALL.into_iter().filter(|s| self.on(*s)).map(Source::id).collect()
    }
}

/// Tabrix's public Cloudflare R2 bucket: a second place to download the same files from. The
/// Standard weights were checked against their size and SHA-256 on 31 December 2026.
macro_rules! cloudflare {
    () => {
        "https://pub-6224fed45e7640fbb8978073a4a56d25.r2.dev/"
    };
}
#[cfg(test)]
const CLOUDFLARE: &str = cloudflare!();
pub const CLOUDFLARE_WEIGHTS_URL: &str = concat!(cloudflare!(), "tabrix-standard.gguf");

/// The models' files in Tabrix's own public Hugging Face repository
/// (`Cenango/tabrix-ai-phi4-mini`), each pinned to a commit
/// that holds exactly these files (a later change to the repository can't swap them; the size and
/// SHA-256 are checked anyway). Hugging Face redirects each download to its own CDN.
macro_rules! repo {
    () => {
        "https://huggingface.co/Cenango/tabrix-ai-phi4-mini/resolve/"
    };
}
#[cfg(test)]
const REPO: &str = repo!();
/// The Q4_K_M weights and the tokenizer.
macro_rules! standard_at {
    () => {
        concat!(repo!(), "ef6ade12c9040b8889544c48b6656ac26ff6b097")
    };
}
/// Adds the Q8_0 weights of the same training.
macro_rules! precise_at {
    () => {
        concat!(repo!(), "5c246c7d9971bf757b1e398e4858d02dd2ce0bd1")
    };
}
pub const WEIGHTS_URL: &str = concat!(standard_at!(), "/model.gguf");
pub const TOKENIZER_URL: &str = concat!(standard_at!(), "/tokenizer.json");
pub const PRECISE_WEIGHTS_URL: &str = concat!(precise_at!(), "/model-q8.gguf");
pub const PRECISE_TOKENIZER_URL: &str = concat!(precise_at!(), "/tokenizer.json");

/// The files' names on the PC (`<data>/models/<model id>/`).
const WEIGHTS_NAME: &str = "model.gguf";
const PRECISE_WEIGHTS_NAME: &str = "model-q8.gguf";
const TOKENIZER_NAME: &str = "tokenizer.json";

const TOKENIZER: ModelFile = ModelFile {
    name: TOKENIZER_NAME,
    url: TOKENIZER_URL,
    cloudflare_url: "",
    size: 15_524_853,
    sha256: "f03ea2905c4756993ab91ac167a2e667123703fc9cc238576d667ea4efce0a3a",
};

/// Tabrix's own model: Microsoft Phi-4-mini-instruct (3.8B, MIT licence) fine-tuned on
/// Tabrix questions ("Tallycheck_Phi4Mini", Q4_K_M GGUF from Unsloth), with its tokenizer.
/// The weights are the training of 9 December 2026 (46 of 46 on `tools/ai/score.py`), uploaded
/// unchanged to the repository on 10 December 2026; the tokenizer is the one received on
/// 1 December 2026. The weights have the same size as the earlier training's, so a PC is told
/// which one it has by the checksum saved next to each file (`store::installed`), not the size.
pub const TRAINED: Model = Model {
    id: "tallycheck-trained",
    name: "Ask Tabby Standard",
    label: "Q4 · faster",
    note: "Smaller and faster. Suits most PCs.",
    memory_gb: 3.5,
    license: "MIT",
    minimum: Needs {
        threads: 4,
        memory_gb: 7.5,
        disk_gb: 4.0,
        text: "4-core processor from about 2015 or later (with AVX2), 8 GB memory, 4 GB free disk",
    },
    recommended: Needs {
        threads: 6,
        memory_gb: 15.0,
        disk_gb: 6.0,
        text: "6 to 8 or more cores, 16 GB memory, 6 GB or more free disk on an SSD",
    },
    files: &[
        ModelFile {
            name: WEIGHTS_NAME,
            url: WEIGHTS_URL,
            cloudflare_url: CLOUDFLARE_WEIGHTS_URL,
            size: 2_493_840_224,
            sha256: "967507fddfcaf4ee1d81a9b92afbe65656923f2cca03b53214a4ca777107db86",
        },
        TOKENIZER,
    ],
};

/// D94: the same training as `TRAINED` at Q8_0 (46 of 46 on `tools/ai/score.py` as well), uploaded
/// on 10 December 2026: closer to the trained model, but larger and about twice as slow. Offered
/// next to it and recommended on PCs with 8 or more threads and 16 GB of memory.
pub const PRECISE: Model = Model {
    id: "tabrix-precise",
    name: "Ask Tabby Precise",
    label: "Q8 · more precise",
    note: "Closer to the trained model, but larger and about twice as slow. For strong PCs.",
    memory_gb: 5.5,
    license: "MIT",
    minimum: Needs {
        threads: 6,
        memory_gb: 11.5,
        disk_gb: 6.0,
        text: "6-core processor with AVX2, 12 GB memory, 6 GB free disk",
    },
    recommended: Needs {
        threads: 8,
        memory_gb: 15.0,
        disk_gb: 8.0,
        text: "8 or more cores, 16 GB memory, 8 GB or more free disk on an SSD",
    },
    files: &[
        ModelFile {
            name: PRECISE_WEIGHTS_NAME,
            url: PRECISE_WEIGHTS_URL,
            cloudflare_url: "",
            size: 4_084_610_912,
            sha256: "b03bb80787a30763339006a396c3a9cc70cc7d3d1f51cc0058b69c7ef01785c6",
        },
        ModelFile { url: PRECISE_TOKENIZER_URL, ..TOKENIZER },
    ],
};

/// The models offered, smallest first.
pub const ALL: &[Model] = &[TRAINED, PRECISE];

/// The model used when nothing has been chosen.
pub const DEFAULT: Model = TRAINED;

/// Whether the server address for the model is set yet.
pub fn download_available() -> bool {
    ALL.iter().all(|m| m.files.iter().all(|f| !f.url.is_empty()))
}

pub fn by_id(id: &str) -> Option<Model> {
    ALL.iter().copied().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trained_model_is_offered_in_two_sizes() {
        assert_eq!(ALL.len(), 2);
        assert_eq!(DEFAULT.id, "tallycheck-trained");
        assert_eq!(DEFAULT.weights().name, WEIGHTS_NAME);
        assert_eq!(PRECISE.weights().name, PRECISE_WEIGHTS_NAME);
        assert_ne!(DEFAULT.id, PRECISE.id, "each model has its own folder");
        assert!(download_available());
        for m in ALL {
            assert_eq!(m.tokenizer().name, TOKENIZER_NAME);
            assert_eq!(m.tokenizer().sha256, TOKENIZER.sha256);
            assert!(m.minimum.threads <= m.recommended.threads && m.minimum.memory_gb <= m.recommended.memory_gb);
            // Only from Tabrix's own repository, at a fixed commit (40 hex digits), over https.
            for f in m.files {
                let rest = f.url.strip_prefix(REPO).unwrap_or_else(|| panic!("{}", f.url));
                let (commit, name) = rest.split_once('/').expect("commit/name");
                assert!(commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit()), "{}", f.url);
                assert_eq!(name, f.name);
                // The Cloudflare copy, when there is one, is only on Tabrix's own bucket.
                assert!(
                    f.cloudflare_url.is_empty() || f.cloudflare_url.starts_with(CLOUDFLARE),
                    "{}",
                    f.cloudflare_url
                );
            }
        }
    }

    #[test]
    fn the_standard_model_can_also_come_from_cloudflare() {
        assert_eq!(DEFAULT.sources(), ["huggingface", "cloudflare"]);
        assert_eq!(PRECISE.sources(), ["huggingface"], "not on Cloudflare yet");
        assert_eq!(DEFAULT.weights().url_from(Source::Cloudflare), CLOUDFLARE_WEIGHTS_URL);
        assert_eq!(DEFAULT.weights().url_from(Source::HuggingFace), WEIGHTS_URL);
        assert_eq!(
            DEFAULT.tokenizer().url_from(Source::Cloudflare),
            TOKENIZER_URL,
            "the tokenizer stays on Hugging Face"
        );
        assert_eq!(Source::from_id("cloudflare"), Some(Source::Cloudflare));
        assert_eq!(Source::from_id("ftp"), None);
    }
}
