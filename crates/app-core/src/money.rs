//! Exact money: integer minor units (cents). No binary floating point is used for
//! arithmetic, storage or comparison.
//!
//! JSON compatibility with the reference:
//! * amounts read from `numeric(15,2)` columns are serialised by TypeORM/pg as strings with
//!   exactly two decimals (`"83850.00"`) — see [`Money::to_db_string`];
//! * amounts computed in JS are plain JSON numbers — see [`Money::to_json_number`], which
//!   formats from the exact decimal string (the only place an `f64` appears, for output);
//! * request bodies carry JSON numbers that must have at most 2 decimal places
//!   (class-validator `IsNumber({ maxDecimalPlaces: 2 })`) — see [`Money::from_json`].

use serde_json::{Number, Value};
use std::fmt;

/// ISO 4217 currencies whose minor unit is 0.
const ZERO_DECIMAL: &[&str] =
    &["BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW", "PYG", "RWF", "UGX", "VND", "VUV", "XAF", "XOF", "XPF"];
/// ISO 4217 currencies with three decimals: amounts in hundredths cannot hold them.
pub const THREE_DECIMAL: &[&str] = &["BHD", "IQD", "JOD", "KWD", "LYD", "OMR", "TND"];

/// D29 / D95: how a company's amounts are rounded. Amounts are always held in hundredths, but
/// when the company's currency has no minor unit (yen, won, …) every amount the books work out
/// — line totals, tax, conversions — is rounded to a whole unit, and amounts typed in must be
/// whole. Each company has its own: the accounting code receives it from that company's books
/// (`operations::fx::rounding`), never from a setting shared by the whole program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rounding {
    whole_units: bool,
}

impl Rounding {
    /// To the cent (a currency with two decimals).
    pub const CENTS: Rounding = Rounding { whole_units: false };
    /// To a whole unit (a currency without decimals).
    pub const WHOLE_UNITS: Rounding = Rounding { whole_units: true };

    /// The rounding of currency `code` (blank or unknown: to the cent).
    pub fn for_currency(code: &str) -> Rounding {
        Rounding { whole_units: ZERO_DECIMAL.contains(&code.trim().to_ascii_uppercase().as_str()) }
    }

    pub fn whole_units(self) -> bool {
        self.whole_units
    }

    /// The cents a rounded amount must be a multiple of: 100 for a currency without decimals.
    pub fn step(self) -> i64 {
        if self.whole_units {
            100
        } else {
            1
        }
    }
}

tokio::task_local! {
    /// The rounding of the company a request is for, set around each API request.
    static REQUEST_ROUNDING: Rounding;
}

/// Runs `f` (an API request) with `rounding` as the request's company rounding, for the checks
/// of amounts typed in ([`request_whole_units`]).
pub async fn with_request_rounding<F: std::future::Future>(rounding: Rounding, f: F) -> F::Output {
    REQUEST_ROUNDING.scope(rounding, f).await
}

/// The rounding of the current request's company (to the cent outside a request), to hand to a
/// task the request spawns.
pub fn request_rounding() -> Rounding {
    REQUEST_ROUNDING.try_with(|r| *r).unwrap_or(Rounding::CENTS)
}

/// Whether amounts typed into the current request must be whole units (its company's currency
/// has no decimals). Only the check of what was typed uses it; outside a request (or in a task
/// the request spawned) it is false, so nothing is refused that the books would round anyway.
pub fn request_whole_units() -> bool {
    REQUEST_ROUNDING.try_with(|r| r.whole_units()).unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Money(i64);

/// Largest magnitude a `numeric(15,2)` column can hold, in cents.
pub const MAX_NUMERIC_15_2_CENTS: i64 = 99_999_999_999_999;

impl Money {
    pub const ZERO: Money = Money(0);

    pub const fn from_cents(cents: i64) -> Self {
        Money(cents)
    }

    pub const fn cents(self) -> i64 {
        self.0
    }

    pub fn checked_add(self, other: Money) -> Option<Money> {
        self.0.checked_add(other.0).map(Money)
    }

    pub fn checked_sub(self, other: Money) -> Option<Money> {
        self.0.checked_sub(other.0).map(Money)
    }

    /// Parses an exact decimal string with at most two fraction digits, e.g. `"83850"`,
    /// `"-0.5"`, `"12.34"`. Rejects exponents, more decimals and anything else.
    pub fn parse_decimal(s: &str) -> Option<Money> {
        let s = s.trim();
        let (neg, digits) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s),
        };
        let (int_part, frac_part) = match digits.split_once('.') {
            Some((i, f)) => (i, f),
            None => (digits, ""),
        };
        if int_part.is_empty() || !int_part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if frac_part.len() > 2 || !frac_part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if digits.contains('.') && frac_part.is_empty() {
            return None;
        }
        let whole: i64 = int_part.parse().ok()?;
        let mut frac: i64 = if frac_part.is_empty() { 0 } else { frac_part.parse().ok()? };
        if frac_part.len() == 1 {
            frac *= 10;
        }
        let cents = whole.checked_mul(100)?.checked_add(frac)?;
        Some(Money(if neg { -cents } else { cents }))
    }

    /// Accepts a JSON number with at most two decimal places, as class-validator's
    /// `IsNumber({ maxDecimalPlaces: 2 })` does. Strings are rejected (no implicit conversion).
    pub fn from_json(value: &Value) -> Option<Money> {
        let n = value.as_number()?;
        if let Some(i) = n.as_i64() {
            return i.checked_mul(100).map(Money);
        }
        // serde_json prints floats in their shortest round-trip form, which is the same
        // decimal text JS would show, so decimal places are counted on that text.
        let text = n.to_string();
        if text.contains(['e', 'E']) {
            return None;
        }
        Money::parse_decimal(&text)
    }

    /// `quantity × unit price` rounded half-up (away from zero) to the cent. The quantity is
    /// held like money, in hundredths: `Money::from_cents(250)` is a quantity of 2.50.
    /// Exact decimal arithmetic (deviation D4). The reference's `Number((q * p).toFixed(2))`
    /// agrees except on rare .xx5 products, e.g. 0.29 × 0.50 = 0.145 → 0.15 here, 0.14 there.
    /// Rounded to a whole unit instead when the company's currency has no decimals (D29).
    pub fn line_amount(quantity: Money, unit_price: Money, rounding: Rounding) -> Option<Money> {
        let product = i128::from(quantity.0) * i128::from(unit_price.0); // units of 0.0001
        let step = 100 * i128::from(rounding.step()); // to the cent, or to a whole unit (D29)
        let half = if product < 0 { -step / 2 } else { step / 2 };
        let units = (product + half) / step;
        i64::try_from(units * i128::from(rounding.step())).ok().map(Money)
    }

    /// True when the amount can exist in a currency rounded this way (whole units where it has
    /// no decimals, D29).
    pub fn fits_currency(self, rounding: Rounding) -> bool {
        self.0 % rounding.step() == 0
    }

    /// `"1234.50"` — the pg/TypeORM rendering of a `numeric(15,2)` column.
    pub fn to_db_string(self) -> String {
        self.to_string()
    }

    /// A JSON number equal to the exact decimal value (as the reference's JS numbers are).
    pub fn to_json_number(self) -> Value {
        if self.0 % 100 == 0 {
            return Value::Number(Number::from(self.0 / 100));
        }
        // Parsing the exact decimal text gives the nearest double, which serde_json prints
        // back as the same shortest decimal text.
        self.to_string().parse::<f64>().ok().and_then(Number::from_f64).map(Value::Number).unwrap_or(Value::Null)
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        write!(f, "{sign}{}.{:02}", abs / 100, abs % 100)
    }
}

/// `serialize_with` helper: a `numeric(15,2)` column as TypeORM returns it (`"1000.50"`).
pub fn as_db_string<S: serde::Serializer>(m: &Money, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&m.to_db_string())
}

/// `serialize_with` helper: an amount the reference computed in JavaScript (a JSON number).
pub fn as_json_number<S: serde::Serializer>(m: &Money, s: S) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(&m.to_json_number(), s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_exact_decimals() {
        assert_eq!(Money::parse_decimal("83850"), Some(Money(8_385_000)));
        assert_eq!(Money::parse_decimal("0.5"), Some(Money(50)));
        assert_eq!(Money::parse_decimal("12.34"), Some(Money(1234)));
        assert_eq!(Money::parse_decimal("-0.01"), Some(Money(-1)));
        assert_eq!(Money::parse_decimal("1.005"), None);
        assert_eq!(Money::parse_decimal("1e3"), None);
        assert_eq!(Money::parse_decimal("1."), None);
        assert_eq!(Money::parse_decimal(".5"), None);
        assert_eq!(Money::parse_decimal("abc"), None);
    }

    #[test]
    fn json_input_follows_max_two_decimal_places() {
        assert_eq!(Money::from_json(&json!(100)), Some(Money(10_000)));
        assert_eq!(Money::from_json(&json!(0.1)), Some(Money(10)));
        assert_eq!(Money::from_json(&json!(1234.56)), Some(Money(123_456)));
        assert_eq!(Money::from_json(&json!(1.005)), None);
        assert_eq!(Money::from_json(&json!("100")), None);
        assert_eq!(Money::from_json(&json!(null)), None);
    }

    #[test]
    fn renders_like_pg_numeric_and_js_numbers() {
        assert_eq!(Money(8_385_000).to_db_string(), "83850.00");
        assert_eq!(Money(-5).to_db_string(), "-0.05");
        assert_eq!(Money(8_385_000).to_json_number(), json!(83850));
        assert_eq!(Money(10).to_json_number().to_string(), "0.1");
        assert_eq!(Money(123_456).to_json_number().to_string(), "1234.56");
        assert_eq!(Money(MAX_NUMERIC_15_2_CENTS).to_json_number().to_string(), "999999999999.99");
    }

    #[test]
    fn line_amounts_round_half_up_exactly() {
        let q = |s: &str| Money::parse_decimal(s).unwrap_or_default();
        assert_eq!(Money::line_amount(q("2.5"), q("1000.25"), Rounding::CENTS), Some(q("2500.63")));
        assert_eq!(Money::line_amount(q("0.29"), q("0.5"), Rounding::CENTS), Some(q("0.15")));
        assert_eq!(Money::line_amount(q("12"), q("15.5"), Rounding::CENTS), Some(q("186")));
        assert_eq!(Money::line_amount(q("0.01"), q("0.01"), Rounding::CENTS), Some(Money::ZERO));
        assert_eq!(Money::line_amount(q("1"), q("0"), Rounding::CENTS), Some(Money::ZERO));
    }

    #[test]
    fn each_rounding_is_its_own() {
        let q = |s: &str| Money::parse_decimal(s).unwrap_or_default();
        // The same line in a yen company and a dollar company, side by side.
        assert_eq!(Money::line_amount(q("3"), q("333.5"), Rounding::WHOLE_UNITS), Some(q("1001")));
        assert_eq!(Money::line_amount(q("3"), q("333.5"), Rounding::CENTS), Some(q("1000.5")));
        assert_eq!(Rounding::for_currency("jpy"), Rounding::WHOLE_UNITS);
        assert_eq!(Rounding::for_currency("USD"), Rounding::CENTS);
        assert_eq!(Rounding::for_currency(""), Rounding::CENTS);
        assert!(q("100").fits_currency(Rounding::WHOLE_UNITS));
        assert!(!q("100.5").fits_currency(Rounding::WHOLE_UNITS));
        assert!(q("100.5").fits_currency(Rounding::CENTS));
    }

    #[tokio::test]
    async fn a_request_sees_its_own_company_rounding() {
        assert!(!request_whole_units(), "outside a request nothing is refused");
        let yen = with_request_rounding(Rounding::WHOLE_UNITS, async { request_whole_units() });
        let dollars = with_request_rounding(Rounding::CENTS, async { request_whole_units() });
        let (yen, dollars) = tokio::join!(yen, dollars);
        assert!(yen);
        assert!(!dollars);
    }

    #[test]
    fn every_cent_value_round_trips_through_json_number() {
        for cents in (-100_000..100_000).step_by(7) {
            let m = Money(cents);
            assert_eq!(Money::from_json(&m.to_json_number()), Some(m), "{cents}");
        }
    }
}
