//! Read the complete public columns and child lists of the finished Django tree.
use crate::factory;
use crate::factory::{Element, Trace};
use divan::Bencher;
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::{AttachedRoot, PropertyId};
use ryo_tree::tree_reports::interface::TreeReportsServicePort as _;
use ryo_tree::trees::interface::TreesServicePort;

/// Scalar and child observations returned for one position.
type Row = (u16, u16, u32, u32, u32, u32, u32, bool, Vec<u32>, bool);
/// Read each captured finished element.
pub(crate) struct IndexesReplay;
impl<F: TreesServicePort> ReplayCase<RecordingKit, F> for IndexesReplay {
    const OPERATION: OperationId = OperationId::new("tree.tree_read.indexes");
    type Prepared = (F::File, Vec<Row>, u32);
    type Expected = Vec<Element>;
    type Output<'a> = &'a [Row];
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let trace = Trace::load(capture)?;
        let tree = factory::restored(&trace, &kit);
        let n = u32::try_from(
            capture.operation_count(<Self as ReplayCase<RecordingKit, F>>::OPERATION)?,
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
            .extend((0..state.2).map(|i| factory::read(&state.0, i.into())));
        &state.1
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        factory::check(checks, "element-count", actual.len() == expected.len());
        factory::check(
            checks,
            "kinds-and-fields",
            actual
                .iter()
                .zip(expected)
                .all(|(actual, expected)| (actual.0, actual.1) == (expected.0, expected.1)),
        );
        factory::check(
            checks,
            "parents-and-ordinals",
            actual
                .iter()
                .zip(expected)
                .all(|(actual, expected)| (actual.2, actual.3) == (expected.2, expected.3)),
        );
        factory::check(
            checks,
            "byte-spans-and-subtrees",
            actual.iter().zip(expected).all(|(actual, expected)| {
                (actual.4, actual.5, actual.6) == (expected.4, expected.5, expected.6)
            }),
        );
        factory::check(
            checks,
            "token-and-implied-forms",
            actual
                .iter()
                .zip(expected)
                .all(|(actual, expected)| (actual.7, actual.9) == (expected.7, expected.10)),
        );
        factory::check(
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
pub(crate) fn children_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn child_rows(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn attached_roots(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn element_count(bench: Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.element_count());
        }
    });
}

/// Price field of on every addressed element of a prepared file.
pub(crate) fn field_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn ids_of_field(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn ids_of_kind(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn kind_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn node_count(bench: Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.node_count());
        }
    });
}

/// Price parent of on every addressed element of a prepared file.
pub(crate) fn parent_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn span_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn subtree_end_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn ending_at(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn form_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn implied_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn kinds_present(bench: Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.kinds_present());
        }
    });
}

/// Price own end on every addressed element of a prepared file.
pub(crate) fn own_end(bench: Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.own_end());
        }
    });
}

/// Price starting at on every addressed element of a prepared file.
pub(crate) fn starting_at(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn ordinal_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn acceptance_of(bench: Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.acceptance_of());
        }
    });
}

/// Price decoded of on every addressed element of a prepared file.
pub(crate) fn decoded_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn diagnostics(bench: Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.diagnostics().count());
        }
    });
}

/// Price embedded segments on every addressed element of a prepared file.
pub(crate) fn embedded_segments(bench: Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.embedded_segments().count());
        }
    });
}

/// Price property of on every addressed element of a prepared file.
pub(crate) fn property_of(bench: Bencher<'_, '_>, size: u32) {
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
pub(crate) fn syntax_error_count(bench: Bencher<'_, '_>, size: u32) {
    let tree = super::tree_write::token_tree(size);
    bench.bench_local(|| {
        for _ in 0..size {
            let tree = std::hint::black_box(&tree);
            let _answer = std::hint::black_box(tree.syntax_error_count());
        }
    });
}

impl<Owner: ?Sized> Counterexample<Owner> for Element {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.0 ^= 1;
        Ok(())
    }
}

/// Materialize the self-parented roots beyond the main syntax root.
pub(crate) struct RootsReplay;
impl<F: TreesServicePort> ReplayCase<RecordingKit, F> for RootsReplay {
    const OPERATION: OperationId = OperationId::new("tree.read.attached_roots");
    type Prepared = F::File;
    type Expected = (usize, Vec<(u32, u16)>);
    type Output<'a> = &'a [AttachedRoot];
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<RecordingKit, F>>::OPERATION)? != 1 {
            return Err(ReplayError::new("expected one root index build"));
        }
        let trace = Trace::load(capture)?;
        let roots: Vec<_> = trace
            .elements
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(index, row)| usize::try_from(row.2) == Ok(*index))
            .map(|(_, row)| (row.2, row.1))
            .collect();
        Ok(Preparation {
            prepared: factory::restored(&trace, &kit),
            expected: (roots.len(), roots),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.attached_roots()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        factory::check(checks, "attached-root-count", actual.len() == expected.0);
        factory::check(
            checks,
            "attached-root-positions-and-fields",
            actual
                .iter()
                .map(|root| (u32::from(root.root), u16::from(root.field)))
                .eq(expected.1.iter().copied()),
        );
    }
}
