//! Read the preorder node numbers against the parser's independently captured tree.
use crate::builder::{Trace, check, restored};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_tree::{FileTree, TreeRead as _};
/// Read parser node ordinals and parents.
pub(crate) struct NumberingReplay;
impl<I: Instruments> ReplayCase<I> for NumberingReplay {
    const OPERATION: OperationId = OperationId::new("tree.numbering.place");
    type Prepared = (FileTree<I>, u32, Vec<(u32, u32)>);
    type Expected = Vec<(u32, u32)>;
    type Output<'a> = &'a [(u32, u32)];
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let trace = Trace::load(capture)?;
        let tree = restored(&trace, kit);
        let n = u32::try_from(capture.operation_count(<Self as ReplayCase<I>>::OPERATION)?)
            .map_err(|expected| ReplayError::new(expected.to_string()))?;
        Ok(Preparation {
            prepared: (tree, n, Vec::with_capacity(trace.nodes)),
            expected: trace
                .elements
                .iter()
                .take(trace.nodes)
                .map(|expected| (expected.2, expected.3))
                .collect(),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.2.extend((0..state.1).map(|i| {
            (
                state.0.parent_of(i.into()).into(),
                state.0.ordinal_of(i.into()).into(),
            )
        }));
        &state.2
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        check(
            checks,
            "preorder-parents-and-sibling-ordinals",
            actual == expected,
        );
    }
}
