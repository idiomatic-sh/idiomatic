//! Bounded checks of release selection and repository paths through the values API.

use tastemaker_values::domain::packages::service as packages;
use tastemaker_values::domain::packages::types::{VersionNumber, VersionPart, VersionText};

mod paths;

/// Build text from a bounded sequence of ASCII characters.
fn ascii<const N: usize>(bytes: [u8; N]) -> String {
    bytes.into_iter().map(char::from).collect()
}

/// Exercise the decimal parser with independently chosen single-digit components.
fn check_components(major: u8, minor: u8, patch: u8) {
    let bytes = [b'0' + major, b'.', b'0' + minor, b'.', b'0' + patch];
    let text = VersionText(ascii(bytes).into());
    let expected = VersionNumber {
        major: VersionPart(u64::from(major)),
        minor: VersionPart(u64::from(minor)),
        patch: VersionPart(u64::from(patch)),
    };
    assert_eq!(
        packages::version_number(&text),
        Some(expected),
        "component order"
    );
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn decimal_components_round_trip() {
    let [major, minor, patch] = kani::any::<[u8; 3]>();
    kani::assume(major < 10 && minor < 10 && patch < 10);
    check_components(major, minor, patch);
}

#[test]
fn all_single_digit_components_round_trip() {
    for major in 0..10 {
        for minor in 0..10 {
            for patch in 0..10 {
                check_components(major, minor, patch);
            }
        }
    }
}

/// In ascending numeric order, with lexical reversals at each component boundary.
const RELEASES: [&str; 6] = ["0.9.9", "0.9.10", "0.10.0", "1.0.0", "9.0.0", "10.0.0"];

/// Compare against known ranks, independently of the production parser and ordering.
fn check_upgrade(current: (usize, &str), first: (usize, &str), second: (usize, &str)) {
    let release = |(_, text): (usize, &str)| VersionText(text.into());
    let offered = [release(first), VersionText("bad".into()), release(second)];
    assert_eq!(
        packages::offered_version(&release(current), None, &offered),
        Some(release(current.max(first).max(second))),
        "highest release including the current pin"
    );
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(12)]
fn automatic_upgrade_selects_the_numeric_maximum() {
    let rank = || {
        let index = kani::any::<usize>();
        kani::assume(index < RELEASES.len());
        (index, RELEASES[index])
    };
    check_upgrade(rank(), rank(), rank());
}

#[test]
fn automatic_upgrade_handles_ties_and_digit_boundaries() {
    for current in RELEASES.into_iter().enumerate() {
        for first in RELEASES.into_iter().enumerate() {
            for second in RELEASES.into_iter().enumerate() {
                check_upgrade(current, first, second);
            }
        }
    }
}

/// An explicit pin may downgrade, but must be both parseable and present verbatim.
fn check_pin(byte: u8, present: bool) {
    let current = VersionText("2.0.0".into());
    let bytes = [b'1', b'.', byte, b'.', b'0'];
    let requested = VersionText(ascii(bytes).into());
    let offered = if present { &requested } else { &current };
    let chosen =
        packages::offered_version(&current, Some(&requested), std::slice::from_ref(offered));
    let expected = (present && byte.is_ascii_digit()).then_some(requested);
    assert_eq!(chosen, expected, "explicit pin");
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(10)]
fn explicit_pins_require_valid_offered_versions() {
    let byte = kani::any::<u8>();
    kani::assume(byte.is_ascii());
    check_pin(byte, kani::any());
}

#[test]
fn explicit_pins_accept_downgrades_and_reject_missing_or_malformed_versions() {
    for byte in 0..=127 {
        check_pin(byte, true);
        check_pin(byte, false);
    }
}
