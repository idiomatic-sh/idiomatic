//! Driver binding and counterexample helpers for the `walk` benchmark suite.

use super::{
    BatchWalkFactory, Counterexample, FixedNamesError, Instruments, NumberedConsumer,
    NumberedReaderServicePort, NumberedServicePort, ReplayError, Symbols, VisitRequest, WalkError,
    WalkObserved, WalkReplay, author_fixture,
};
use ryo_language::connection::concepts::typed_reader::interface::VisitServicePort as _;

impl Counterexample<WalkReplay> for WalkObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<WalkReplay>::change(&mut self.token_words)
    }
}

/// Bind a batch consumer before replaying its file request.
pub(super) fn visit_batch_reader<R, C>(
    reader: &mut R,
    req: VisitRequest<'_>,
    symbols: &mut Symbols,
    consumer: &mut C,
) -> Result<(), WalkError>
where
    R: NumberedReaderServicePort,
    C: NumberedConsumer,
{
    R::Session::from((reader, consumer)).visit(req, symbols)
}

/// Bind one recorded worker to its replay driver.
pub(crate) fn bind<I>(
    kit: I,
    workers: BatchWalkFactory<I>,
) -> Result<impl NumberedServicePort, FixedNamesError>
where
    I: Instruments,
{
    let token_kit = kit.clone();
    let cells = ryo_relations::cells::factory::new(kit.clone());
    crate::numbering::new(
        workers.with_cells(cells.clone()),
        crate::fixture_symbols::new(kit.clone()),
        move || {
            ryo_language::author::concepts::token_words::factory::new(
                author_fixture::table(),
                token_kit,
            )
        },
        kit.clone(),
        crate::fixture_trees::new(kit),
        cells,
    )
}
