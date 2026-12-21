//! D29: a currency without decimals. Since D95 each company has its own rounding, passed to the
//! arithmetic explicitly, so yen and rupee figures are worked out side by side in one process.

use app_core::money::{Money, Rounding};
use operations::tax;

fn m(s: &str) -> Money {
    Money::parse_decimal(s).unwrap_or_default()
}

#[test]
fn yen_amounts_line_totals_and_tax_are_whole_units() -> app_core::AppResult<()> {
    let yen = Rounding::for_currency("JPY");
    assert!(yen.whole_units());
    // 2.5 × ¥999 = ¥2,497.5 → ¥2,498.
    assert_eq!(Money::line_amount(m("2.5"), m("999"), yen), Some(m("2498")));
    // 8.875% of ¥1,000 = ¥88.75 → ¥89; 10% included in ¥1,100 = ¥100.
    assert_eq!(tax::tax_of(m("1000"), 88_750, false, yen)?, m("89"));
    assert_eq!(tax::split(m("1100"), 100_000, true, yen)?, (m("1000"), m("100"), m("1100")));
    // Every part of a group is whole too, and the parts still add up to the tax in the price.
    let parts =
        tax::split_parts(m("1077"), &vec![("a".into(), 60_000, false), ("b".into(), 17_500, false)], true, yen)?;
    assert!(parts.iter().all(|p| p.amount.fits_currency(yen)));
    assert_eq!(parts.iter().map(|p| p.amount.cents()).sum::<i64>(), 7_700, "1077 holds 77 of tax on a net of 1000");
    assert!(!m("10.5").fits_currency(yen));

    // A rupee company at the same moment keeps its cents.
    let rupees = Rounding::for_currency("LKR");
    assert!(!rupees.whole_units());
    assert_eq!(Money::line_amount(m("2.5"), m("999"), rupees), Some(m("2497.5")));
    assert_eq!(tax::tax_of(m("1000"), 88_750, false, rupees)?, m("88.75"));
    Ok(())
}
