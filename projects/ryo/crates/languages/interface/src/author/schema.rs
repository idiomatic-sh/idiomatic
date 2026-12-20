//! Checked spellings for a fixed vocabulary.
use super::errors::FixedNamesError;
use super::types::FixedWord;
use hashbrown::HashMap;
use ryo_table::table::types::{Count, NameText};

/// A vocabulary index that can be assigned a distinct fixed word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CheckedFixedWord(pub(super) FixedWord);

impl TryFrom<Count> for CheckedFixedWord {
    type Error = FixedNamesError;

    fn try_from(index: Count) -> Result<Self, Self::Error> {
        u32::try_from(usize::from(index))
            .map(FixedWord::from)
            .map(Self)
            .map_err(|_overflow| FixedNamesError::CapacityExceeded)
    }
}

/// Validated fixed-name slice where every entry is non-empty and unique.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheckedNames<'n>(pub(super) &'n [NameText<'n>]);

impl<'n> TryFrom<&'n [NameText<'n>]> for CheckedNames<'n> {
    type Error = FixedNamesError;

    fn try_from(names: &'n [NameText<'n>]) -> Result<Self, Self::Error> {
        let mut seen = HashMap::<&str, FixedWord>::with_capacity(names.len());
        for (index, &name) in names.iter().enumerate() {
            let CheckedFixedWord(place) = CheckedFixedWord::try_from(Count::from(index))?;
            let text: &str = name.into();
            if text.is_empty() {
                return Err(FixedNamesError::Empty { place });
            }
            if let Some(&first) = seen.get(text) {
                return Err(FixedNamesError::Twice {
                    first,
                    again: place,
                });
            }
            let _prev = seen.insert(text, place);
        }
        Ok(Self(names))
    }
}

impl<'n> AsRef<[NameText<'n>]> for CheckedNames<'n> {
    fn as_ref(&self) -> &[NameText<'n>] {
        self.0
    }
}
