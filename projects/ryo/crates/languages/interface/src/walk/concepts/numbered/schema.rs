//! Register the worker whose grammar supplied these validated spellings.
use crate::author::errors::FixedNamesError;
use crate::author::interface::AuthorServicePort;
use crate::author::schema::CheckedNames;
use crate::connection::concepts::fillers::interface::FillersServicePort;
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;

use instrumentation::{Instruments, PointName};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;

/// Policies shared by the readers of one registered language.
#[derive(Clone, Copy, Debug)]
pub struct ReaderParts<S, T, E> {
    /// Token spelling policy selected by the registrar.
    pub tokens: S,
    /// Syntax storage and lookup operations.
    pub trees: T,
    /// Typed receiver for the first parsed file.
    pub visits: E,
}

/// Proof that the registration worker's vocabulary is valid and its names have been frozen.
#[derive(Debug)]
pub struct CheckedVocabulary<W, D> {
    /// Metadata source inspected during registration.
    pub(super) walk: W,
    /// Dictionary policy used to freeze and later extend the same vocabulary.
    pub(super) dictionaries: D,
    /// Validated grammar.
    pub(super) vocabulary: WalkVocabulary,
    /// Frozen spelling base used by both per-file dictionaries.
    pub(super) base: FrozenDictionary,
}
impl<W, D, F, A, I> TryFrom<(W, D, F, &I)> for CheckedVocabulary<W, D>
where
    W: FillersServicePort,
    D: InternServicePort<Instruments = I>,
    F: FnOnce(D, I) -> A,
    A: AuthorServicePort,
    I: Instruments,
{
    type Error = FixedNamesError;
    fn try_from(
        (walk, dictionaries, bind, instruments): (W, D, F, &I),
    ) -> Result<Self, Self::Error> {
        let start = instruments.enter(PointName::from(LanguagePoint::Vocabulary));

        let vocabulary = walk.vocabulary();
        instruments.leave(start, &[]);
        let checked = CheckedNames::try_from(vocabulary.fixed.0.as_slice())?;
        let author = bind(dictionaries.clone(), instruments.clone());
        let base = author.freeze(checked);
        Ok(Self {
            walk,
            dictionaries,
            vocabulary,
            base,
        })
    }
}
