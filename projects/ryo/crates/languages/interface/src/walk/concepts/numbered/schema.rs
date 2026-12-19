//! Register the worker whose grammar supplied these validated spellings.
use crate::author::errors::FixedNamesError;
use crate::author::interface::AuthorServicePort;
use crate::author::schema::CheckedNames;
use crate::connection::concepts::fillers::interface::FillersServicePort as _;
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;

use crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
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
pub struct CheckedVocabulary<W, Worker, D> {
    /// The only factory permitted to spawn workers for this grammar.
    pub(super) workers: W,
    /// Metadata source inspected during registration.
    pub(super) walk: Worker,
    /// Dictionary policy used to freeze and later extend the same vocabulary.
    pub(super) dictionaries: D,
    /// Validated grammar.
    pub(super) vocabulary: WalkVocabulary,
    /// Frozen spelling base used by both per-file dictionaries.
    pub(super) base: FrozenDictionary,
}
impl<W, D, A, I> TryFrom<(W, A, &I)> for CheckedVocabulary<W, W::Worker, D>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    A: AuthorServicePort<Dictionaries = D, Instruments = I>,
    I: Instruments,
{
    type Error = FixedNamesError;
    fn try_from((workers, author, instruments): (W, A, &I)) -> Result<Self, Self::Error> {
        let walk = workers.worker();
        let start = instruments.enter(PointName::from(LanguagePoint::Vocabulary));

        let vocabulary = walk.vocabulary();
        instruments.leave(start, &[]);
        let checked = CheckedNames::try_from(vocabulary.fixed.0.as_slice())?;
        let (base, dictionaries) = author.freeze(checked);
        Ok(Self {
            workers,
            walk,
            dictionaries,
            vocabulary,
            base,
        })
    }
}
