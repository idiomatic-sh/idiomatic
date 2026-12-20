//! Fixed vocabulary admission.
use super::errors::FixedNamesError;
#[cfg(target_pointer_width = "64")]
use super::schema::CheckedFixedWord;
use super::schema::CheckedNames;
use super::types::FixedWord;
#[cfg(target_pointer_width = "64")]
use ryo_table::table::types::Count;
use ryo_table::table::types::NameText;

#[test]
fn fixed_names_each_stated_once_are_checked_as_given() {
    let raw = [NameText::from("alpha"), NameText::from("beta")];
    let valid =
        CheckedNames::try_from(raw.as_slice()).expect("unique non-empty fixed names are accepted");
    assert_eq!(valid.as_ref(), raw.as_slice(), "checked preserves order");
}

#[test]
fn no_fixed_name_is_checked() {
    let raw: [NameText<'_>; 0] = [];
    let valid = CheckedNames::try_from(raw.as_slice()).expect("empty fixed-name slice is accepted");
    assert!(valid.as_ref().is_empty(), "checked empty slice stays empty");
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

#[cfg(target_pointer_width = "64")]
#[test]
fn fixed_words_reject_the_first_index_beyond_capacity() {
    let last = usize::try_from(u32::MAX).expect("64-bit indices hold every fixed word");
    assert_eq!(
        CheckedFixedWord::try_from(Count::from(last)),
        Ok(CheckedFixedWord(FixedWord::from(u32::MAX)))
    );
    assert!(matches!(
        CheckedFixedWord::try_from(Count::from(last + 1)),
        Err(FixedNamesError::CapacityExceeded)
    ));
}
