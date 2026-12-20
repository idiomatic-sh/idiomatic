//! Checked spellings for a fixed vocabulary.
use super::errors::FixedNamesError;
use super::types::FixedWord;
use hashbrown::HashMap;
use ryo_table::table::types::NameText;

/// Validated fixed-name slice where every entry is non-empty and unique.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheckedNames<'n>(pub(super) &'n [NameText<'n>]);

impl<'n> TryFrom<&'n [NameText<'n>]> for CheckedNames<'n> {
    type Error = FixedNamesError;

    fn try_from(names: &'n [NameText<'n>]) -> Result<Self, Self::Error> {
        let mut seen = HashMap::<&str, u32>::with_capacity(names.len());
        for (index, &name) in names.iter().enumerate() {
            let place =
                u32::try_from(index).map_err(|_overflow| FixedNamesError::CapacityExceeded)?;
            let text: &str = name.into();
            if text.is_empty() {
                return Err(FixedNamesError::Empty {
                    place: FixedWord::from(place),
                });
            }
            if let Some(&first) = seen.get(text) {
                return Err(FixedNamesError::Twice {
                    first: FixedWord::from(first),
                    again: FixedWord::from(place),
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
