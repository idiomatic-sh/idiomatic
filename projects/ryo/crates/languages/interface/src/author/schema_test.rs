//! Fixed vocabulary admission.
use super::errors::FixedNamesError;
use super::schema::CheckedNames;
use super::types::FixedWord;
use ryo_table::table::types::NameText;

#[test]
fn fixed_names_each_stated_once_are_checked_as_given() {
    let raw = [NameText::from("alpha"), NameText::from("beta")];
    let valid =
        CheckedNames::try_from(raw.as_slice()).expect("unique non-empty fixed names are accepted");
    assert_eq!(valid.as_slice(), raw.as_slice(), "checked preserves order");
}

#[test]
fn no_fixed_name_is_checked() {
    let raw: [NameText<'_>; 0] = [];
    let valid = CheckedNames::try_from(raw.as_slice()).expect("empty fixed-name slice is accepted");
    assert!(
        valid.as_slice().is_empty(),
        "checked empty slice stays empty"
    );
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
