//! Fixed-name validation errors.

use super::types::FixedWord;

/// Why a language's fixed names were refused at link time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FixedNamesError {
    /// A fixed name cannot be assigned a distinct word.
    #[error("too many fixed names")]
    CapacityExceeded,
    /// A fixed name is empty (word 0 is reserved for the empty spelling).
    #[error("the fixed name at place {} is the empty text", u32::from(*.place))]
    Empty {
        /// Place of the empty fixed name.
        place: FixedWord,
    },
    /// A fixed name appears twice.
    #[error("the fixed name at place {} is stated before, at place {}", u32::from(*.again), u32::from(*.first))]
    Twice {
        /// First place where the name appeared.
        first: FixedWord,
        /// Duplicate place where the name appeared again.
        again: FixedWord,
    },
}
