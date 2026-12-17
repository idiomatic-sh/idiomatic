//! Admit one worker factory and its frozen vocabulary to registration.
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::errors::FixedNamesError;
use crate::author::schema::CheckedNames;
use crate::author::concepts::fixed_words::interface::FixedWordsServicePort as _;
use crate::connection::concepts::fillers::interface::FillersServicePort as _;
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use instrumentation::{Instruments, PointName};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_tree::trees::interface::TreesServicePort;

/// Wraps a worker factory and its checked vocabulary as a walk engine.
///
/// Conversion keeps the registration worker and freezes its fixed names before
/// calling the supplied function once to select the symbol table.
///
/// # Errors
///
/// [`NumberedWalk::try_from`] returns [`FixedNamesError::Empty`] with the position
/// of an empty name or [`FixedNamesError::Twice`] with the first and repeated
/// positions of a duplicate name.
pub struct NumberedWalk<W, I, D, S, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Factory selected by the provider for every reader.
    pub(super) workers: W,
    /// Tree factory selected at registration.
    pub(super) trees: Trees,
    /// Row encoding selected at registration.
    pub(super) cells: E,
    /// Registration instance used exclusively for metadata.
    pub(super) walk: W::Worker,
    /// Shared spelling policy supplied at registration.
    pub(super) table: S,
    /// Factory for per-worker dictionaries.
    pub(super) dictionaries: D,
    /// Grammar and fixed names validated once before the language was published.
    pub(super) vocabulary: WalkVocabulary,
    /// Frozen base dictionary containing `""` at slot 0 followed by checked fixed names.
    pub(super) base: FrozenDictionary,
    /// Measuring adapter injected at link time.
    pub(super) instruments: I,
}

/// Validated spellings published with the empty slot reserved.
pub(crate) struct FixedVocabulary(pub(crate) FrozenDictionary);

/// Grammar and dictionary frozen together before binding the symbol policy.
pub(super) struct CheckedVocabulary {
    /// Grammar of the registration worker.
    pub(super) vocabulary: WalkVocabulary,
    /// Fixed names frozen in their declared order.
    pub(super) base: FrozenDictionary,
}

impl<W, I, D, S, F, Trees, E> TryFrom<(W, D, F, I, Trees, E)> for NumberedWalk<W, I, D, S, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    F: FnOnce() -> S,
    S: TokenWordsServicePort + Send + Sync + 'static,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: Dictionaries<Instruments = I>,
    I: Instruments,
{
    type Error = FixedNamesError;

    fn try_from(
        (workers, dictionaries, select_table, instruments, trees, cells): (W, D, F, I, Trees, E),
    ) -> Result<Self, Self::Error> {
        let start = instruments.enter(PointName::from(LanguagePoint::Vocabulary));
        let walk = workers.worker();
        let vocabulary = walk.vocabulary();
        instruments.leave(start, &[]);

        let checked = CheckedNames::try_from(vocabulary.fixed.0.as_slice())?;
        let FixedVocabulary(base) = FixedVocabulary::from((&dictionaries, &instruments, checked));
        Ok(Self::new(
            workers,
            walk,
            dictionaries,
            select_table(),
            instruments,
            CheckedVocabulary { vocabulary, base },
            trees,
            cells,
        ))
    }
}
impl<I, D> From<(&D, &I, CheckedNames<'_>)> for FixedVocabulary
where
    I: Instruments,
    D: Dictionaries<Instruments = I>,
{
    fn from((words, kit, names): (&D, &I, CheckedNames<'_>)) -> Self {
        Self(crate::author::concepts::fixed_words::factory::new(words.clone(), kit.clone()).freeze(names))
    }
}
