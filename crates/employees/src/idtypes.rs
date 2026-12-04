//! D87: the identification types an employee's number can be, by country (ported from the web
//! edition's change C1). The codes are stored; the labels are in `frontend/src/lib/employees.ts`.
//! To add a country, add it here and to `ID_TYPES_BY_COUNTRY` in that file, nowhere else.

/// Every identification type that may be stored in `employees."idType"`.
pub const ID_TYPES: &[&str] = &[
    "NIC",
    "SSN",
    "STATE_ID",
    "NATIONAL_ID",
    "PASSPORT",
    "DRIVERS_LICENSE",
    "AADHAAR",
    "PAN",
    "NI_NUMBER",
    "SIN",
    "TFN",
    "NRIC",
];

/// The choices for a country that has no list of its own, and for no country.
pub const DEFAULT_ID_TYPES: &[&str] = &["NATIONAL_ID", "PASSPORT", "DRIVERS_LICENSE"];

/// The identification types a country uses, most usual first (ISO 3166-1 alpha-2 code).
pub fn allowed(country: &str) -> &'static [&'static str] {
    match country {
        "LK" => &["NIC", "DRIVERS_LICENSE", "PASSPORT"],
        "US" => &["SSN", "STATE_ID", "PASSPORT", "DRIVERS_LICENSE"],
        "IN" => &["AADHAAR", "PAN", "PASSPORT", "DRIVERS_LICENSE"],
        "GB" => &["NI_NUMBER", "PASSPORT", "DRIVERS_LICENSE"],
        "CA" => &["SIN", "PASSPORT", "DRIVERS_LICENSE"],
        "AU" => &["TFN", "PASSPORT", "DRIVERS_LICENSE"],
        "SG" => &["NRIC", "PASSPORT", "DRIVERS_LICENSE"],
        _ => DEFAULT_ID_TYPES,
    }
}

/// Exactly two capital letters, as stored ("LK", "US").
pub fn is_country_code(s: &str) -> bool {
    s.len() == 2 && s.chars().all(|c| c.is_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sri_lanka_and_the_us_offer_what_was_asked() {
        assert_eq!(allowed("LK"), &["NIC", "DRIVERS_LICENSE", "PASSPORT"]);
        assert_eq!(allowed("US"), &["SSN", "STATE_ID", "PASSPORT", "DRIVERS_LICENSE"]);
        assert_eq!(allowed("FR"), DEFAULT_ID_TYPES);
        assert_eq!(allowed(""), DEFAULT_ID_TYPES);
    }

    #[test]
    fn every_listed_type_is_known() {
        for c in ["LK", "US", "IN", "GB", "CA", "AU", "SG", "XX"] {
            for t in allowed(c) {
                assert!(ID_TYPES.contains(t), "{c}: {t}");
            }
        }
    }

    #[test]
    fn country_codes_are_two_capitals() {
        assert!(is_country_code("LK"));
        assert!(!is_country_code("lk"));
        assert!(!is_country_code("LKA"));
        assert!(!is_country_code("L1"));
    }
}
