//! Unit tests for shared author value types (`CheckedNames`, `ObservedEntries`, `Bytes`, `DependencyFingerprint`).

use super::errors::FixedNamesError;
use super::types::{
    Bytes, CheckedNames, DependencyFingerprint, EntryObservation, FilePath, FixedWord,
    ManifestName, NameNote, ObservedEntries, ObservedEntryState, Why,
};
use ryo_table::NameText;

#[test]
fn fixed_names_each_stated_once_are_checked_as_given() {
    let raw = [NameText::from("alpha"), NameText::from("beta")];
    let checked = CheckedNames::try_from(raw.as_slice());
    assert!(checked.is_ok(), "unique non-empty fixed names are accepted");
    if let Ok(valid) = checked {
        assert_eq!(valid.as_slice(), raw.as_slice(), "checked preserves order");
    }
}

#[test]
fn no_fixed_name_is_checked() {
    let raw: [NameText<'_>; 0] = [];
    let checked = CheckedNames::try_from(raw.as_slice());
    assert!(checked.is_ok(), "empty fixed-name slice is accepted");
    if let Ok(valid) = checked {
        assert!(
            valid.as_slice().is_empty(),
            "checked empty slice stays empty"
        );
    }
}

#[test]
fn a_fixed_name_given_twice_is_refused() {
    let raw = [
        NameText::from("alpha"),
        NameText::from("beta"),
        NameText::from("alpha"),
    ];
    assert_eq!(
        CheckedNames::try_from(raw.as_slice()),
        Err(FixedNamesError::Twice {
            first: FixedWord::from(0_u32),
            again: FixedWord::from(2_u32),
        }),
        "duplicate fixed name reports first and repeat places"
    );
}

#[test]
fn an_empty_fixed_name_is_refused() {
    let raw = [NameText::from("alpha"), NameText::from("")];
    assert_eq!(
        CheckedNames::try_from(raw.as_slice()),
        Err(FixedNamesError::Empty {
            place: FixedWord::from(1_u32),
        }),
        "empty fixed name reports its place"
    );
}

#[test]
fn observed_entries_stably_sorts_by_path_keeping_duplicates() {
    let entries = vec![
        EntryObservation {
            path: FilePath::from("b".to_owned()),
            state: ObservedEntryState::File,
        },
        EntryObservation {
            path: FilePath::from("a".to_owned()),
            state: ObservedEntryState::Directory,
        },
        EntryObservation {
            path: FilePath::from("a".to_owned()),
            state: ObservedEntryState::File,
        },
    ];
    let sorted = ObservedEntries::new(entries);
    let pairs: Vec<(&str, ObservedEntryState)> = sorted
        .as_slice()
        .iter()
        .map(|entry| (entry.path.as_ref(), entry.state))
        .collect();
    assert_eq!(
        pairs,
        vec![
            ("a", ObservedEntryState::Directory),
            ("a", ObservedEntryState::File),
            ("b", ObservedEntryState::File),
        ],
        "ObservedEntries::new stably sorts paths and retains duplicates in original order"
    );
}

#[test]
fn bytes_borrows_slice_and_returns_original_vec_allocation() {
    let original = b"nonempty-notes".to_vec();
    let original_ptr = original.as_ptr();
    let wrapped = Bytes::from(original);
    assert_eq!(
        <&[u8]>::from(wrapped.as_slice()),
        b"nonempty-notes",
        "Bytes::as_slice borrows the stored bytes"
    );
    let recovered: Vec<u8> = wrapped.into();
    assert_eq!(
        recovered.as_ptr(),
        original_ptr,
        "converting Bytes back to Vec preserves the original allocation"
    );
}

#[test]
fn dependency_fingerprint_round_trips_all_sixteen_bytes() {
    let pattern = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210_u128;
    let fingerprint = DependencyFingerprint::from(pattern);
    assert_eq!(
        u128::from(fingerprint),
        pattern,
        "all 16 asymmetric digest bytes survive round-trip"
    );
}

#[test]
fn literal_and_little_endian_value_constructors_round_trip() {
    assert_eq!(
        u32::from(NameNote::from_le_bytes(0x0102_0304_u32.to_le_bytes())),
        0x0102_0304_u32,
        "NameNote little-endian round-trip"
    );
    assert_eq!(
        u32::from(FixedWord::from_le_bytes(11_u32.to_le_bytes())),
        11_u32,
        "FixedWord little-endian round-trip"
    );
    assert_eq!(
        <&'static str>::from(ManifestName::literal(b"project.cfg")),
        "project.cfg",
        "ManifestName::literal decodes UTF-8"
    );
    assert_eq!(
        <&'static str>::from(Why::literal(b"capability absent")),
        "capability absent",
        "Why::literal decodes UTF-8"
    );
}

#[test]
#[should_panic(expected = "ManifestName::literal requires valid UTF-8 bytes")]
fn manifest_name_literal_rejects_invalid_utf8() {
    let _invalid = ManifestName::literal(&[0xff_u8]);
}

#[test]
#[should_panic(expected = "Why::literal requires valid UTF-8 bytes")]
fn why_literal_rejects_invalid_utf8() {
    let _invalid = Why::literal(&[0xff_u8]);
}
