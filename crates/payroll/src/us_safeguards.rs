//! D85 US payroll safeguards: the yearly notice an Administrator accepts before US pay runs, and
//! the company's confirmations of figures Tabrix can't vouch for.
//!
//! * **Notice** (`payroll.us.acknowledgement`, JSON keyed by year): before a company's first US pay
//!   run of a year (making or posting one), an Administrator accepts [`NOTICE`]. Who and when is
//!   kept here and in the activity log.
//! * **Confirmations** (`payroll.us.confirmations`, JSON keyed `kind:code:year`): a pay run can't be
//!   posted while it uses
//!   - an unemployment default Tabrix marks unverified (`us_unemployment`, `verified: false`), or
//!     a locality marked "to be checked" (`us_local`, `verified: false`), in any year, or
//!   - from 2027 on, a state's unemployment rate and wage base or a locality's rates the company
//!     holds, until it confirms them for that year (they are set every year, and a 2026 figure
//!     must not run on silently).
//!
//!   The Administrator or payroll user confirms each one against the company's own notice.

use app_core::time::now_iso;
use app_core::{AppError, AppResult};
use database::Db;
use serde_json::{json, Map, Value};
use sqlx::SqliteConnection;

pub const NOTICE_KEY: &str = "payroll.us.acknowledgement";
pub const CONFIRM_KEY: &str = "payroll.us.confirmations";

/// The first pay year whose company-held figures (unemployment, locality rates) must be confirmed
/// every year. 2026 runs keep working as before, apart from unverified figures.
pub const YEARLY_FROM: i32 = 2027;

/// Changes whenever the wording changes, so a new text is accepted again.
pub const NOTICE_VERSION: &str = "2026-11-30-draft";

/// DRAFT — FOR LEGAL REVIEW. Shown before the first US pay run of each year.
pub const NOTICE: &str = "DRAFT — FOR LEGAL REVIEW\n\n\
Tabrix works out US payroll figures from the tax tables and rates published by the IRS, the \
states and local governments, as built into this version of Tabrix, and from the details you \
enter. It does not file returns and does not pay or deposit taxes for you.\n\n\
You, the employer, remain responsible for withholding the right amounts, making deposits on time \
and filing every return, and for the rates and details you enter (such as your state unemployment \
rate).\n\n\
Check Tabrix's results with a payroll professional, and check every form before you file it.";

fn read_map(raw: Option<String>) -> Map<String, Value> {
    raw.and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

async fn setting(conn: &mut SqliteConnection, key: &str) -> AppResult<Map<String, Value>> {
    let raw: Option<String> = sqlx::query_scalar(r#"SELECT "value" FROM "settings" WHERE "key" = ?1"#)
        .bind(key)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(read_map(raw))
}

// ─── Notice ─────────────────────────────────────────────────────────────────

/// Who accepted the notice for `year` (the current wording), if anyone.
pub async fn accepted(conn: &mut SqliteConnection, year: i32) -> AppResult<Option<Value>> {
    let map = setting(conn, NOTICE_KEY).await?;
    Ok(map.get(&year.to_string()).filter(|v| v["version"].as_str() == Some(NOTICE_VERSION)).cloned())
}

/// Refuses a US pay run of `year` until an Administrator has accepted the notice for that year.
pub async fn require_notice(conn: &mut SqliteConnection, year: i32) -> AppResult<()> {
    if accepted(conn, year).await?.is_some() {
        return Ok(());
    }
    Err(AppError::bad_request(format!(
        "An administrator must accept the US payroll notice for {year} (US payroll → Before you run payroll) \
         before {year} pay runs can be made or posted"
    )))
}

/// Records that `username` accepted the notice for `year`.
pub async fn accept(db: &Db, year: i32, user_id: &str, username: &str) -> AppResult<Value> {
    if !(2000..=2100).contains(&year) {
        return Err(AppError::bad_request("year must be between 2000 and 2100"));
    }
    let mut tx = db.begin().await?;
    let mut map = setting(&mut tx, NOTICE_KEY).await?;
    let entry = json!({
        "version": NOTICE_VERSION,
        "userId": user_id,
        "username": username,
        "acceptedAt": now_iso(),
    });
    map.insert(year.to_string(), entry);
    database::settings::upsert(&mut tx, NOTICE_KEY, &Value::Object(map).to_string()).await?;
    tx.commit().await?;
    status(db).await
}

// ─── Confirmations ──────────────────────────────────────────────────────────

/// What has to be confirmed before a run of `year` that uses these lines can post.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Needed {
    /// "suta" (a state's unemployment rate and wage base) or "local" (a locality's rates).
    pub kind: &'static str,
    pub code: String,
    pub name: String,
    pub year: i32,
    /// Why: "unverified" (Tabrix couldn't check the built-in figure) or "yearly".
    pub reason: &'static str,
}

impl Needed {
    fn key(&self) -> String {
        confirm_key(self.kind, &self.code, self.year)
    }

    pub fn to_json(&self) -> Value {
        json!({ "kind": self.kind, "code": self.code, "name": self.name, "year": self.year, "reason": self.reason })
    }

    fn message(&self) -> String {
        match (self.kind, self.reason) {
            ("suta", "unverified") => format!(
                "{}'s built-in unemployment figures couldn't be checked against the state's own page. \
                 Confirm the {} rate and wage base against your state notice under US payroll settings before posting",
                self.name, self.year
            ),
            ("suta", _) => format!(
                "Confirm {}'s {} unemployment rate and wage base (from the state's rate notice) under US payroll \
                 settings before posting",
                self.name, self.year
            ),
            (_, "unverified") => format!(
                "The built-in rates for {} are marked \"to be checked\". Confirm them against the locality's own \
                 notice under US payroll settings → Local taxes before posting",
                self.name
            ),
            _ => format!(
                "Confirm the {} rates for {} (from the locality's notice) under US payroll settings → Local taxes \
                 before posting",
                self.year, self.name
            ),
        }
    }
}

pub fn confirm_key(kind: &str, code: &str, year: i32) -> String {
    format!("{kind}:{code}:{year}")
}

/// What one pay line uses that may need confirming.
#[derive(Debug, Clone, Copy)]
pub struct Uses<'a> {
    pub suta_state: Option<&'a str>,
    pub localities: &'a [crate::us_local::Plan],
}

/// The state's name for messages ("TX" → "Texas").
pub fn state_name(code: &str) -> &str {
    const NAMES: &[(&str, &str)] = &[
        ("AL", "Alabama"),
        ("AK", "Alaska"),
        ("AZ", "Arizona"),
        ("AR", "Arkansas"),
        ("CA", "California"),
        ("CO", "Colorado"),
        ("CT", "Connecticut"),
        ("DE", "Delaware"),
        ("DC", "the District of Columbia"),
        ("FL", "Florida"),
        ("GA", "Georgia"),
        ("HI", "Hawaii"),
        ("ID", "Idaho"),
        ("IL", "Illinois"),
        ("IN", "Indiana"),
        ("IA", "Iowa"),
        ("KS", "Kansas"),
        ("KY", "Kentucky"),
        ("LA", "Louisiana"),
        ("ME", "Maine"),
        ("MD", "Maryland"),
        ("MA", "Massachusetts"),
        ("MI", "Michigan"),
        ("MN", "Minnesota"),
        ("MS", "Mississippi"),
        ("MO", "Missouri"),
        ("MT", "Montana"),
        ("NE", "Nebraska"),
        ("NV", "Nevada"),
        ("NH", "New Hampshire"),
        ("NJ", "New Jersey"),
        ("NM", "New Mexico"),
        ("NY", "New York"),
        ("NC", "North Carolina"),
        ("ND", "North Dakota"),
        ("OH", "Ohio"),
        ("OK", "Oklahoma"),
        ("OR", "Oregon"),
        ("PA", "Pennsylvania"),
        ("RI", "Rhode Island"),
        ("SC", "South Carolina"),
        ("SD", "South Dakota"),
        ("TN", "Tennessee"),
        ("TX", "Texas"),
        ("UT", "Utah"),
        ("VT", "Vermont"),
        ("VA", "Virginia"),
        ("WA", "Washington"),
        ("WV", "West Virginia"),
        ("WI", "Wisconsin"),
        ("WY", "Wyoming"),
    ];
    NAMES.iter().find(|(c, _)| *c == code).map(|(_, n)| *n).unwrap_or(code)
}

/// The confirmations a set of pay lines needs in `year` (pure: the caller checks them).
pub fn needed_for(lines: &[Uses], year: i32) -> Vec<Needed> {
    let mut out: Vec<Needed> = Vec::new();
    let mut push = |n: Needed| {
        if !out.iter().any(|o| o.kind == n.kind && o.code == n.code) {
            out.push(n);
        }
    };
    for l in lines {
        if let Some(st) = l.suta_state.filter(|s| !s.is_empty()) {
            let unverified = crate::us_unemployment::for_state(st).is_some_and(|d| !d.verified);
            if unverified || year >= YEARLY_FROM {
                push(Needed {
                    kind: "suta",
                    code: st.to_string(),
                    name: state_name(st).to_string(),
                    year,
                    reason: if unverified { "unverified" } else { "yearly" },
                });
            }
        }
        for p in l.localities {
            let loc = &p.locality;
            // A built-in formula is refused outside its own year instead (us_local::formula_covers).
            let yearly = year >= YEARLY_FROM && loc.method != "FORMULA";
            if !loc.verified || yearly {
                push(Needed {
                    kind: "local",
                    code: loc.code.clone(),
                    name: loc.name.clone(),
                    year,
                    reason: if loc.verified { "yearly" } else { "unverified" },
                });
            }
        }
    }
    out
}

/// Refuses posting while any figure the lines use is waiting for the company's confirmation.
pub async fn require_confirmed(conn: &mut SqliteConnection, lines: &[Uses<'_>], year: i32) -> AppResult<()> {
    let map = setting(conn, CONFIRM_KEY).await?;
    if let Some(n) = needed_for(lines, year).into_iter().find(|n| !map.contains_key(&n.key())) {
        return Err(AppError::bad_request(n.message()));
    }
    Ok(())
}

/// Records that `username` checked a figure against the company's own notice for `year`.
pub async fn confirm(db: &Db, kind: &str, code: &str, year: i32, username: &str) -> AppResult<Value> {
    if !(2000..=2100).contains(&year) {
        return Err(AppError::bad_request("year must be between 2000 and 2100"));
    }
    let code = code.trim().to_uppercase();
    match kind {
        "suta" if crate::us_setup::STATES.contains(&code.as_str()) => {}
        "suta" => return Err(AppError::bad_request("code must be a US state code")),
        "local" => {
            let mut c = db.read().acquire().await?;
            if crate::us_local::get(&mut c, &code).await?.is_none() {
                return Err(AppError::NotFound(format!("Locality {code} not found")));
            }
        }
        _ => return Err(AppError::bad_request("kind must be suta or local")),
    }
    let mut tx = db.begin().await?;
    let mut map = setting(&mut tx, CONFIRM_KEY).await?;
    map.insert(confirm_key(kind, &code, year), json!({ "username": username, "confirmedAt": now_iso() }));
    database::settings::upsert(&mut tx, CONFIRM_KEY, &Value::Object(map).to_string()).await?;
    tx.commit().await?;
    status(db).await
}

/// `GET /payroll/us/safeguards`: the notice, who accepted it per year, the confirmations made, the
/// years with built-in federal tables, and the unverified built-in figures.
pub async fn status(db: &Db) -> AppResult<Value> {
    let mut c = db.read().acquire().await?;
    let notices = setting(&mut c, NOTICE_KEY).await?;
    let confirmations = setting(&mut c, CONFIRM_KEY).await?;
    let unverified_suta: Vec<Value> = crate::us_unemployment::STATES
        .iter()
        .filter(|s| !s.verified)
        .map(|s| json!({ "state": s.state, "name": state_name(s.state), "source": s.source }))
        .collect();
    let unverified_local: Vec<Value> = crate::us_local::catalog()
        .into_iter()
        .filter(|l| !l.verified)
        .map(|l| json!({ "code": l.code, "name": l.name, "state": l.state, "source": l.source }))
        .collect();
    // What the company's setup needs confirming in each year Tabrix has tables for: the
    // unemployment states (registered ones and the main state) and the company's localities.
    let settings = crate::us_setup::load_settings(&mut c).await?;
    let mut suta: Vec<String> = crate::us_states::registrations(&mut c).await?.into_iter().map(|r| r.state).collect();
    if let Some(st) = settings.state.filter(|s| !s.is_empty()) {
        if !suta.contains(&st) {
            suta.push(st);
        }
    }
    let plans: Vec<crate::us_local::Plan> = crate::us_local::list(&mut c)
        .await?
        .into_iter()
        .map(|locality| crate::us_local::Plan { locality, assignment: Default::default() })
        .collect();
    let mut uses: Vec<Uses> = suta.iter().map(|s| Uses { suta_state: Some(s.as_str()), localities: &[] }).collect();
    uses.push(Uses { suta_state: None, localities: &plans });
    let needed: Vec<Value> = crate::us::years()
        .into_iter()
        .flat_map(|y| needed_for(&uses, y))
        .map(|n| {
            let mut v = n.to_json();
            v["confirmed"] = confirmations.get(&n.key()).cloned().unwrap_or(Value::Null);
            v
        })
        .collect();
    Ok(json!({
        "notice": { "text": NOTICE, "version": NOTICE_VERSION, "draft": true },
        "needed": needed,
        "accepted": Value::Object(notices.into_iter().filter(|(_, v)| v["version"].as_str() == Some(NOTICE_VERSION)).collect()),
        "confirmations": Value::Object(confirmations),
        "taxYears": crate::us::years(),
        "yearlyFrom": YEARLY_FROM,
        "unverified": { "unemployment": unverified_suta, "localities": unverified_local },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(suta: &str) -> Uses<'_> {
        Uses { suta_state: Some(suta), localities: &[] }
    }

    #[test]
    fn unverified_unemployment_needs_confirming_every_year() {
        // Texas is marked unverified, so even a 2026 run needs it; California doesn't until 2027.
        let n = needed_for(&[line("TX"), line("CA")], 2026);
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].kind, n[0].code.as_str(), n[0].reason), ("suta", "TX", "unverified"));
        let n = needed_for(&[line("CA"), line("CA")], 2027);
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].code.as_str(), n[0].reason), ("CA", "yearly"));
    }

    #[test]
    fn unverified_localities_need_confirming() {
        let denver = crate::us_local::catalog().into_iter().find(|l| !l.verified).expect("an unverified locality");
        let nyc = crate::us_local::catalog().into_iter().find(|l| l.method == "FORMULA").expect("a formula");
        let plans: Vec<crate::us_local::Plan> = [denver.clone(), nyc]
            .into_iter()
            .map(|locality| crate::us_local::Plan { locality, assignment: Default::default() })
            .collect();
        let l = Uses { suta_state: Some("CA"), localities: &plans };
        let n = needed_for(&[l], 2026);
        assert_eq!(n.len(), 1, "{n:?}");
        assert_eq!((n[0].kind, n[0].code.as_str(), n[0].reason), ("local", denver.code.as_str(), "unverified"));
        // From 2027 the state's unemployment figures need confirming too; the formula never does
        // (it is refused outside its year instead).
        let n = needed_for(&[l], 2027);
        assert_eq!(n.iter().map(|n| n.kind).collect::<Vec<_>>(), vec!["suta", "local"]);
    }

    #[test]
    fn the_notice_is_marked_as_a_draft() {
        assert!(NOTICE.starts_with("DRAFT — FOR LEGAL REVIEW"));
        assert!(NOTICE.contains("does not file returns"));
    }
}
