//! Admit one worker factory and its frozen vocabulary to registration.

use super::types::NumberedWalk;
use crate::author::concepts::symbol_table::interface::SymbolTable;
use crate::author::errors::FixedNamesError;
use crate::author::service::FixedVocabulary;
use crate::author::types::CheckedNames;
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::interface::Fillers as _;
use crate::walk::interface::{WalkFactoryServicePort, WalkProviderServicePort};
use instrumentation::{Instruments, PointName};
use ryo_symbols::{Dictionaries, FrozenDictionary};

/// Grammar and dictionary frozen together before binding the symbol policy.
pub(super) struct CheckedVocabulary {
    /// Grammar of the registration worker.
    pub(super) vocabulary: WalkVocabulary,
    /// Fixed names frozen in their declared order.
    pub(super) base: FrozenDictionary,
}

impl<W, I, D, S, F> TryFrom<(W, D, F, I)> for NumberedWalk<W, I, D, S>
where
    F: FnOnce() -> S,
    S: SymbolTable + Send + Sync + 'static,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: Dictionaries<Instruments = I>,
    I: Instruments,
{
    type Error = FixedNamesError;

    fn try_from(
        (workers, dictionaries, select_table, instruments): (W, D, F, I),
    ) -> Result<Self, Self::Error> {
        let start = instruments.enter(PointName::from(LanguagePoint::Vocabulary));
        let walk = workers.worker();
        let vocabulary = walk.vocabulary();
        instruments.leave(start, &[]);

        let checked = CheckedNames::try_from(vocabulary.fixed.0.as_slice())?;
        let base = FixedVocabulary::new(&dictionaries, &instruments).freeze(checked);
        Ok(Self::new(
            workers,
            walk,
            dictionaries,
            select_table(),
            instruments,
            CheckedVocabulary { vocabulary, base },
        ))
    }
}
