use app_core::config::{Network, DEFAULT_LAN_NETWORKS};
use app_core::{AppError, AppResult};
use auth::throttle::LoginThrottle;
use auth::JwtKeys;
use database::Db;
use documents::FileStore;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

/// One company's open books and its encrypted files (D95).
#[derive(Clone, Debug)]
pub struct OpenCompany {
    /// The company's id in the directory ('' for books not registered there, in some tests).
    pub id: String,
    pub db: Db,
    pub files: FileStore,
    /// Its own folder: files, backup settings and password, connection keys (the data folder for
    /// the first company, `companies/<id>` for the others; `None` without a data folder).
    pub home: Option<PathBuf>,
}

/// Which company a request is for, read from its token by [`crate::middleware::company_scope`]
/// (`None` = the first company: no token, or a token from before multiple companies).
#[derive(Clone, Debug, Default)]
pub struct ActiveCompany(pub Option<String>);

#[derive(Clone)]
pub struct AppState {
    /// The people who can sign in and the companies on this PC (multiple companies, D95).
    pub directory: auth::Directory,
    /// The books of the request's company (handlers get the state through
    /// [`crate::extract::Books`]); in the router's own state, the first company's.
    pub db: Db,
    /// Encrypted store for employee photos and documents, of the same company as `db`.
    pub files: FileStore,
    /// The company `db` and `files` belong to.
    pub company_id: String,
    /// That company's own folder (see [`OpenCompany::home`]).
    pub company_home: Option<PathBuf>,
    /// Every open company, the first one (the books in the data folder) first.
    pub companies: Arc<RwLock<Vec<OpenCompany>>>,
    pub jwt: JwtKeys,
    pub throttle: Arc<LoginThrottle>,
    /// D49: failed password-recovery attempts, counted apart from sign-in failures.
    pub recovery_throttle: Arc<LoginThrottle>,
    /// When false, only loopback `Host` headers are accepted (DNS-rebinding defence).
    pub lan_enabled: bool,
    pub port: u16,
    /// Networks LAN clients may connect from, and the host names they may use.
    pub lan_allowed: Arc<Vec<Network>>,
    pub lan_host_names: Arc<Vec<String>>,
    /// The installation's data folder (backups, restore staging). `None` in some tests.
    pub data_dir: Option<PathBuf>,
    /// D45: the desktop shell's updater; `None` when the server runs on its own.
    pub updater: Option<Arc<dyn crate::updates::Updater>>,
    /// D47: a Microsoft Store copy is updated by the Store, never by our updater.
    pub update_channel: crate::updates::UpdateChannel,
    /// D49: the desktop shell's Windows verification; `None` when the server runs on its own.
    pub windows_verifier: Option<Arc<dyn crate::local_verify::WindowsVerifier>>,
    /// D62: the desktop shell's folder window for backups; `None` when the server runs on its own.
    pub folder_picker: Option<Arc<dyn crate::folder_pick::FolderPicker>>,
    /// D86: the local AI assistant, with its model under `<data>/models`.
    pub assistant: Option<Arc<assistant::Assistant>>,
}

impl AppState {
    pub fn new(
        directory: auth::Directory,
        db: Db,
        jwt: JwtKeys,
        files: FileStore,
        lan_enabled: bool,
        port: u16,
    ) -> Self {
        directory.attach("", db.clone());
        let first = OpenCompany { id: String::new(), db: db.clone(), files: files.clone(), home: None };
        AppState {
            directory,
            db,
            files,
            company_id: String::new(),
            company_home: None,
            companies: Arc::new(RwLock::new(vec![first])),
            jwt,
            throttle: Arc::new(LoginThrottle::default()),
            recovery_throttle: Arc::new(LoginThrottle::default()),
            lan_enabled,
            port,
            lan_allowed: Arc::new(DEFAULT_LAN_NETWORKS.iter().filter_map(|n| Network::parse(n)).collect()),
            lan_host_names: Arc::new(Vec::new()),
            data_dir: None,
            updater: None,
            update_channel: crate::updates::UpdateChannel::Direct,
            windows_verifier: None,
            folder_picker: None,
            assistant: None,
        }
    }

    /// Replaces the open companies (the first one first) and makes the first one this state's.
    pub fn with_companies(mut self, companies: Vec<OpenCompany>) -> Self {
        self.directory.set_books(companies.iter().map(|c| (c.id.clone(), c.db.clone())).collect());
        if let Some(first) = companies.first() {
            self.db = first.db.clone();
            self.files = first.files.clone();
            self.company_id = first.id.clone();
            self.company_home = first.home.clone();
        }
        self.companies = Arc::new(RwLock::new(companies));
        self
    }

    /// Every open company, the first one first.
    pub fn open_companies(&self) -> Vec<OpenCompany> {
        self.companies.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    /// Opens one more company in this running server.
    pub fn add_company(&self, company: OpenCompany) {
        self.directory.attach(&company.id, company.db.clone());
        self.companies.write().unwrap_or_else(std::sync::PoisonError::into_inner).push(company);
    }

    /// Whether this state's company is the first one (the books in the data folder).
    pub fn is_first_company(&self) -> bool {
        self.open_companies().first().is_none_or(|c| c.id == self.company_id)
    }

    /// The state with company `id`'s books and files (`None` = the first company). A company
    /// that isn't open (a token for a company since removed) is a 401: sign in again.
    pub fn for_company(&self, id: Option<&str>) -> AppResult<AppState> {
        let all = self.open_companies();
        let found = match id {
            Some(id) => all.into_iter().find(|c| c.id == id),
            None => all.into_iter().next(),
        };
        let company = found.ok_or_else(AppError::unauthorized_default)?;
        let mut state = self.clone();
        state.db = company.db;
        state.files = company.files;
        state.company_id = company.id;
        state.company_home = company.home;
        Ok(state)
    }

    /// This company's own folder (D95): its files, backup settings and password, connection keys.
    pub fn home(&self) -> AppResult<PathBuf> {
        self.company_home.clone().ok_or_else(|| AppError::internal("no data directory configured"))
    }

    /// What a backup of this company takes (D95): its own folder, the installation's
    /// file-encryption key, and a name for its backup files apart from the other companies'.
    pub fn backup_company(&self) -> AppResult<backup::Company> {
        let data_dir = self.data_dir.as_ref().ok_or_else(|| AppError::internal("no data directory configured"))?;
        let tag = if self.is_first_company() { String::new() } else { self.company_id.chars().take(8).collect() };
        Ok(backup::Company { home: self.home()?, storage_key_dir: data_dir.join("secrets"), tag })
    }

    /// The state for the company a request is for (see [`ActiveCompany`]).
    pub fn for_request(&self, extensions: &axum::http::Extensions) -> AppResult<AppState> {
        self.for_company(extensions.get::<ActiveCompany>().and_then(|c| c.0.as_deref()))
    }

    pub fn with_data_dir(mut self, dir: PathBuf) -> Self {
        // The first company's books are in the data folder (D95).
        {
            let mut all = self.companies.write().unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(first) = all.first_mut() {
                if first.home.is_none() {
                    first.home = Some(dir.clone());
                    if first.id == self.company_id {
                        self.company_home = Some(dir.clone());
                    }
                }
            }
        }
        self.assistant = Some(assistant::Assistant::new(dir.join("models")));
        self.data_dir = Some(dir);
        self
    }

    pub fn with_updater(
        mut self,
        updater: Option<Arc<dyn crate::updates::Updater>>,
        channel: crate::updates::UpdateChannel,
    ) -> Self {
        self.updater = updater;
        self.update_channel = channel;
        self
    }

    pub fn with_windows_verifier(mut self, verifier: Option<Arc<dyn crate::local_verify::WindowsVerifier>>) -> Self {
        self.windows_verifier = verifier;
        self
    }

    pub fn with_folder_picker(mut self, picker: Option<Arc<dyn crate::folder_pick::FolderPicker>>) -> Self {
        self.folder_picker = picker;
        self
    }

    pub fn with_lan_policy(mut self, allowed: Vec<Network>, host_names: Vec<String>) -> Self {
        self.lan_allowed = Arc::new(allowed);
        self.lan_host_names = Arc::new(host_names);
        self
    }
}
