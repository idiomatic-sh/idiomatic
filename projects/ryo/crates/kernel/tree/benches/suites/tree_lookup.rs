//! Measure cold and warm postings over one restored file.
use crate::factory;
use crate::factory::Trace;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::BTreeMap;
/// Cold offset index build followed by reverse-order queries over the same index.
pub(crate) struct OffsetReplay;
impl<F: TreesServicePort> ReplayCase<RecordingKit, F> for OffsetReplay {
    const OPERATION: OperationId = OperationId::new("tree.read.offset_index");
    type Prepared = (F::File, Vec<u32>, F::Lookup);
    type Expected = Vec<Vec<u32>>;
    type Output<'a> = (Vec<Vec<u32>>, Vec<Vec<u32>>);
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<RecordingKit, F>>::OPERATION)? != 1 {
            return Err(ReplayError::new("expected one offset index build"));
        }
        let trace = Trace::load(capture)?;
        let tree = factory::restored(&trace, &kit);
        let mut postings = BTreeMap::<u32, Vec<u32>>::new();
        for (id, element) in trace.elements.into_iter().enumerate() {
            let id = u32::try_from(id).map_err(|err| ReplayError::new(err.to_string()))?;
            postings.entry(element.4).or_default().push(id);
        }
        let missing = u32::try_from(trace.source.len() + 1)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let _missing = postings.entry(missing).or_default();
        let (offsets, expected) = postings.into_iter().unzip();
        Ok(Preparation {
            prepared: (tree, offsets, kit.lookup().clone()),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let read_start = |&start: &u32| {
            state
                .0
                .lookup()
                .starting_at(state.0.as_ref(), start.into())
                .map(u32::from)
                .collect()
        };
        (
            state.1.iter().map(read_start).collect(),
            state
                .1
                .iter()
                .rev()
                .map(|&at| {
                    state
                        .2
                        .starting_at(state.0.as_ref(), at.into())
                        .map(u32::from)
                        .collect()
                })
                .collect(),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        factory::check(checks, "all-start-postings", actual.0 == *expected);
        factory::check(
            checks,
            "cached-start-postings",
            actual.1.iter().rev().eq(expected),
        );
    }
}
