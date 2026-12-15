//! Read the complete public columns and child lists of the finished Django tree.
use crate::builder::{Element, Trace, check, read, restored};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Scalar and child observations returned for one position.
type Row = (u16, u16, u32, u32, u32, u32, u32, bool, Vec<u32>, bool);
/// Read each captured finished element.
pub(crate) struct IndexesReplay;
impl<F: TreesServicePort> ReplayCase<ryo_replay::RecordingKit, F> for IndexesReplay {
    const OPERATION: OperationId = OperationId::new("tree.tree_read.indexes");
    type Prepared = (F::File, Vec<Row>, u32);
    type Expected = Vec<Element>;
    type Output<'a> = &'a [Row];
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
            prepared: (tree, Vec::with_capacity(trace.elements.len()), n),
            expected: trace.elements,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .1
            .extend((0..state.2).map(|i| read(&state.0, i.into())));
        &state.1
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        check(checks, "element-count", actual.len() == expected.len());
        check(
            checks,
            "kinds-and-fields",
            actual
                .iter()
                .zip(expected)
                .all(|(actual, expected)| (actual.0, actual.1) == (expected.0, expected.1)),
        );
        check(
            checks,
            "parents-and-ordinals",
            actual
                .iter()
                .zip(expected)
                .all(|(actual, expected)| (actual.2, actual.3) == (expected.2, expected.3)),
        );
        check(
            checks,
            "byte-spans-and-subtrees",
            actual.iter().zip(expected).all(|(actual, expected)| {
                (actual.4, actual.5, actual.6) == (expected.4, expected.5, expected.6)
            }),
        );
        check(
            checks,
            "token-and-implied-forms",
            actual
                .iter()
                .zip(expected)
                .all(|(actual, expected)| (actual.7, actual.9) == (expected.7, expected.10)),
        );
        check(
            checks,
            "ordered-children",
            actual
                .iter()
                .zip(expected)
                .all(|(actual, expected)| actual.8 == expected.9),
        );
    }
}

/// Price children of on every addressed element of a prepared file.
pub(crate) fn children_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.children_of(id));
        }
    });
}

/// Price child rows on every addressed element of a prepared file.
pub(crate) fn child_rows(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    let _ready = tree.child_rows(0.into()).count();
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.child_rows(id).count());
        }
    });
}

/// Price attached roots on every addressed element of a prepared file.
pub(crate) fn attached_roots(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    let _ready = tree.attached_roots();
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.attached_roots());
        }
    });
}

/// Price element count on every addressed element of a prepared file.
pub(crate) fn element_count(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.element_count());
        }
    });
}

/// Price field of on every addressed element of a prepared file.
pub(crate) fn field_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.field_of(id));
        }
    });
}

/// Price ids of field on every addressed element of a prepared file.
pub(crate) fn ids_of_field(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.ids_of_field(tree.field_of(id)));
        }
    });
}

/// Price ids of kind on every addressed element of a prepared file.
pub(crate) fn ids_of_kind(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.ids_of_kind(tree.kind_of(id)));
        }
    });
}

/// Price kind of on every addressed element of a prepared file.
pub(crate) fn kind_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.kind_of(id));
        }
    });
}

/// Price node count on every addressed element of a prepared file.
pub(crate) fn node_count(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.node_count());
        }
    });
}

/// Price parent of on every addressed element of a prepared file.
pub(crate) fn parent_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.parent_of(id));
        }
    });
}

/// Price span of on every addressed element of a prepared file.
pub(crate) fn span_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.span_of(id));
        }
    });
}

/// Price subtree end of on every addressed element of a prepared file.
pub(crate) fn subtree_end_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.subtree_end_of(id));
        }
    });
}

/// Price ending at on every addressed element of a prepared file.
pub(crate) fn ending_at(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    let _ready = tree.ending_at(0.into()).count();
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let offset = ordinal.into();
            let _answer = std::hint::black_box(tree.ending_at(offset).count());
        }
    });
}

/// Price form of on every addressed element of a prepared file.
pub(crate) fn form_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.form_of(id));
        }
    });
}

/// Price implied of on every addressed element of a prepared file.
pub(crate) fn implied_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.implied_of(id));
        }
    });
}

/// Price kinds present on every addressed element of a prepared file.
pub(crate) fn kinds_present(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.kinds_present());
        }
    });
}

/// Price own end on every addressed element of a prepared file.
pub(crate) fn own_end(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.own_end());
        }
    });
}

/// Price starting at on every addressed element of a prepared file.
pub(crate) fn starting_at(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    let _ready = tree.starting_at(0.into()).count();
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let offset = ordinal.into();
            let _answer = std::hint::black_box(tree.starting_at(offset).count());
        }
    });
}

/// Price ordinal of on every addressed element of a prepared file.
pub(crate) fn ordinal_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.ordinal_of(id));
        }
    });
}

/// Price acceptance of on every addressed element of a prepared file.
pub(crate) fn acceptance_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.acceptance_of());
        }
    });
}

/// Price decoded of on every addressed element of a prepared file.
pub(crate) fn decoded_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.decoded_of(id));
        }
    });
}

/// Price diagnostics on every addressed element of a prepared file.
pub(crate) fn diagnostics(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.diagnostics().count());
        }
    });
}

/// Price embedded segments on every addressed element of a prepared file.
pub(crate) fn embedded_segments(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.embedded_segments().count());
        }
    });
}

/// Price property of on every addressed element of a prepared file.
pub(crate) fn property_of(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for ordinal in 0..size {
            let tree = std::hint::black_box(&tree);
            let id = ordinal.into();
            let _answer = std::hint::black_box(tree.property_of(id, PropertyId::from(8)));
        }
    });
}

/// Price syntax error count on every addressed element of a prepared file.
pub(crate) fn syntax_error_count(bench: divan::Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.syntax_error_count());
        }
    });
}

/// Cold offset index build followed by reverse-order queries over the same index.
pub(crate) struct OffsetReplay;
impl<F: TreesServicePort> ReplayCase<ryo_replay::RecordingKit, F> for OffsetReplay {
    const OPERATION: OperationId = OperationId::new("tree.read.offset_index");
    type Prepared = (F::File, Vec<u32>);
    type Expected = Vec<Vec<u32>>;
    type Output<'a> = (Vec<Vec<u32>>, Vec<Vec<u32>>);
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<ryo_replay::RecordingKit, F>>::OPERATION)?
            != 1
        {
            return Err(ReplayError::new("expected one offset index build"));
        }
        let trace = Trace::load(capture)?;
        let tree = restored(&trace, &kit);
        let mut postings = std::collections::BTreeMap::<u32, Vec<u32>>::new();
        for (id, element) in trace.elements.into_iter().enumerate() {
            let id = u32::try_from(id).map_err(|err| ReplayError::new(err.to_string()))?;
            postings.entry(element.4).or_default().push(id);
        }
        let missing = u32::try_from(trace.source.len() + 1)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let _missing = postings.entry(missing).or_default();
        let (offsets, expected) = postings.into_iter().unzip();
        Ok(Preparation {
            prepared: (tree, offsets),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let read_start = |&start: &u32| state.0.starting_at(start.into()).map(u32::from).collect();
        (
            state.1.iter().map(read_start).collect(),
            state.1.iter().rev().map(read_start).collect(),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        check(checks, "all-start-postings", actual.0 == *expected);
        check(
            checks,
            "cached-start-postings",
            actual.1.iter().rev().eq(expected),
        );
    }
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for Element {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.0 ^= 1;
        Ok(())
    }
}

use ryo_tree::{
    tree_read::{interface::TreeReadServicePort as _, types::PropertyId},
    tree_reports::interface::TreeReportsServicePort as _,
    trees::interface::TreesServicePort,
};
