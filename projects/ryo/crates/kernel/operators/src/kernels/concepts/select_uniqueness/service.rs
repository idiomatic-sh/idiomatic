//! Static per-file key-uniqueness and join-witness analysis for `Select` multiplicity elision.
use super::interface::SelectUniquenessServicePort;
use super::types::{KeyUniqueness, ProjectionFacts, RowDelivery};
use crate::compare::types::{Comparator, Scalar};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::ProbeMark;

use crate::operator_catalog::types::OperatorCall as Call;
use crate::prepare::concepts::demands::service as demands;
use crate::prepare::types::{
    BoundNode, BoundSource, ColumnOrigin, MultiplicityBlindness, PreparedProgram, Producer,
    StepScope, TreeForm,
};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ColumnName, Count};

/// Find the logical column ordinal of a physical column in a native `TreeForm` source.
fn tree_physical_column(
    columns: &[ColumnNumber],
    shape: &Shape,
    physical: ColumnNumber,
) -> Option<ColumnNumber> {
    if columns.is_empty() {
        let idx = usize::try_from(u32::from(physical)).unwrap_or(usize::MAX);
        (idx < shape.as_ref().len()).then_some(physical)
    } else {
        let pos = columns.iter().position(|&col| col == physical)?;
        let Ok(col) = u32::try_from(pos) else {
            return None;
        };
        Some(ColumnNumber::from(col))
    }
}

/// Map an upstream input's unique key column through `node.summary.columns`.
fn mapped_unique_output(
    node: &BoundNode,
    input_ord: SourceOrdinal,
    in_key: ColumnNumber,
) -> Option<ColumnNumber> {
    let target = usize::from(input_ord);
    for (out_idx, origin) in node.summary.columns.iter().enumerate() {
        if let ColumnOrigin::Input { input, column } = origin
            && usize::from(*input) == target
            && *column == in_key
        {
            let Ok(col) = u32::try_from(out_idx) else {
                return None;
            };
            return Some(ColumnNumber::from(col));
        }
    }
    None
}

/// Resolve the output column ordinal for a single-key group operator.
fn single_group_key(shape: &Shape, keys: &[ColumnName]) -> Option<ColumnNumber> {
    let [key_name] = keys else {
        return None;
    };
    let pos = shape
        .as_ref()
        .iter()
        .position(|col| &col.name == key_name)?;
    let Ok(col) = u32::try_from(pos) else {
        return None;
    };
    Some(ColumnNumber::from(col))
}

/// Resolve a guaranteed per-file unique key column on input `input_ord` of `node`, tracing
/// through row-preserving per-file operators back to unique tree keys or single-key groups.
fn source_unique_key(
    program: &PreparedProgram,
    node: &BoundNode,
    input_ord: SourceOrdinal,
    depth: Count,
) -> Option<ColumnNumber> {
    if usize::from(depth) >= 16 || node.lifetime != StepScope::PerFile {
        return None;
    }
    let idx = usize::from(input_ord);
    match (node.sources.get(idx), node.producers.get(idx)) {
        (
            Some(BoundSource::Tree {
                form: TreeForm::Elements | TreeForm::Places,
                columns,
                ..
            }),
            Some(Producer::Relation(_)),
        ) => tree_physical_column(columns, node.source_shapes.get(idx)?, 0_u32.into()),
        (
            Some(BoundSource::Tree {
                form: TreeForm::Edges,
                columns,
                ..
            }),
            Some(Producer::Relation(_)),
        ) => tree_physical_column(columns, node.source_shapes.get(idx)?, 1_u32.into()),
        (Some(BoundSource::Node(up_id)), Some(Producer::Node(prod_id))) if up_id == prod_id => {
            let up = program.as_ref().nodes.get(demands::plan_index(*up_id).0)?;
            if up.lifetime != StepScope::PerFile || up.fault.is_some() {
                return None;
            }
            let next_depth = Count::from(usize::from(depth) + 1);
            match &up.call {
                Call::Base(_) => source_unique_key(program, up, 0.into(), next_depth),
                Call::Select(_) if up.producers.len() == 1 => {
                    let in_key = source_unique_key(program, up, 0.into(), next_depth)?;
                    mapped_unique_output(up, 0.into(), in_key)
                }
                Call::Select(_) if up.producers.len() == 2 => {
                    pair_unique_output_key(program, up, next_depth)
                }
                Call::Project(_)
                | Call::Antijoin(_)
                | Call::Order(_)
                | Call::Extend(_)
                | Call::SpanBounds(_)
                | Call::SpanBetween(_)
                | Call::RenderSyntax(_)
                | Call::FitsRendered(_)
                | Call::Replace(_) => {
                    let in_key = source_unique_key(program, up, 0.into(), next_depth)?;
                    mapped_unique_output(up, 0.into(), in_key)
                }
                Call::GroupCount(args) => single_group_key(&up.shape, &args.keys),
                Call::GroupDigest(args) => single_group_key(&up.shape, &args.keys),
                Call::Difference(args) | Call::Intersection(args) => {
                    let left_pos = args
                        .written_inputs
                        .0
                        .iter()
                        .position(|step| *step == args.left)?;
                    let left_ord = SourceOrdinal::from(left_pos);
                    let in_key = source_unique_key(program, up, left_ord, next_depth)?;
                    mapped_unique_output(up, left_ord, in_key)
                }
                Call::Select(_)
                | Call::AsOf(_)
                | Call::Axis(_)
                | Call::Capture(_)
                | Call::Closure(_)
                | Call::Cycles(_)
                | Call::Follow(_)
                | Call::GroupMax(_)
                | Call::GroupMin(_)
                | Call::GroupOrdinal(_)
                | Call::OrderedDfs(_)
                | Call::OrderedMatch(_)
                | Call::Prefixes(_)
                | Call::Rank(_)
                | Call::Rows(_)
                | Call::SourceMatches(_)
                | Call::SubtreeClass(_)
                | Call::Union(_)
                | Call::Words(_)
                | Call::Worklist(_) => None,
            }
        }
        _ => None,
    }
}

/// Derive a guaranteed per-file unique output key column through a 1-to-at-most-1 two-source `Select`.
fn pair_unique_output_key(
    program: &PreparedProgram,
    node: &BoundNode,
    depth: Count,
) -> Option<ColumnNumber> {
    let BoundOperation::Select(selection) = &node.binding.as_deref()?.as_ref().data else {
        return None;
    };
    let k0 = source_unique_key(program, node, 0.into(), depth);
    let k1 = source_unique_key(program, node, 1.into(), depth);
    if k0.is_none() && k1.is_none() {
        return None;
    }
    let mut conjuncts = Vec::new();
    crate::operator_catalog::concepts::select_execution::service::flatten_conjuncts(
        &selection.condition,
        &mut conjuncts,
    );
    let mut eq_on_k1 = false;
    let mut eq_on_k0 = false;
    let mut eq_k0_k1 = false;
    for conjunct in conjuncts {
        let Scalar::Compare(Comparator::Equal, left, right) = conjunct else {
            continue;
        };
        let (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) =
            (left.as_ref(), right.as_ref())
        else {
            continue;
        };
        if lk != rk || *lk == CellKind::File {
            continue;
        }
        let pair_cols = if usize::from(*ls) == 0 && usize::from(*rs) == 1 {
            Some((*lc, *rc))
        } else if usize::from(*rs) == 0 && usize::from(*ls) == 1 {
            Some((*rc, *lc))
        } else {
            None
        };
        if let Some((c0, c1)) = pair_cols {
            if k1 == Some(c1) {
                eq_on_k1 = true;
            }
            if k0 == Some(c0) {
                eq_on_k0 = true;
            }
            if k0 == Some(c0) && k1 == Some(c1) {
                eq_k0_k1 = true;
            }
        }
    }
    if eq_on_k1 {
        if let Some(key0) = k0
            && let Some(out) = mapped_unique_output(node, 0.into(), key0)
        {
            return Some(out);
        }
        if eq_k0_k1
            && let Some(key1) = k1
            && let Some(out) = mapped_unique_output(node, 1.into(), key1)
        {
            return Some(out);
        }
    }
    if eq_on_k0 {
        if let Some(key1) = k1
            && let Some(out) = mapped_unique_output(node, 1.into(), key1)
        {
            return Some(out);
        }
        if eq_k0_k1
            && let Some(key0) = k0
            && let Some(out) = mapped_unique_output(node, 0.into(), key0)
        {
            return Some(out);
        }
    }
    None
}

/// Report whether input `input_ord` of `node` produces distinct rows (no duplicate tuples).
pub(super) fn source_is_distinct(
    program: &PreparedProgram,
    node: &BoundNode,
    input_ord: SourceOrdinal,
    depth: Count,
) -> KeyUniqueness {
    if usize::from(depth) >= 16 {
        return KeyUniqueness::NonUnique;
    }
    let idx = usize::from(input_ord);
    match (node.sources.get(idx), node.producers.get(idx)) {
        (Some(BoundSource::Tree { .. } | BoundSource::Catalog { .. }), _) => KeyUniqueness::Unique,
        (Some(BoundSource::Node(up_id)), Some(Producer::Node(prod_id))) if up_id == prod_id => {
            let Some(up) = program.as_ref().nodes.get(demands::plan_index(*up_id).0) else {
                return KeyUniqueness::NonUnique;
            };
            match &up.call {
                Call::Project(_)
                | Call::Union(_)
                | Call::Difference(_)
                | Call::Intersection(_)
                | Call::GroupCount(_)
                | Call::GroupDigest(_)
                | Call::GroupOrdinal(_) => KeyUniqueness::Unique,
                Call::GroupMin(_) | Call::GroupMax(_) => {
                    source_is_distinct(program, up, 0.into(), Count::from(usize::from(depth) + 1))
                }
                Call::Antijoin(_)
                | Call::AsOf(_)
                | Call::Axis(_)
                | Call::Base(_)
                | Call::Capture(_)
                | Call::Closure(_)
                | Call::Cycles(_)
                | Call::Extend(_)
                | Call::FitsRendered(_)
                | Call::Follow(_)
                | Call::Order(_)
                | Call::OrderedDfs(_)
                | Call::OrderedMatch(_)
                | Call::Prefixes(_)
                | Call::Rank(_)
                | Call::RenderSyntax(_)
                | Call::Replace(_)
                | Call::Rows(_)
                | Call::Select(_)
                | Call::SourceMatches(_)
                | Call::SpanBetween(_)
                | Call::SpanBounds(_)
                | Call::SubtreeClass(_)
                | Call::Words(_)
                | Call::Worklist(_) => KeyUniqueness::NonUnique,
            }
        }
        _ => KeyUniqueness::NonUnique,
    }
}

/// Report whether every column of `source_ord` appears directly in `values`.
fn keeps_all_columns(
    node: &BoundNode,
    source_ord: SourceOrdinal,
    values: &[Scalar],
) -> KeyUniqueness {
    let ord_idx = usize::from(source_ord);
    let Some(shape) = node.source_shapes.get(ord_idx) else {
        return KeyUniqueness::NonUnique;
    };
    let width = shape.as_ref().len();
    if width == 0 {
        return KeyUniqueness::NonUnique;
    }
    let all_present = (0..width).all(|col_idx| {
        u32::try_from(col_idx).is_ok_and(|col_u32| {
            let col = ColumnNumber::from(col_u32);
            values.iter().any(|expr| {
                matches!(expr, Scalar::Column(src, col_num, _) if *src == source_ord && *col_num == col)
            })
        })
    });
    if all_present {
        KeyUniqueness::Unique
    } else {
        KeyUniqueness::NonUnique
    }
}

/// Report whether a two-source projection preserves row uniqueness through a 1-to-at-most-1 equijoin.
pub(super) fn preserves_pair_unique_key(
    program: &PreparedProgram,
    node_id: PlanNodeId,
    condition: &Scalar,
    values: &[Scalar],
) -> KeyUniqueness {
    let Some(node) = program.as_ref().nodes.get(demands::plan_index(node_id).0) else {
        return KeyUniqueness::NonUnique;
    };
    let k0 = source_unique_key(program, node, 0.into(), Count::from(0));
    let k1 = source_unique_key(program, node, 1.into(), Count::from(0));
    if k0.is_none() && k1.is_none() {
        return KeyUniqueness::NonUnique;
    }
    let mut conjuncts = Vec::new();
    crate::operator_catalog::concepts::select_execution::service::flatten_conjuncts(
        condition,
        &mut conjuncts,
    );
    let mut eq_on_k1 = false;
    let mut eq_on_k0 = false;
    let mut eq_k0_k1 = false;
    for conjunct in conjuncts {
        let Scalar::Compare(Comparator::Equal, left, right) = conjunct else {
            continue;
        };
        let (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) =
            (left.as_ref(), right.as_ref())
        else {
            continue;
        };
        if lk != rk || *lk == CellKind::File {
            continue;
        }
        let pair_cols = if usize::from(*ls) == 0 && usize::from(*rs) == 1 {
            Some((*lc, *rc))
        } else if usize::from(*rs) == 0 && usize::from(*ls) == 1 {
            Some((*rc, *lc))
        } else {
            None
        };
        if let Some((c0, c1)) = pair_cols {
            if k1 == Some(c1) {
                eq_on_k1 = true;
            }
            if k0 == Some(c0) {
                eq_on_k0 = true;
            }
            if k0 == Some(c0) && k1 == Some(c1) {
                eq_k0_k1 = true;
            }
        }
    }
    let keeps_0 = k0.is_some_and(|key| {
        values.iter().any(
            |expr| matches!(expr, Scalar::Column(src, col, _) if usize::from(*src) == 0 && *col == key),
        )
    });
    let keeps_1 = k1.is_some_and(|key| {
        values.iter().any(
            |expr| matches!(expr, Scalar::Column(src, col, _) if usize::from(*src) == 1 && *col == key),
        )
    });
    let unique_0 = keeps_0
        || (eq_k0_k1 && keeps_1)
        || (source_is_distinct(program, node, 0.into(), Count::from(0)) == KeyUniqueness::Unique
            && keeps_all_columns(node, 0.into(), values) == KeyUniqueness::Unique);
    let unique_1 = keeps_1
        || (eq_k0_k1 && keeps_0)
        || (source_is_distinct(program, node, 1.into(), Count::from(0)) == KeyUniqueness::Unique
            && keeps_all_columns(node, 1.into(), values) == KeyUniqueness::Unique);
    let probed_side = if let Call::Select(args) = &node.call
        && let ProbeMark::Probed(ord) = args.probe
    {
        Some(usize::from(ord))
    } else {
        None
    };
    let one_per_0 = eq_on_k1 || probed_side == Some(1);
    let one_per_1 = eq_on_k0 || probed_side == Some(0);
    if (one_per_0 && unique_0) || (one_per_1 && unique_1) {
        KeyUniqueness::Unique
    } else {
        KeyUniqueness::NonUnique
    }
}

/// Report whether a single-source projection retains a guaranteed-unique per-file key column.
fn preserves_unique_key(
    program: &PreparedProgram,
    node_id: PlanNodeId,
    values: &[Scalar],
) -> KeyUniqueness {
    let Some(node) = program.as_ref().nodes.get(demands::plan_index(node_id).0) else {
        return KeyUniqueness::NonUnique;
    };
    let Some(key_col) = source_unique_key(program, node, 0.into(), Count::from(0)) else {
        return KeyUniqueness::NonUnique;
    };
    let kept = values.iter().any(|expr| {
        matches!(
            expr,
            Scalar::Column(src, col, _) if usize::from(*src) == 0 && *col == key_col
        )
    });
    if kept {
        KeyUniqueness::Unique
    } else {
        KeyUniqueness::NonUnique
    }
}

/// One non-`File` cross-source equijoin pair `(left, right)`.
#[derive(Clone, Copy)]
struct EquijoinPair {
    /// Left source ordinal.
    left_src: SourceOrdinal,
    /// Left column ordinal.
    left_col: ColumnNumber,
    /// Right source ordinal.
    right_src: SourceOrdinal,
    /// Right column ordinal.
    right_col: ColumnNumber,
}

/// Report whether a multi-source `Select` may collapse distinct witness rows (either drops a
/// non-`File` equijoin key pair, drops a non-equijoined `CellKind::Node` column on a side whose
/// unique key is not preserved, or is a non-equijoin dropping every non-`File` column of one side).
fn drops_join_witness(
    program: &PreparedProgram,
    node_id: PlanNodeId,
    shapes: &[&Shape],
    condition: &Scalar,
    values: &[Scalar],
) -> KeyUniqueness {
    let mut conjuncts = Vec::new();
    crate::operator_catalog::concepts::select_execution::service::flatten_conjuncts(
        condition,
        &mut conjuncts,
    );
    let mut eq_pairs = Vec::new();
    for conjunct in conjuncts {
        let Scalar::Compare(Comparator::Equal, left, right) = conjunct else {
            continue;
        };
        let (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) =
            (left.as_ref(), right.as_ref())
        else {
            continue;
        };
        if ls == rs || lk != rk || *lk == CellKind::File {
            continue;
        }
        eq_pairs.push(EquijoinPair {
            left_src: *ls,
            left_col: *lc,
            right_src: *rs,
            right_col: *rc,
        });
        let keeps_pair = values.iter().any(|expr| {
            matches!(
                expr,
                Scalar::Column(src, col, _)
                    if (*src == *ls && *col == *lc) || (*src == *rs && *col == *rc)
            )
        });
        if !keeps_pair {
            return KeyUniqueness::NonUnique;
        }
    }
    if eq_pairs.is_empty() {
        let drops_a_side = (0..shapes.len()).any(|side| {
            !values.iter().any(|expr| {
                matches!(
                    expr,
                    Scalar::Column(src, _, kind)
                        if usize::from(*src) == side && *kind != CellKind::File
                )
            })
        });
        if drops_a_side {
            return KeyUniqueness::NonUnique;
        }
    }
    let col_preserved = |side_ord: SourceOrdinal, col_num: ColumnNumber| {
        values.iter().any(
            |expr| matches!(expr, Scalar::Column(src, col, _) if *src == side_ord && *col == col_num),
        ) || eq_pairs.iter().any(|pair| {
            let partner = if pair.left_src == side_ord && pair.left_col == col_num {
                Some((pair.right_src, pair.right_col))
            } else if pair.right_src == side_ord && pair.right_col == col_num {
                Some((pair.left_src, pair.left_col))
            } else {
                None
            };
            partner.is_some_and(|(ps, pc)| {
                values.iter().any(
                    |expr| matches!(expr, Scalar::Column(src, col, _) if *src == ps && *col == pc),
                )
            })
        })
    };
    let bound = program.as_ref().nodes.get(demands::plan_index(node_id).0);
    for (side_idx, shape) in shapes.iter().enumerate() {
        let is_derived = bound
            .and_then(|node| node.producers.get(side_idx))
            .is_some_and(|producer| matches!(producer, Producer::Node(_)));
        if !is_derived {
            continue;
        }
        let side_ord = SourceOrdinal::from(side_idx);
        let side_key_kept = bound
            .and_then(|node| source_unique_key(program, node, side_ord, Count::from(0)))
            .is_some_and(|key| col_preserved(side_ord, key));
        if side_key_kept {
            continue;
        }
        for (col_idx, col) in shape.as_ref().iter().enumerate() {
            if col.kind != CellKind::Node {
                continue;
            }
            if let Ok(col_u32) = u32::try_from(col_idx)
                && !col_preserved(side_ord, ColumnNumber::from(col_u32))
            {
                return KeyUniqueness::NonUnique;
            }
        }
    }
    KeyUniqueness::Unique
}

/// Compiler inputs borrowed only while proving which keys survive.
pub(crate) struct Projection<'a> {
    /// Current execution graph.
    pub program: &'a PreparedProgram,
    /// Binding being analyzed.
    pub node: PlanNodeId,
    /// Schemas in source order.
    pub shapes: &'a [&'a Shape],
    /// Compiled predicate.
    pub condition: &'a Scalar,
    /// Projected expressions.
    pub values: &'a [Scalar],
}

impl From<Projection<'_>> for ProjectionFacts {
    fn from(input: Projection<'_>) -> Self {
        let Projection {
            program,
            node,
            shapes,
            condition,
            values,
        } = input;
        if !values
            .iter()
            .all(|value| matches!(value, Scalar::Column(..)))
        {
            return Self::Preserve;
        }
        if matches!(shapes,[source] if values.len() < source.as_ref().len()) {
            return Self::Single(preserves_unique_key(program, node, values));
        }
        if shapes.len() < 2
            || values.is_empty()
            || !program
                .as_ref()
                .nodes
                .get(demands::plan_index(node).0)
                .is_some_and(|bound| {
                    bound.lifetime == StepScope::PerFile
                        && bound.profile.multiplicity_blind == MultiplicityBlindness::Blind
                })
            || values.len()
                >= shapes
                    .iter()
                    .map(|shape| shape.as_ref().len())
                    .sum::<usize>()
        {
            return Self::Preserve;
        }
        let witness = drops_join_witness(program, node, shapes, condition, values);
        let pair = if witness == KeyUniqueness::NonUnique && shapes.len() == 2 {
            preserves_pair_unique_key(program, node, condition, values)
        } else {
            KeyUniqueness::NonUnique
        };
        Self::Join { witness, pair }
    }
}

/// Policy measured by the worker's recorder.
#[derive(Clone)]
pub(super) struct SelectUniquenessService<I> {
    /// Records decisions made during binding.
    kit: I,
}

impl<I: Instruments> SelectUniquenessService<I> {
    /// Use the supplied recorder for all planning decisions.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> SelectUniquenessServicePort for SelectUniquenessService<I> {
    fn select_multiplicity(&self, facts: ProjectionFacts) -> RowDelivery {
        let kit = &self.kit;
        let point = concat!(module_path!(), stringify!(::select_multiplicity)).into();
        let start = kit.enter(point);
        let answer = match facts {
            ProjectionFacts::Single(KeyUniqueness::NonUnique)
            | ProjectionFacts::Join {
                witness: KeyUniqueness::NonUnique,
                pair: KeyUniqueness::NonUnique,
            } => RowDelivery::Distinct,
            ProjectionFacts::Preserve
            | ProjectionFacts::Single(KeyUniqueness::Unique)
            | ProjectionFacts::Join { .. } => RowDelivery::All,
        };
        let outcome = match answer {
            RowDelivery::All => stringify!(All),
            RowDelivery::Distinct => stringify!(Distinct),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        answer
    }
}
