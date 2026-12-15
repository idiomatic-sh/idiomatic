//! Time delivery of a fresh file and validate it against the captured parser stream.
use crate::builder::{Event, Trace, check, emit};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_tree::{
    tree_read::{
        interface::TreeReadServicePort as _,
        types::{KindSet, Presence},
    },
    trees::interface::TreesServicePort,
};
/// One independently writable file per recorded source.
pub(crate) struct EmptyReplay;
impl<F: TreesServicePort> ReplayCase<ryo_replay::RecordingKit, F> for EmptyReplay {
    const OPERATION: OperationId = OperationId::new("tree.trees.empty");
    type Prepared = (F, usize, Vec<Event>);
    type Expected = (Vec<u16>, bool);
    type Output<'a> = (F::File, usize, &'a [Event]);
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<ryo_replay::RecordingKit, F>>::OPERATION)?
            != 1
        {
            return Err(ReplayError::new("expected one file"));
        }
        let trace = Trace::load(capture)?;
        let embedded = trace
            .events
            .iter()
            .any(|event| matches!(event, Event::Embed(..)));
        Ok(Preparation {
            prepared: (kit, trace.vocabulary, trace.events),
            expected: (
                trace
                    .elements
                    .into_iter()
                    .map(|element| element.0)
                    .collect(),
                embedded,
            ),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        (state.0.empty(), state.1, &state.2)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (mut file, width, events) = actual;
        check(
            checks,
            "empty-file",
            file.kind_codes().is_empty() && file.has_embedded_segments() == Presence::Absent,
        );
        let sink = file.structured_writer(width.into(), &[KindSet::default()]);
        emit(sink, events);
        let tree = sink.finished();
        check(
            checks,
            "restored-kinds",
            tree.kind_codes()
                .iter()
                .copied()
                .map(u16::from)
                .eq(expected.0.iter().copied()),
        );
        check(
            checks,
            "embedded-state",
            (tree.has_embedded_segments() == Presence::Present) == expected.1,
        );
    }
}
