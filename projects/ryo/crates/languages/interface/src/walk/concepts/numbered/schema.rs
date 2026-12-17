//! Register the worker whose grammar supplied these validated spellings.
use crate::author::errors::FixedNamesError;
use crate::author::interface::AuthorServicePort;
use crate::author::schema::CheckedNames;
use crate::connection::concepts::fillers::interface::FillersServicePort;
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;

use instrumentation::{Instruments, PointName};
use ryo_symbols::lookup::types::FrozenDictionary;

/// Policies shared by the readers of one registered language.
#[derive(Clone, Copy, Debug)]
pub struct ReaderParts<D, S, T, E> {
    /// Per-reader spelling dictionaries.
    pub dictionaries: D,
    /// Token spelling policy selected by the registrar.
    pub tokens: S,
    /// Syntax storage and lookup operations.
    pub trees: T,
    /// Typed receiver for the first parsed file.
    pub visits: E,
}

/// Proof that the registration worker's vocabulary is valid and its names have been frozen.
#[derive(Debug)]
pub struct CheckedVocabulary {
    /// Validated grammar.
    pub(super) vocabulary: WalkVocabulary,
    /// Frozen spelling base used by both per-file dictionaries.
    pub(super) base: FrozenDictionary,
}
impl<W: FillersServicePort, F: AuthorServicePort, I: Instruments> TryFrom<(&W, F, &I)>
    for CheckedVocabulary
{
    type Error = FixedNamesError;
    fn try_from((walk, author, instruments): (&W, F, &I)) -> Result<Self, Self::Error> {
        let start = instruments.enter(PointName::from(LanguagePoint::Vocabulary));

        let vocabulary = walk.vocabulary();
        instruments.leave(start, &[]);
        let checked = CheckedNames::try_from(vocabulary.fixed.0.as_slice())?;
        let base = author.freeze(checked);
        Ok(Self { vocabulary, base })
    }
}
