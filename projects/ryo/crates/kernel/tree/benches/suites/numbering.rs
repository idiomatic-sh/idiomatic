//! Read the preorder node numbers against the parser's independently captured tree.
use crate::builder::{Trace, check, restored};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Read parser node ordinals and parents.
pub(crate) struct NumberingReplay;
impl<F: TreesServicePort> ReplayCase<ryo_replay::RecordingKit, F> for NumberingReplay {
    const OPERATION: OperationId = OperationId::new("tree.numbering.place");
    type Prepared = (F::File, u32, Vec<(u32, u32)>);
    type Expected = Vec<(u32, u32)>;
    type Output<'a> = &'a [(u32, u32)];
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let trace = Trace::load(capture)?;
        let tree = restored(&trace, &kit);
        let n = u32::try_from(
            capture
                .operation_count(<Self as ReplayCase<ryo_replay::RecordingKit, F>>::OPERATION)?,
        )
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

/// Check the completed index against independently captured element kinds.
pub(crate) struct PostingsReplay;
impl<F: TreesServicePort> ReplayCase<ryo_replay::RecordingKit, F> for PostingsReplay {
    const OPERATION: OperationId = OperationId::new("tree.numbering.postings");
    type Prepared = (F::File, usize, Vec<crate::builder::Event>);
    type Expected = BTreeMap<u16, Vec<u32>>;
    type Output<'a> = &'a F::File;
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<ryo_replay::RecordingKit, F>>::OPERATION)?
            != 1
        {
            return Err(ReplayError::new("expected one publication"));
        }
        let trace = Trace::load(capture)?;
        let expected = kind_positions(&trace)?;
        Ok(Preparation {
            prepared: (kit.empty(), trace.vocabulary, trace.events),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let sink = state.0.writer(state.1.into());
        crate::builder::emit(sink, &state.2);
        let mut fields = sink.take_fields();
        for (index, field) in (0_u32..).zip(&mut fields) {
            *field = u16::from(sink.kind_of(index.into())).into();
        }
        sink.publish_fields(fields);
        let _tree = sink.finished();
        &state.0
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_kind_index(expected, actual, checks);
        check(
            checks,
            "classified-fields",
            expected.iter().all(|(&kind, ids)| {
                actual
                    .ids_of_field(kind.into())
                    .iter()
                    .copied()
                    .map(u32::from)
                    .eq(ids.iter().copied())
            }),
        );
    }
}

use std::collections::BTreeMap;

/// Group the reference parser's finished elements without consulting the writer events.
pub(super) fn kind_positions(trace: &Trace) -> Result<BTreeMap<u16, Vec<u32>>, ReplayError> {
    let mut expected = BTreeMap::<u16, Vec<u32>>::new();
    for (id, element) in trace.elements.iter().enumerate() {
        let id = u32::try_from(id).map_err(|err| ReplayError::new(err.to_string()))?;
        expected.entry(element.0).or_default().push(id);
    }

    Ok(expected)
}

/// Check both representations of the completed kind index outside the measured operation.
pub(super) fn verify_kind_index(
    expected: &BTreeMap<u16, Vec<u32>>,
    actual: &impl TreeReadServicePort,
    checks: &mut OracleChecks,
) {
    use ryo_tree::tree_read::types::{KindBits, Presence};
    let mask = expected.keys().copied().map(KindBits::from).collect();
    let overlap = if expected.is_empty() {
        Presence::Absent
    } else {
        Presence::Present
    };
    check(
        checks,
        "present-kinds",
        actual.kinds().map(u16::from).eq(expected.keys().copied())
            && expected
                .keys()
                .copied()
                .all(|kind| actual.presence_of(kind.into()) == Presence::Present)
            && actual.intersects(&mask) == overlap
            && actual.lookup().intersects(actual.as_ref(), &mask) == overlap,
    );
    check(
        checks,
        "ordered-kind-positions",
        expected.iter().all(|(&kind, ids)| {
            actual
                .ids_of_kind(kind.into())
                .iter()
                .copied()
                .map(u32::from)
                .eq(ids.iter().copied())
        }),
    );
}

use ryo_tree::{tree_read::interface::TreeReadServicePort, trees::interface::TreesServicePort};

use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
