//! Deterministic seeded differential reference oracle comparing `PrepareService` + `RunService`
//! against a straightforward naive nested-loop reference evaluator.
#![cfg(test)]

use crate::NodeTable;
use crate::compare::types::{
    Comparator, ExpressionColumn, ExpressionPair, PlanConstant, PlanExpression, PlanNumber,
    RowComparison, SourceAlias,
};
use crate::operands::types::{
    CaptureSeparator, CountMark, CountedRows, OrderComparison, OrderKind, ProbeMark, RowCondition,
    SelectItem, SelectSource, SelectedColumns, SortDirection,
};
use crate::operator_catalog::types::{
    AntijoinArguments, CaptureArguments, GroupCountArguments, GroupOrderArguments, OperatorCall,
    OrderArguments, ProjectArguments, SelectArguments, UnionArguments,
};
use crate::prepare::interface::Prepare as _;
use crate::prepare::service::{self as preparing, PrepareService};
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::run::interface::Run as _;
use crate::run::service::{self as running, RunService};
use crate::steps::types::PlanNodeId;
use crate::stops::service::StopsService;
use crate::test_tables::{Store, TestTable};
use crate::test_worker as builder;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::{
    intern::interface::InternServicePort as _, lookup::interface::LookupServicePort as _,
};
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};
use ryo_tree::{FileTreeFactory, FileTrees as _};
use std::cmp::Ordering;

/// Deterministic xorshift64 seed for the differential oracle.
const SEED: u64 = 0x5EED_C2A0_0000_0001;

/// Fixed path-like symbols pre-interned for both filters and 1-to-many `Capture` patterns.
const VOCAB: &[&str] = &[
    "a/b/c",
    "a/b",
    "x/y/z",
    "a/b/c/d",
    "foo/bar",
    "a",
    "b",
    "c",
    "d",
    "x",
    "y",
    "z",
    "foo",
    "bar",
    "b/c",
    "b/c/d",
    "y/z",
    "a/b/c/d/e",
    "p-q-r",
    "",
];

/// Minimal deterministic xorshift64 PRNG (zero external crates).
#[derive(Clone, Copy, Debug)]
struct Rng {
    /// Current non-zero PRNG state.
    state: u64,
}

impl Rng {
    /// Initialize with a fixed non-zero seed.
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Produce the next pseudo-random 64-bit word.
    const fn next_u64(&mut self) -> u64 {
        let mut word = self.state;
        word ^= word << 13_u32;
        word ^= word >> 7_u32;
        word ^= word << 17_u32;
        self.state = word;
        word
    }

    /// Return a uniformly reduced integer in `0..bound`.
    fn pick_index(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        let span = u64::try_from(bound).unwrap();
        usize::try_from(self.next_u64() % span).unwrap()
    }

    /// Return true with probability `num / den`.
    fn chance(&mut self, num: usize, den: usize) -> bool {
        self.pick_index(den) < num
    }
}

/// Plain row-major table used by the naive reference evaluator.
#[derive(Clone, Debug)]
struct RefTable {
    /// Column schema in output order.
    shape: Shape,
    /// Raw 64-bit cell words per row.
    rows: Vec<Vec<u64>>,
}

/// One step in a generated logical plan DAG.
#[derive(Clone, Debug)]
struct GenStep {
    /// Operator call for this node.
    call: OperatorCall,
    /// Logical inputs referencing either base relations or earlier steps.
    inputs: Vec<GenInput>,
}

/// Input source for a generated step.
#[derive(Clone, Copy, Debug)]
enum GenInput {
    /// Per-file `PlanInput::Catalog` (`SingleFileClean`).
    Catalog(u32),
    /// General `PlanInput::Relation` (`General`).
    Relation(u32),
    /// Earlier DAG step ordinal.
    Node(u32),
}

/// Coverage counters recorded strictly over nodes REACHABLE from the emitted root in the prepared plan.
#[derive(Default)]
struct Coverage {
    /// Plans whose emitted root was prepared with `FileDomain::SingleFileClean`.
    catalog_plans: usize,
    /// Plans whose emitted root was prepared with `FileDomain::General`.
    relation_plans: usize,
    /// Plans containing a reachable node marked `MultiplicityBlindness::Blind`.
    blind_dedup_plans: usize,
    /// Plans containing a reachable `ProbeMark::Probed(_)` semijoin.
    probed_plans: usize,
    /// Plans containing a reachable `CountMark::Counted` select.
    counted_plans: usize,
    /// Plans containing a reachable multi-column `Antijoin`.
    multi_antijoin_plans: usize,
    /// Plans containing a reachable `Union` operator.
    union_plans: usize,
    /// Plans containing a reachable `Project` operator.
    project_plans: usize,
    /// Plans containing a reachable `GroupMin` or `GroupMax`.
    group_extreme_plans: usize,
    /// Plans containing a reachable `GroupCount(Every)`.
    group_count_every_plans: usize,
    /// Plans containing a reachable `GroupCount(Distinct)`.
    group_count_distinct_plans: usize,
    /// Plans containing a reachable `Order` operator.
    order_plans: usize,
    /// Plans containing a reachable `Capture` operator.
    capture_plans: usize,
    /// Plans producing at least one output row.
    non_empty_outputs: usize,
    /// Targeted heavy-partition cases whose prepared subgraph engaged `ProbeReachability::HeavyPartition`.
    heavy_partition_targeted_plans: usize,
}

/// Construct a `ColumnName` from a string slice.
fn col_name(label: &str) -> ColumnName {
    label.to_owned().into()
}

/// Build a `Shape` from `(name, kind)` pairs.
fn make_shape(fields: &[(&str, CellKind)]) -> Shape {
    fields
        .iter()
        .map(|&(label, kind)| ShapeColumn {
            name: col_name(label),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}

/// Look up a column ordinal and kind by name in `shape`.
fn find_col(shape: &Shape, name: &ColumnName) -> (usize, CellKind) {
    let cols = ryo_table::table::service::columns(shape);
    let idx = cols
        .iter()
        .position(|col| &col.name == name)
        .expect("generated column exists in shape");
    (idx, cols[idx].kind)
}

/// Compare two non-null scalar cells according to Ryo's cell-kind ordering.
fn ref_cmp_cells(
    left: (CellKind, u64),
    right: (CellKind, u64),
    dict: &ryo_symbols::intern::types::Dictionary,
) -> Option<Ordering> {
    if left.1 == u64::MAX || right.1 == u64::MAX {
        return None;
    }
    Some(match (left.0, right.0) {
        (CellKind::Number, CellKind::Number) => left.1.cast_signed().cmp(&right.1.cast_signed()),
        (CellKind::Symbol, CellKind::Symbol) => {
            if left.1 == right.1 {
                return Some(Ordering::Equal);
            }
            let lhs_id = u32::try_from(left.1).ok()?;
            let rhs_id = u32::try_from(right.1).ok()?;
            let lhs_bytes: &[u8] =
                ryo_symbols::lookup::types::TextBytes::from(&dict[lhs_id.into()]).into();
            let rhs_bytes: &[u8] =
                ryo_symbols::lookup::types::TextBytes::from(&dict[rhs_id.into()]).into();
            lhs_bytes.cmp(rhs_bytes)
        }
        _ => left.1.cmp(&right.1),
    })
}

/// Evaluate a `PlanExpression` over a slice of `(alias, table, row_index)` bindings.
fn eval_expr(
    expr: &PlanExpression,
    sources: &[(Option<&str>, &RefTable, usize)],
    dict: &mut ryo_symbols::intern::types::Dictionary,
) -> (CellKind, u64) {
    let fixture_words = ryo_symbols::factory::new(Off);
    match expr {
        PlanExpression::Column(col_ref) => {
            let wanted_alias = match &col_ref.alias {
                SourceAlias::Unwritten => None,
                SourceAlias::Written(alias) => Some(alias.as_ref()),
            };
            let (_, table, row_idx) = sources
                .iter()
                .find(|(alias, tbl, _)| {
                    if let Some(expected) = wanted_alias {
                        *alias == Some(expected)
                    } else {
                        ryo_table::table::service::columns(&tbl.shape)
                            .iter()
                            .any(|field| field.name == col_ref.column)
                    }
                })
                .expect("expression column resolves to a source");
            let (idx, kind) = find_col(&table.shape, &col_ref.column);
            (kind, table.rows[*row_idx][idx])
        }
        PlanExpression::Number(PlanNumber::Whole(whole))
        | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(whole))) => {
            (CellKind::Number, i64::from(*whole).cast_unsigned())
        }
        PlanExpression::Literal(PlanConstant::Text(text)) => {
            let id = fixture_words.intern(dict, text.as_ref().as_bytes().into());
            (CellKind::Symbol, u64::from(u32::from(id)))
        }
        PlanExpression::And(pair) => {
            let lhs = eval_expr(&pair.left, sources, dict);
            let rhs = eval_expr(&pair.right, sources, dict);
            let holds = lhs == (CellKind::Flag, 1_u64) && rhs == (CellKind::Flag, 1_u64);
            (CellKind::Flag, u64::from(holds))
        }
        PlanExpression::Compare(cmp) => {
            let lhs = eval_expr(&cmp.left, sources, dict);
            let rhs = eval_expr(&cmp.right, sources, dict);
            let both_cols = matches!(
                (cmp.left.as_ref(), cmp.right.as_ref()),
                (PlanExpression::Column(_), PlanExpression::Column(_))
            );
            // Operator contract (`compare::service::compare_cells`):
            // - Column vs Column of equal kind (`Equal`/`NotEqual`): `u64::MAX` (NULL) fails `Equal` and holds `NotEqual`.
            // - Column vs Literal of equal kind (`Equal`/`NotEqual`): `u64::MAX` returns `false` for both.
            // - Ordering (`<`, `<=`, `>`, `>=`): `u64::MAX` returns `false` (`compare::service::compare`).
            let holds = if both_cols
                && lhs.0 == rhs.0
                && matches!(cmp.comparator, Comparator::Equal | Comparator::NotEqual)
            {
                (lhs.1 == rhs.1 && lhs.1 != u64::MAX) == (cmp.comparator == Comparator::Equal)
            } else if lhs.0 == rhs.0
                && matches!(cmp.comparator, Comparator::Equal | Comparator::NotEqual)
            {
                if lhs.1 == u64::MAX || rhs.1 == u64::MAX {
                    false
                } else {
                    (lhs.1 == rhs.1) == (cmp.comparator == Comparator::Equal)
                }
            } else {
                ref_cmp_cells(lhs, rhs, dict).is_some_and(|ord| match cmp.comparator {
                    Comparator::Equal => ord.is_eq(),
                    Comparator::NotEqual => ord.is_ne(),
                    Comparator::Less => ord.is_lt(),
                    Comparator::LessOrEqual => ord.is_le(),
                    Comparator::Greater => ord.is_gt(),
                    Comparator::GreaterOrEqual => ord.is_ge(),
                })
            };
            (CellKind::Flag, u64::from(holds))
        }
        PlanExpression::Call(_)
        | PlanExpression::In(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(
            PlanConstant::Number(PlanNumber::Fraction(_))
            | PlanConstant::List(_)
            | PlanConstant::Map(_)
            | PlanConstant::Absent,
        )
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(PlanNumber::Fraction(_))
        | PlanExpression::Or(_) => {
            panic!("unsupported expression variant in reference oracle")
        }
    }
}

/// Evaluate a `RowCondition` against the bound sources.
fn eval_cond(
    cond: &RowCondition,
    sources: &[(Option<&str>, &RefTable, usize)],
    dict: &mut ryo_symbols::intern::types::Dictionary,
) -> bool {
    match cond {
        RowCondition::Every => true,
        RowCondition::Tested(shared) => {
            eval_expr(crate::compare::service::expression(shared), sources, dict)
                == (CellKind::Flag, 1_u64)
        }
    }
}

/// Project one row tuple from a `Select` call in the reference evaluator.
fn project_select_row(
    args: &SelectArguments,
    sources: &[(Option<&str>, &RefTable, usize)],
    dict: &mut ryo_symbols::intern::types::Dictionary,
) -> Vec<u64> {
    match &args.columns {
        SelectedColumns::All => {
            let mut row = Vec::new();
            for &(_, tbl, row_idx) in sources {
                row.extend_from_slice(&tbl.rows[row_idx]);
            }
            row
        }
        SelectedColumns::Items(items) => items
            .as_ref()
            .0
            .iter()
            .map(|item| eval_expr(&item.value, sources, dict).1)
            .collect(),
    }
}

/// Derive the output `Shape` of a `Select` call for the reference evaluator.
fn select_output_shape(args: &SelectArguments, inputs: &[&RefTable]) -> Shape {
    let aliases: Vec<Option<&str>> = args
        .sources
        .iter()
        .map(|src| match &src.alias {
            SourceAlias::Unwritten => None,
            SourceAlias::Written(alias) => Some(alias.as_ref()),
        })
        .collect();
    match &args.columns {
        SelectedColumns::All => {
            let mut cols = Vec::new();
            for tbl in inputs {
                cols.extend_from_slice(ryo_table::table::service::columns(&tbl.shape));
            }
            Shape::from(cols)
        }
        SelectedColumns::Items(items) => {
            let cols = items
                .as_ref()
                .0
                .iter()
                .map(|item| {
                    let kind = match &item.value {
                        PlanExpression::Column(col_ref) => {
                            let wanted = match &col_ref.alias {
                                SourceAlias::Unwritten => None,
                                SourceAlias::Written(alias) => Some(alias.as_ref()),
                            };
                            let tbl = aliases
                                .iter()
                                .zip(inputs.iter())
                                .find(|&(alias, tbl)| {
                                    if let Some(expected) = wanted {
                                        *alias == Some(expected)
                                    } else {
                                        ryo_table::table::service::columns(&tbl.shape)
                                            .iter()
                                            .any(|field| field.name == col_ref.column)
                                    }
                                })
                                .map(|(_, tbl)| *tbl)
                                .expect("projected column exists");
                            find_col(&tbl.shape, &col_ref.column).1
                        }
                        PlanExpression::Number(_)
                        | PlanExpression::Literal(PlanConstant::Number(_)) => CellKind::Number,
                        PlanExpression::Literal(PlanConstant::Text(_)) => CellKind::Symbol,
                        PlanExpression::And(_)
                        | PlanExpression::Call(_)
                        | PlanExpression::Compare(_)
                        | PlanExpression::In(_)
                        | PlanExpression::List(_)
                        | PlanExpression::Literal(
                            PlanConstant::List(_) | PlanConstant::Map(_) | PlanConstant::Absent,
                        )
                        | PlanExpression::Not(_)
                        | PlanExpression::NotIn(_)
                        | PlanExpression::Or(_) => CellKind::Flag,
                    };
                    ShapeColumn {
                        name: item.name.clone(),
                        kind,
                    }
                })
                .collect::<Vec<_>>();
            Shape::from(cols)
        }
    }
}

/// Naive recursive UTF-8 slot matcher mirroring `Capture` semantics without caching.
fn walk_capture_slots<'a>(
    pattern: &str,
    sep: &str,
    tail: &'a str,
    acc: &mut Vec<&'a str>,
    out: &mut Vec<Vec<&'a str>>,
) {
    let Some(open) = pattern.find('{') else {
        if pattern == tail {
            out.push(acc.clone());
        }
        return;
    };
    let (literal, after_open) = pattern.split_at(open);
    let crosses = after_open.starts_with("{*");
    let Some(from) = tail.strip_prefix(literal) else {
        return;
    };
    let rest = after_open
        .split_once('}')
        .map(|(_, after)| after)
        .unwrap_or_default();
    if !rest.contains('{') {
        if let Some(end) = from.len().checked_sub(rest.len())
            && end >= 1
            && let (Some(slot), Some(after)) = (from.get(..end), from.get(end..))
            && after == rest
            && (crosses || !slot.chars().any(|ch| sep.contains(ch)))
        {
            acc.push(slot);
            out.push(acc.clone());
            let _popped = acc.pop();
        }
        return;
    }
    let limit = if crosses || sep.is_empty() {
        from.len()
    } else {
        from.char_indices()
            .find(|(_, ch)| sep.contains(*ch))
            .map_or(from.len(), |(offset, _)| offset)
    };
    for (end, _) in from.char_indices().skip(1) {
        if end > limit {
            break;
        }
        let Some(slot) = from.get(..end) else {
            continue;
        };
        let Some(next_tail) = from.get(end..) else {
            continue;
        };
        acc.push(slot);
        walk_capture_slots(rest, sep, next_tail, acc, out);
        let _popped = acc.pop();
    }
    if limit > 0
        && limit == from.len()
        && let Some(slot) = from.get(..limit)
    {
        acc.push(slot);
        walk_capture_slots(rest, sep, "", acc, out);
        let _popped = acc.pop();
    }
}

/// Evaluate `OperatorCall::Select` with plain nested loops and zero join-dedup tricks.
///
/// Operator contract citations:
/// - Single-source projection dedup (`select_uniqueness::service::select_multiplicity`): a 1-source `Select`
///   projecting a strict subset of direct columns emits distinct rows.
/// - `ProbeMark::Probed(p)` (`select_execution::service::open_candidates`): semijoin stopping on the first
///   matching row of side `p` per kept row; generated projections read only kept-side columns.
/// - `CountMark::Counted` (`binding::service::consumer_multiplicity_view`, `keyed::service::form`): planner
///   hint disabling pushdown and multiplicity-blind dedup without altering logical row semantics.
fn ref_select(
    args: &SelectArguments,
    inputs: &[&RefTable],
    dict: &mut ryo_symbols::intern::types::Dictionary,
) -> RefTable {
    let shape = select_output_shape(args, inputs);
    let aliases: Vec<Option<&str>> = args
        .sources
        .iter()
        .map(|src| match &src.alias {
            SourceAlias::Unwritten => None,
            SourceAlias::Written(alias) => Some(alias.as_ref()),
        })
        .collect();
    let mut rows = Vec::new();
    match inputs {
        [only] => {
            let dedup = match &args.columns {
                SelectedColumns::Items(items) => {
                    items.as_ref().0.len() < ryo_table::table::service::columns(&only.shape).len()
                        && items
                            .as_ref()
                            .0
                            .iter()
                            .all(|item| matches!(item.value, PlanExpression::Column(_)))
                }
                SelectedColumns::All => false,
            };
            for row_idx in 0..only.rows.len() {
                let bound = [(aliases[0], *only, row_idx)];
                if eval_cond(&args.condition, &bound, dict) {
                    let proj = project_select_row(args, &bound, dict);
                    if !dedup || !rows.contains(&proj) {
                        rows.push(proj);
                    }
                }
            }
        }
        [lhs, rhs] => match args.probe {
            ProbeMark::Probed(ord) if usize::from(ord) == 1 => {
                for l_idx in 0..lhs.rows.len() {
                    for r_idx in 0..rhs.rows.len() {
                        let bound = [(aliases[0], *lhs, l_idx), (aliases[1], *rhs, r_idx)];
                        if eval_cond(&args.condition, &bound, dict) {
                            rows.push(project_select_row(args, &bound, dict));
                            break;
                        }
                    }
                }
            }
            ProbeMark::Probed(ord) if usize::from(ord) == 0 => {
                for r_idx in 0..rhs.rows.len() {
                    for l_idx in 0..lhs.rows.len() {
                        let bound = [(aliases[0], *lhs, l_idx), (aliases[1], *rhs, r_idx)];
                        if eval_cond(&args.condition, &bound, dict) {
                            rows.push(project_select_row(args, &bound, dict));
                            break;
                        }
                    }
                }
            }
            ProbeMark::Unmarked | ProbeMark::Probed(_) | ProbeMark::Filtered(_) => {
                for l_idx in 0..lhs.rows.len() {
                    for r_idx in 0..rhs.rows.len() {
                        let bound = [(aliases[0], *lhs, l_idx), (aliases[1], *rhs, r_idx)];
                        if eval_cond(&args.condition, &bound, dict) {
                            rows.push(project_select_row(args, &bound, dict));
                        }
                    }
                }
            }
        },
        _ => panic!("reference oracle supports 1-source and 2-source Select"),
    }
    RefTable { shape, rows }
}

/// Evaluate `OperatorCall::Antijoin` with a plain nested scan.
/// Contract (`antijoin::item::run_with_elision`): compares raw 64-bit key words for exact equality
/// (including `u64::MAX == u64::MAX`).
fn ref_antijoin(args: &AntijoinArguments, inputs: &[&RefTable]) -> RefTable {
    let [lhs, rhs] = inputs else {
        panic!("antijoin expects two inputs");
    };
    let left_cols: Vec<usize> = args
        .left_on
        .iter()
        .map(|name| find_col(&lhs.shape, name).0)
        .collect();
    let right_cols: Vec<usize> = args
        .right_on
        .iter()
        .map(|name| find_col(&rhs.shape, name).0)
        .collect();
    let mut rows = Vec::new();
    for l_row in &lhs.rows {
        let matched = rhs.rows.iter().any(|r_row| {
            left_cols
                .iter()
                .zip(&right_cols)
                .all(|(&l_col, &r_col)| l_row[l_col] == r_row[r_col])
        });
        if !matched {
            rows.push(l_row.clone());
        }
    }
    RefTable {
        shape: lhs.shape.clone(),
        rows,
    }
}

/// Evaluate `OperatorCall::Union` with plain column remapping and linear deduplication.
fn ref_union(inputs: &[&RefTable]) -> RefTable {
    let shape = inputs[0].shape.clone();
    let target_cols = ryo_table::table::service::columns(&shape);
    let mut rows = Vec::new();
    for tbl in inputs {
        let map: Vec<usize> = target_cols
            .iter()
            .map(|col| find_col(&tbl.shape, &col.name).0)
            .collect();
        for src_row in &tbl.rows {
            let mapped: Vec<u64> = map.iter().map(|&idx| src_row[idx]).collect();
            if !rows.contains(&mapped) {
                rows.push(mapped);
            }
        }
    }
    RefTable { shape, rows }
}

/// Evaluate `OperatorCall::Project` with plain linear deduplication.
fn ref_project(args: &ProjectArguments, src: &RefTable) -> RefTable {
    let pairs: Vec<(usize, ShapeColumn)> = args
        .columns
        .iter()
        .map(|name| {
            let (idx, kind) = find_col(&src.shape, name);
            (
                idx,
                ShapeColumn {
                    name: name.clone(),
                    kind,
                },
            )
        })
        .collect();
    let shape = Shape::from(pairs.iter().map(|(_, col)| col.clone()).collect::<Vec<_>>());
    let mut rows = Vec::new();
    for src_row in &src.rows {
        let projected: Vec<u64> = pairs.iter().map(|(idx, _)| src_row[*idx]).collect();
        if !rows.contains(&projected) {
            rows.push(projected);
        }
    }
    RefTable { shape, rows }
}

/// Evaluate `GroupMin` or `GroupMax` using plain linear group lists.
/// Contract (`group_min::extreme`): compares order cells as signed `i64` (`cast_signed`) and retains all ties.
fn ref_group_extreme(args: &GroupOrderArguments, src: &RefTable, pick_max: bool) -> RefTable {
    let key_cols: Vec<usize> = args
        .keys
        .iter()
        .map(|name| find_col(&src.shape, name).0)
        .collect();
    let ord_col = find_col(&src.shape, &args.order).0;
    let mut extremes: Vec<(Vec<u64>, i64)> = Vec::new();
    for row in &src.rows {
        let key: Vec<u64> = key_cols.iter().map(|&idx| row[idx]).collect();
        let val = row[ord_col].cast_signed();
        if let Some((_, best)) = extremes.iter_mut().find(|(existing, _)| *existing == key) {
            *best = if pick_max {
                (*best).max(val)
            } else {
                (*best).min(val)
            };
        } else {
            extremes.push((key, val));
        }
    }
    let rows = src
        .rows
        .iter()
        .filter(|row| {
            let key: Vec<u64> = key_cols.iter().map(|&idx| row[idx]).collect();
            let val = row[ord_col].cast_signed();
            extremes
                .iter()
                .find(|(existing, _)| *existing == key)
                .is_some_and(|(_, best)| *best == val)
        })
        .cloned()
        .collect();
    RefTable {
        shape: src.shape.clone(),
        rows,
    }
}

/// Evaluate `GroupCount(Every | Distinct)` using plain linear group lists.
/// Contract (`group_count::item::run`): groups and distinct values compare raw 64-bit words (including `u64::MAX`).
fn ref_group_count(args: &GroupCountArguments, src: &RefTable) -> RefTable {
    let mut out_cols: Vec<ShapeColumn> = args
        .keys
        .iter()
        .map(|name| {
            let (_, kind) = find_col(&src.shape, name);
            ShapeColumn {
                name: name.clone(),
                kind,
            }
        })
        .collect();
    out_cols.push(ShapeColumn {
        name: args.count.clone(),
        kind: CellKind::Number,
    });
    let key_cols: Vec<usize> = args
        .keys
        .iter()
        .map(|name| find_col(&src.shape, name).0)
        .collect();
    let distinct_col = match &args.distinct {
        CountedRows::Every => None,
        CountedRows::Distinct(name) => Some(find_col(&src.shape, name).0),
    };
    let mut groups: Vec<(Vec<u64>, u64, Vec<u64>)> = Vec::new();
    for row in &src.rows {
        let key: Vec<u64> = key_cols.iter().map(|&idx| row[idx]).collect();
        if let Some((_, count, seen)) = groups.iter_mut().find(|(existing, _, _)| *existing == key)
        {
            if let Some(col) = distinct_col {
                let val = row[col];
                if !seen.contains(&val) {
                    seen.push(val);
                    *count += 1;
                }
            } else {
                *count += 1;
            }
        } else if let Some(col) = distinct_col {
            groups.push((key, 1, vec![row[col]]));
        } else {
            groups.push((key, 1, Vec::new()));
        }
    }
    let rows = groups
        .into_iter()
        .map(|(mut key, count, _)| {
            key.push(count);
            key
        })
        .collect();
    RefTable {
        shape: Shape::from(out_cols),
        rows,
    }
}

/// Compare two `Order` cells for `OrderKind::Number` or `OrderKind::Text`.
/// Contract (`order::item::prepared` / `order::item::compare`): `u64::MAX` (NULL) sorts strictly lowest.
fn ref_order_cmp(
    lhs: u64,
    rhs: u64,
    kind: CellKind,
    mode: OrderKind,
    dict: &ryo_symbols::intern::types::Dictionary,
) -> Ordering {
    if lhs == rhs {
        return Ordering::Equal;
    }
    if lhs == u64::MAX {
        return Ordering::Less;
    }
    if rhs == u64::MAX {
        return Ordering::Greater;
    }
    match mode {
        OrderKind::Number => lhs.cast_signed().cmp(&rhs.cast_signed()),
        OrderKind::Text => {
            let spell = |word: u64| -> Vec<u8> {
                match kind {
                    CellKind::Symbol => {
                        let [b0, b1, b2, b3, ..] = word.to_le_bytes();
                        let id = u32::from_le_bytes([b0, b1, b2, b3]);
                        <&[u8]>::from(ryo_symbols::lookup::types::TextBytes::from(
                            &dict[id.into()],
                        ))
                        .to_vec()
                    }
                    CellKind::Number => word.cast_signed().to_string().into_bytes(),
                    CellKind::File => b"django/input.py".to_vec(),
                    CellKind::Node | CellKind::Flag | CellKind::Span => {
                        word.to_string().into_bytes()
                    }
                }
            };
            spell(lhs).cmp(&spell(rhs))
        }
        OrderKind::Natural | OrderKind::NaturalFolded => {
            panic!("oracle generates Number and Text orderings")
        }
    }
}

/// Evaluate `OperatorCall::Order` with plain per-partition sorting.
fn ref_order(
    args: &OrderArguments,
    src: &RefTable,
    dict: &ryo_symbols::intern::types::Dictionary,
) -> RefTable {
    let mut out_cols = ryo_table::table::service::columns(&src.shape).to_vec();
    out_cols.push(ShapeColumn {
        name: args.rank.clone(),
        kind: CellKind::Number,
    });
    out_cols.push(ShapeColumn {
        name: args.step.clone(),
        kind: CellKind::Number,
    });
    let key_cols: Vec<usize> = args
        .keys
        .iter()
        .map(|name| find_col(&src.shape, name).0)
        .collect();
    let pos_col = find_col(&src.shape, &args.position).0;
    let by_cols: Vec<(usize, CellKind, OrderKind, SortDirection)> = args
        .by
        .iter()
        .map(|item| {
            let (idx, kind) = find_col(&src.shape, &item.column);
            (idx, kind, item.kind, item.direction)
        })
        .collect();
    let mut partitions: Vec<(Vec<u64>, Vec<usize>)> = Vec::new();
    for (row_idx, row) in src.rows.iter().enumerate() {
        let key: Vec<u64> = key_cols.iter().map(|&idx| row[idx]).collect();
        if let Some((_, list)) = partitions.iter_mut().find(|(existing, _)| *existing == key) {
            list.push(row_idx);
        } else {
            partitions.push((key, vec![row_idx]));
        }
    }
    let mut ranks = vec![0_u64; src.rows.len()];
    let mut steps = vec![2_u64; src.rows.len()];
    let cmp_rows = |left_idx: usize, right_idx: usize| -> Ordering {
        for &(col, kind, mode, dir) in &by_cols {
            let ord = ref_order_cmp(
                src.rows[left_idx][col],
                src.rows[right_idx][col],
                kind,
                mode,
                dict,
            );
            if ord != Ordering::Equal {
                return if dir == SortDirection::Descending {
                    ord.reverse()
                } else {
                    ord
                };
            }
        }
        Ordering::Equal
    };
    for (_, mut list) in partitions {
        list.sort_by_key(|&row_idx| src.rows[row_idx][pos_col].cast_signed());
        for pair in list.windows(2) {
            steps[pair[1]] = match cmp_rows(pair[1], pair[0]) {
                Ordering::Less => 0_u64,
                Ordering::Equal => 1_u64,
                Ordering::Greater => 2_u64,
            };
        }
        list.sort_by(|&left_idx, &right_idx| cmp_rows(left_idx, right_idx));
        for (rank_idx, row_idx) in list.into_iter().enumerate() {
            ranks[row_idx] = u64::try_from(rank_idx).unwrap();
        }
    }
    let rows = src
        .rows
        .iter()
        .enumerate()
        .map(|(row_idx, row)| {
            let mut out = row.clone();
            out.push(ranks[row_idx]);
            out.push(steps[row_idx]);
            out
        })
        .collect();
    RefTable {
        shape: Shape::from(out_cols),
        rows,
    }
}

/// Evaluate `OperatorCall::Capture` with plain uncached recursive slot matching.
fn ref_capture(
    args: &CaptureArguments,
    src: &RefTable,
    dict: &mut ryo_symbols::intern::types::Dictionary,
) -> RefTable {
    let fixture_words = ryo_symbols::factory::new(Off);
    let mut out_cols = ryo_table::table::service::columns(&src.shape).to_vec();
    for cap in &args.captures {
        out_cols.push(ShapeColumn {
            name: cap.clone(),
            kind: CellKind::Symbol,
        });
    }
    let path_col = find_col(&src.shape, &args.path).0;
    let sep = match &args.separator {
        CaptureSeparator::Unwritten => "",
        CaptureSeparator::Written(lit) => lit.as_ref(),
    };
    let mut rest = args.pattern.as_ref();
    let mut slot_names = Vec::new();
    while let Some((_, after)) = rest.split_once('{') {
        let Some((name, tail)) = after.split_once('}') else {
            break;
        };
        slot_names.push(name.trim_start_matches('*'));
        rest = tail;
    }
    let cap_slots: Vec<Option<usize>> = args
        .captures
        .iter()
        .map(|cap| slot_names.iter().position(|&slot| slot == cap.as_ref()))
        .collect();
    let mut rows = Vec::new();
    for src_row in &src.rows {
        let word = src_row[path_col];
        if word == u64::MAX {
            continue;
        }
        let Ok(id) = u32::try_from(word) else {
            continue;
        };
        if id == u32::MAX {
            continue;
        }
        let bytes = <&[u8]>::from(ryo_symbols::lookup::types::TextBytes::from(
            &dict[id.into()],
        ))
        .to_vec();
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let mut acc = Vec::new();
        let mut matches = Vec::new();
        walk_capture_slots(args.pattern.as_ref(), sep, text, &mut acc, &mut matches);
        for slots in matches {
            let mut out = src_row.clone();
            for slot in &cap_slots {
                let fragment = slot
                    .and_then(|idx| slots.get(idx).copied())
                    .unwrap_or_default();
                let interned = fixture_words.intern(dict, fragment.as_bytes().into());
                out.push(u64::from(u32::from(interned)));
            }
            rows.push(out);
        }
    }
    RefTable {
        shape: Shape::from(out_cols),
        rows,
    }
}

/// Evaluate one `OperatorCall` through the naive reference evaluator.
fn eval_operator(
    call: &OperatorCall,
    inputs: &[&RefTable],
    dict: &mut ryo_symbols::intern::types::Dictionary,
) -> RefTable {
    match call {
        OperatorCall::Select(args) => ref_select(args, inputs, dict),
        OperatorCall::Antijoin(args) => ref_antijoin(args, inputs),
        OperatorCall::Union(_) => ref_union(inputs),
        OperatorCall::Project(args) => ref_project(args, inputs[0]),
        OperatorCall::GroupMin(args) => ref_group_extreme(args, inputs[0], false),
        OperatorCall::GroupMax(args) => ref_group_extreme(args, inputs[0], true),
        OperatorCall::GroupCount(args) => ref_group_count(args, inputs[0]),
        OperatorCall::Order(args) => ref_order(args, inputs[0], dict),
        OperatorCall::Capture(args) => ref_capture(args, inputs[0], dict),
        OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Base(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Extend(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => {
            panic!("unexpected operator variant in differential oracle")
        }
    }
}

/// Evaluate an entire generated DAG in topological order via the naive reference evaluator.
fn eval_plan_reference(
    steps: &[GenStep],
    base_tables: &[RefTable],
    dict: &mut ryo_symbols::intern::types::Dictionary,
) -> RefTable {
    let mut results: Vec<RefTable> = Vec::with_capacity(steps.len());
    for step in steps {
        let resolved: Vec<&RefTable> = step
            .inputs
            .iter()
            .map(|input| match *input {
                GenInput::Catalog(idx) | GenInput::Relation(idx) => {
                    &base_tables[usize::try_from(idx).unwrap()]
                }
                GenInput::Node(idx) => &results[usize::try_from(idx).unwrap()],
            })
            .collect();
        results.push(eval_operator(&step.call, &resolved, dict));
    }
    results.pop().expect("plan has at least one step")
}

/// Canonical comparable cell value so `Symbol` comparisons verify spellings regardless of intern order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CanonicalCell {
    /// Raw 64-bit word for non-Symbol columns.
    Word(u64),
    /// Null sentinel (`u64::MAX`) in a Symbol column.
    NullSymbol,
    /// Decoded UTF-8/byte spelling in a Symbol column.
    SymbolBytes(Vec<u8>),
}

/// Convert raw table rows into sorted canonical rows for bit-for-bit multiplicity comparison.
fn canonicalize_rows(
    shape: &Shape,
    rows: &[Vec<u64>],
    dict: &ryo_symbols::intern::types::Dictionary,
) -> Vec<Vec<CanonicalCell>> {
    let cols = ryo_table::table::service::columns(shape);
    let mut out: Vec<Vec<CanonicalCell>> = rows
        .iter()
        .map(|row| {
            row.iter()
                .zip(cols)
                .map(|(&word, col)| {
                    if col.kind == CellKind::Symbol {
                        if word == u64::MAX {
                            CanonicalCell::NullSymbol
                        } else {
                            let id = u32::try_from(word).expect("valid symbol id");
                            let bytes: &[u8] =
                                ryo_symbols::lookup::types::TextBytes::from(&dict[id.into()])
                                    .into();
                            CanonicalCell::SymbolBytes(bytes.to_vec())
                        }
                    } else {
                        CanonicalCell::Word(word)
                    }
                })
                .collect()
        })
        .collect();
    out.sort();
    out
}

/// Compute a reachability bit-vector backwards from `root` over `steps`.
fn reachable_step_mask(steps: &[GenStep], root: PlanNodeId) -> Vec<bool> {
    let mut reachable = vec![false; steps.len()];
    let root_idx = usize::try_from(u32::from(root)).unwrap();
    let mut stack = vec![root_idx];
    reachable[root_idx] = true;
    while let Some(idx) = stack.pop() {
        for input in &steps[idx].inputs {
            if let GenInput::Node(up) = *input {
                let up_idx = usize::try_from(up).unwrap();
                if !reachable[up_idx] {
                    reachable[up_idx] = true;
                    stack.push(up_idx);
                }
            }
        }
    }
    reachable
}

/// Mark every DAG step reachable from the emitted `root` node and update `Coverage` from the real `PreparedProgram`.
fn record_reachable_coverage(
    plan: &crate::PreparedProgram,
    steps: &[GenStep],
    root: PlanNodeId,
    is_targeted_heavy: bool,
    coverage: &mut Coverage,
) {
    use crate::operands::types::FileDomain;
    use crate::prepare::types::{MultiplicityBlindness, ProbeReachability};
    let reachable = reachable_step_mask(steps, root);
    let root_idx = usize::try_from(u32::from(root)).unwrap();
    let nodes = &plan.as_ref().nodes;
    match nodes[root_idx].profile.file_domain {
        FileDomain::SingleFileClean => coverage.catalog_plans += 1,
        FileDomain::General => coverage.relation_plans += 1,
    }
    let mut has_blind = false;
    let mut has_probed = false;
    let mut has_counted = false;
    let mut has_multi_anti = false;
    let mut has_union = false;
    let mut has_project = false;
    let mut has_extreme = false;
    let mut has_cnt_every = false;
    let mut has_cnt_distinct = false;
    let mut has_order = false;
    let mut has_capture = false;
    let mut has_heavy = false;
    for (idx, is_live) in reachable.iter().enumerate() {
        if !*is_live {
            continue;
        }
        let bound = &nodes[idx];
        if bound.profile.multiplicity_blind == MultiplicityBlindness::Blind {
            has_blind = true;
        }
        if bound.profile.probe_reachable == ProbeReachability::HeavyPartition {
            has_heavy = true;
        }
        match &bound.call {
            OperatorCall::Select(args) => {
                if matches!(args.probe, ProbeMark::Probed(_)) {
                    has_probed = true;
                }
                if args.count == CountMark::Counted {
                    has_counted = true;
                }
            }
            OperatorCall::Antijoin(args) if args.left_on.len() >= 2 => has_multi_anti = true,
            OperatorCall::Union(_) => has_union = true,
            OperatorCall::Project(_) => has_project = true,
            OperatorCall::GroupMin(_) | OperatorCall::GroupMax(_) => has_extreme = true,
            OperatorCall::GroupCount(args) => match args.distinct {
                CountedRows::Every => has_cnt_every = true,
                CountedRows::Distinct(_) => has_cnt_distinct = true,
            },
            OperatorCall::Order(_) => has_order = true,
            OperatorCall::Capture(_) => has_capture = true,
            OperatorCall::Antijoin(_)
            | OperatorCall::AsOf(_)
            | OperatorCall::Axis(_)
            | OperatorCall::Base(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Difference(_)
            | OperatorCall::Extend(_)
            | OperatorCall::FitsRendered(_)
            | OperatorCall::Follow(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Intersection(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::Rows(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Words(_)
            | OperatorCall::Worklist(_) => {}
        }
    }
    coverage.blind_dedup_plans += usize::from(has_blind);
    coverage.probed_plans += usize::from(has_probed);
    coverage.counted_plans += usize::from(has_counted);
    coverage.multi_antijoin_plans += usize::from(has_multi_anti);
    coverage.union_plans += usize::from(has_union);
    coverage.project_plans += usize::from(has_project);
    coverage.group_extreme_plans += usize::from(has_extreme);
    coverage.group_count_every_plans += usize::from(has_cnt_every);
    coverage.group_count_distinct_plans += usize::from(has_cnt_distinct);
    coverage.order_plans += usize::from(has_order);
    coverage.capture_plans += usize::from(has_capture);
    if is_targeted_heavy && has_heavy {
        coverage.heavy_partition_targeted_plans += 1;
    }
}

/// Build a `PreparedProgram` from `steps` and `base_tables` and record reachable profile coverage.
fn prepare_real_plan(
    steps: &[GenStep],
    base_tables: &[RefTable],
    dict: &mut ryo_symbols::intern::types::Dictionary,
    is_targeted_heavy: bool,
    coverage: &mut Coverage,
) -> (crate::PreparedProgram, PlanNodeId) {
    let mut logical = preparing::logical_program();
    let mut registered_inputs: Vec<PlanInput<'static>> = Vec::new();
    let step_inputs: Vec<Vec<PlanInput<'static>>> = steps
        .iter()
        .map(|step| {
            step.inputs
                .iter()
                .map(|input| match *input {
                    GenInput::Catalog(idx) => {
                        let plan_input = PlanInput::Catalog {
                            input: idx.into(),
                            relation: ryo_relations::catalog::types::Relation::SyntaxTree,
                            slot: usize::try_from(idx).unwrap().into(),
                        };
                        if !registered_inputs.contains(&plan_input) {
                            registered_inputs.push(plan_input);
                            preparing::input(
                                &mut logical,
                                plan_input,
                                base_tables[usize::try_from(idx).unwrap()].shape.clone(),
                            );
                        }
                        plan_input
                    }
                    GenInput::Relation(idx) => {
                        let plan_input = PlanInput::Relation(idx.into());
                        if !registered_inputs.contains(&plan_input) {
                            registered_inputs.push(plan_input);
                            preparing::input(
                                &mut logical,
                                plan_input,
                                base_tables[usize::try_from(idx).unwrap()].shape.clone(),
                            );
                        }
                        plan_input
                    }
                    GenInput::Node(idx) => PlanInput::Node(PlanNodeId::from(idx)),
                })
                .collect()
        })
        .collect();

    let mut last_id = PlanNodeId::from(0_u32);
    for (step, inputs) in steps.iter().zip(&step_inputs) {
        last_id = preparing::node(
            &mut logical,
            LogicalNode {
                call: &step.call,
                inputs: PlanInputList(inputs.as_slice()),
                scope: StepScope::PerFile,
            },
        );
    }
    preparing::emit(&mut logical, 0_u32.into(), last_id, 0_u32.into());

    let plan = PrepareService::new(
        builder::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&logical, &[], dict)
    .expect("generated plan prepares cleanly");

    record_reachable_coverage(&plan, steps, last_id, is_targeted_heavy, coverage);
    (plan, last_id)
}

/// Convert `RefTable` fixtures into `builder::Inputs` for one file round.
fn make_file_inputs(tables: &[RefTable], empty_vocab: &TestTable) -> builder::Inputs {
    let test_tables = tables
        .iter()
        .map(|tbl| {
            let slices: Vec<&[u64]> = tbl.rows.iter().map(Vec::as_slice).collect();
            TestTable::from_rows(&tbl.shape, &slices)
        })
        .collect();
    builder::Inputs {
        tables: test_tables,
        hosted: Vec::new(),
        closed: false,
        file: 0_u64.into(),
        fail_next_fill: false,
        tree: FileTreeFactory::new(Off).empty(),
        grammar_kinds: empty_vocab.clone(),
        grammar_fields: empty_vocab.clone(),
        text_policy: Vec::new(),
        extent: crate::NativeExtent::Filled,
    }
}

/// Prepare and execute a generated plan through the REAL `PrepareService` + `RunService`,
/// optionally running a warmup file round first to exercise `StopsService` dirty-bitmask reuse.
fn run_real_plan(
    steps: &[GenStep],
    base_tables: &[RefTable],
    warmup_tables: Option<&[RefTable]>,
    mut dict: ryo_symbols::intern::types::Dictionary,
    is_targeted_heavy: bool,
    coverage: &mut Coverage,
) -> (Shape, Vec<Vec<u64>>, ryo_symbols::intern::types::Dictionary) {
    let (plan, last_id) =
        prepare_real_plan(steps, base_tables, &mut dict, is_targeted_heavy, coverage);
    let driver = RunService::new(
        builder::kernels(ryo_symbols::factory::new(Off), Off),
        StopsService::new(crate::FunctionItems::all(), Off),
        Off,
    );
    let mut worker = crate::FileBuffers::from(Store::<false>::default());
    let mut context = builder::Context {
        dictionaries: ryo_symbols::factory::new(Off),
        rendered: std::collections::BTreeMap::new(),
        dictionary: dict,
        bytes: b"fixture text".to_vec(),
    };
    let empty_vocab = TestTable::from_rows(&make_shape(&[("w", CellKind::Node)]), &[]);

    if let Some(warm) = warmup_tables {
        let mut warm_inputs = make_file_inputs(warm, &empty_vocab);
        driver
            .run(&plan, last_id, &mut worker, &mut warm_inputs, &mut context)
            .expect("warmup file round succeeds");
        running::ended(&mut worker);
    }

    let mut target_inputs = make_file_inputs(base_tables, &empty_vocab);
    driver
        .run(
            &plan,
            last_id,
            &mut worker,
            &mut target_inputs,
            &mut context,
        )
        .expect("target file round succeeds");
    let result = running::table(&worker, last_id);
    let out_shape = preparing::shape(&plan, last_id).clone();
    let out_rows = match result {
        NodeTable::Materialized(tbl) => tbl.rows_as_words(),
        NodeTable::Empty => Vec::new(),
        NodeTable::Absent => panic!("emitted node was never evaluated"),
    };
    running::ended(&mut worker);
    (out_shape, out_rows, context.dictionary)
}

/// Build a fresh dictionary pre-interned with `VOCAB`.
fn base_dictionary() -> (ryo_symbols::intern::types::Dictionary, Vec<u64>) {
    let fixture_words = ryo_symbols::factory::new(Off);
    let mut dict = ryo_symbols::factory::new(Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let ids = VOCAB
        .iter()
        .map(|text| {
            u64::from(u32::from(
                fixture_words.intern(&mut dict, text.as_bytes().into()),
            ))
        })
        .collect();
    (dict, ids)
}

/// Draw an adversarial `Node` or `Span` value (skewed constant, upper-32-bit-differing, or `u64::MAX`).
fn draw_node_or_span(rng: &mut Rng, skewed: bool, allow_null: bool) -> u64 {
    if allow_null && rng.chance(1, 7) {
        return u64::MAX;
    }
    if skewed {
        return (1_u64 << 40_u32) | 7_u64;
    }
    match rng.pick_index(4) {
        0 => u64::try_from(rng.pick_index(4)).unwrap(),
        // Values differing ONLY in the upper 32 bits!
        1 => (u64::try_from(rng.pick_index(4)).unwrap() << 32_u32) | 0x0000_0005_u64,
        2 => (1_u64 << 40_u32) | u64::try_from(rng.pick_index(4)).unwrap(),
        _ => u64::try_from(10_usize + rng.pick_index(5)).unwrap(),
    }
}

/// Draw an adversarial signed `Number` cell word (negative, zero, small positive, high-bit, or `u64::MAX`).
/// Excludes `-1_i64` because `(-1_i64).cast_unsigned() == u64::MAX` is reserved for the NULL sentinel.
fn draw_number(rng: &mut Rng, allow_null: bool) -> u64 {
    const POOL: &[i64] = &[-100, -5, -2, 0, 1, 2, 3, 7, 42, (1_i64 << 35_u32) + 5];
    if allow_null && rng.chance(1, 7) {
        return u64::MAX;
    }
    let word = POOL[rng.pick_index(POOL.len())].cast_unsigned();
    assert_ne!(
        word,
        u64::MAX,
        "non-null number draw must not collide with NULL sentinel"
    );
    word
}

/// Generate 3 small adversarial base tables (0..=12 rows) with shared 6-column schema.
fn generate_base_tables(
    rng: &mut Rng,
    sym_ids: &[u64],
    catalog_mode: bool,
) -> (Vec<RefTable>, Vec<GenInput>) {
    let schema = make_shape(&[
        ("file", CellKind::File),
        ("k0", CellKind::Node),
        ("k1", CellKind::Number),
        ("tag", CellKind::Symbol),
        ("span", CellKind::Span),
        ("pos", CellKind::Number),
    ]);
    let mut tables = Vec::with_capacity(3);
    let mut inputs = Vec::with_capacity(3);
    for rel_idx in 0_u32..3_u32 {
        let row_count = if rng.chance(1, 6) {
            0_usize
        } else {
            1_usize + rng.pick_index(11)
        };
        let skew_k0 = rng.chance(2, 5);
        let mut rows: Vec<Vec<u64>> = Vec::with_capacity(row_count);
        for row_idx in 0..row_count {
            if !catalog_mode && !rows.is_empty() && rng.chance(1, 4) {
                let dup = rows[rng.pick_index(rows.len())].clone();
                rows.push(dup);
                continue;
            }
            let file_val = if catalog_mode {
                0_u64
            } else {
                match rng.pick_index(4) {
                    0 | 1 => 0_u64,
                    2 => 1_u64,
                    _ => u64::MAX,
                }
            };
            let k0_val = draw_node_or_span(rng, skew_k0, true);
            let k1_val = draw_number(rng, true);
            let tag_val = if rng.chance(1, 8) {
                u64::MAX
            } else {
                sym_ids[rng.pick_index(7)]
            };
            let span_val = draw_node_or_span(rng, false, true);
            let pos_val = i64::try_from(row_idx * 3 + rng.pick_index(2))
                .unwrap()
                .cast_unsigned();
            let candidate = vec![file_val, k0_val, k1_val, tag_val, span_val, pos_val];
            if catalog_mode && rows.contains(&candidate) {
                continue;
            }
            rows.push(candidate);
        }
        tables.push(RefTable {
            shape: schema.clone(),
            rows,
        });
        inputs.push(if catalog_mode {
            GenInput::Catalog(rel_idx)
        } else {
            GenInput::Relation(rel_idx)
        });
    }
    (tables, inputs)
}

/// Build a random comparison comparator from the 6 supported operators.
fn draw_comparator(rng: &mut Rng) -> Comparator {
    match rng.pick_index(6) {
        0 => Comparator::Equal,
        1 => Comparator::NotEqual,
        2 => Comparator::Less,
        3 => Comparator::LessOrEqual,
        4 => Comparator::Greater,
        _ => Comparator::GreaterOrEqual,
    }
}

/// Build a column expression with an optional source alias.
fn col_expr(alias: Option<&str>, name: &ColumnName) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: match alias {
            None => SourceAlias::Unwritten,
            Some(label) => SourceAlias::Written(label.to_owned().into()),
        },
        column: name.clone(),
    })
}

/// Build a 1-source `Select` step over `src`.
fn build_select_one(rng: &mut Rng, src_input: GenInput, src_table: &RefTable) -> GenStep {
    let cols = ryo_table::table::service::columns(&src_table.shape);
    let pred_col = &cols[rng.pick_index(cols.len())];
    let condition = if rng.chance(1, 5) {
        RowCondition::Every
    } else {
        let expr = match pred_col.kind {
            CellKind::Number => {
                let cmp = draw_comparator(rng);
                let rhs = PlanExpression::Number(PlanNumber::Whole(
                    [-5_i64, 0, 1, 2, 7][rng.pick_index(5)].into(),
                ));
                PlanExpression::Compare(RowComparison {
                    comparator: cmp,
                    left: Box::new(col_expr(None, &pred_col.name)),
                    right: Box::new(rhs),
                })
            }
            CellKind::Symbol => {
                let cmp = draw_comparator(rng);
                let rhs = PlanExpression::Literal(PlanConstant::Text(
                    VOCAB[rng.pick_index(6)].to_owned().into(),
                ));
                PlanExpression::Compare(RowComparison {
                    comparator: cmp,
                    left: Box::new(col_expr(None, &pred_col.name)),
                    right: Box::new(rhs),
                })
            }
            CellKind::Node | CellKind::File | CellKind::Span | CellKind::Flag => {
                let other = cols
                    .iter()
                    .find(|cand| cand.kind == pred_col.kind)
                    .unwrap_or(pred_col);
                let cmp = if pred_col.kind == CellKind::File {
                    if rng.chance(1, 2) {
                        Comparator::Equal
                    } else {
                        Comparator::NotEqual
                    }
                } else {
                    draw_comparator(rng)
                };
                PlanExpression::Compare(RowComparison {
                    comparator: cmp,
                    left: Box::new(col_expr(None, &pred_col.name)),
                    right: Box::new(col_expr(None, &other.name)),
                })
            }
        };
        RowCondition::Tested(expr.into())
    };
    let columns = if cols.len() >= 2 && rng.chance(1, 2) {
        let keep = 1_usize + rng.pick_index(cols.len() - 1);
        let items: Vec<SelectItem> = cols
            .iter()
            .take(keep)
            .map(|col| SelectItem {
                name: col.name.clone(),
                value: col_expr(None, &col.name),
            })
            .collect();
        SelectedColumns::Items(items.into())
    } else {
        SelectedColumns::All
    };
    let count = if rng.chance(1, 5) {
        CountMark::Counted
    } else {
        CountMark::Unmarked
    };
    GenStep {
        call: OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0_usize.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns,
            condition,
            probe: ProbeMark::Unmarked,
            count,
        }),
        inputs: vec![src_input],
    }
}

/// Build projected `SelectItem`s for a 2-source `Select`, keeping only kept-side columns when `Probed`.
fn build_select_two_items(
    rng: &mut Rng,
    probe: &ProbeMark,
    l_cols: &[ShapeColumn],
    r_cols: &[ShapeColumn],
) -> Vec<SelectItem> {
    let mut items = Vec::new();
    match probe {
        ProbeMark::Probed(ord) if usize::from(*ord) == 1 => {
            let take = 1_usize + rng.pick_index(l_cols.len());
            for col in l_cols.iter().take(take) {
                items.push(SelectItem {
                    name: col.name.clone(),
                    value: col_expr(Some("l"), &col.name),
                });
            }
        }
        ProbeMark::Probed(ord) if usize::from(*ord) == 0 => {
            let take = 1_usize + rng.pick_index(r_cols.len());
            for col in r_cols.iter().take(take) {
                items.push(SelectItem {
                    name: col.name.clone(),
                    value: col_expr(Some("r"), &col.name),
                });
            }
        }
        ProbeMark::Unmarked | ProbeMark::Probed(_) | ProbeMark::Filtered(_) => {
            let drop_witness = rng.chance(1, 2);
            let mut used_names = Vec::new();
            let l_take = if drop_witness {
                1_usize + rng.pick_index(l_cols.len().min(3))
            } else {
                l_cols.len()
            };
            for col in l_cols.iter().take(l_take) {
                if !used_names.contains(&col.name) {
                    used_names.push(col.name.clone());
                    items.push(SelectItem {
                        name: col.name.clone(),
                        value: col_expr(Some("l"), &col.name),
                    });
                }
            }
            if !drop_witness || rng.chance(1, 2) {
                let r_take = 1_usize + rng.pick_index(r_cols.len().min(2));
                for (r_idx, col) in r_cols.iter().take(r_take).enumerate() {
                    let out_name = if used_names.contains(&col.name) {
                        col_name(&format!("r_{r_idx}"))
                    } else {
                        col.name.clone()
                    };
                    if !used_names.contains(&out_name) {
                        used_names.push(out_name.clone());
                        items.push(SelectItem {
                            name: out_name,
                            value: col_expr(Some("r"), &col.name),
                        });
                    }
                }
            }
        }
    }
    items
}

/// Build a 2-source `Select` step with equijoins, range predicates, `ProbeMark`, and key-dropping projections.
fn build_select_two(
    rng: &mut Rng,
    lhs_input: GenInput,
    lhs_table: &RefTable,
    rhs_input: GenInput,
    rhs_table: &RefTable,
) -> Option<GenStep> {
    let l_cols = ryo_table::table::service::columns(&lhs_table.shape);
    let r_cols = ryo_table::table::service::columns(&rhs_table.shape);
    let matching_pairs: Vec<(&ShapeColumn, &ShapeColumn)> = l_cols
        .iter()
        .flat_map(|lc| {
            r_cols
                .iter()
                .filter(move |rc| lc.kind == rc.kind)
                .map(move |rc| (lc, rc))
        })
        .collect();
    if matching_pairs.is_empty() {
        return None;
    }
    let (eq_l, eq_r) = matching_pairs[rng.pick_index(matching_pairs.len())];
    let primary_op = if rng.chance(3, 4) {
        Comparator::Equal
    } else if eq_l.kind == CellKind::File {
        Comparator::NotEqual
    } else {
        draw_comparator(rng)
    };
    let mut cond = PlanExpression::Compare(RowComparison {
        comparator: primary_op,
        left: Box::new(col_expr(Some("l"), &eq_l.name)),
        right: Box::new(col_expr(Some("r"), &eq_r.name)),
    });
    let orderable_pairs: Vec<(&ShapeColumn, &ShapeColumn)> = matching_pairs
        .iter()
        .copied()
        .filter(|(lc, _)| matches!(lc.kind, CellKind::Number | CellKind::Node | CellKind::Span))
        .collect();
    if !orderable_pairs.is_empty() && rng.chance(1, 2) {
        let (sec_l, sec_r) = orderable_pairs[rng.pick_index(orderable_pairs.len())];
        let sec_cmp = PlanExpression::Compare(RowComparison {
            comparator: draw_comparator(rng),
            left: Box::new(col_expr(Some("l"), &sec_l.name)),
            right: Box::new(col_expr(Some("r"), &sec_r.name)),
        });
        cond = PlanExpression::And(ExpressionPair {
            left: Box::new(cond),
            right: Box::new(sec_cmp),
        });
    }
    let probe = match rng.pick_index(5) {
        0 => ProbeMark::Probed(1_usize.into()),
        1 => ProbeMark::Probed(0_usize.into()),
        _ => ProbeMark::Unmarked,
    };
    let count = if rng.chance(1, 6) {
        CountMark::Counted
    } else {
        CountMark::Unmarked
    };
    let items = build_select_two_items(rng, &probe, l_cols, r_cols);
    Some(GenStep {
        call: OperatorCall::Select(SelectArguments {
            sources: vec![
                SelectSource {
                    step: 0_usize.into(),
                    alias: SourceAlias::Written("l".to_owned().into()),
                },
                SelectSource {
                    step: 1_usize.into(),
                    alias: SourceAlias::Written("r".to_owned().into()),
                },
            ],
            columns: SelectedColumns::Items(items.into()),
            condition: RowCondition::Tested(cond.into()),
            probe,
            count,
        }),
        inputs: vec![lhs_input, rhs_input],
    })
}

/// Build an `Antijoin` step (1-col or multi-col, including skewed col-0).
fn build_antijoin(
    rng: &mut Rng,
    lhs_input: GenInput,
    lhs_table: &RefTable,
    rhs_input: GenInput,
    rhs_table: &RefTable,
) -> Option<GenStep> {
    let l_cols = ryo_table::table::service::columns(&lhs_table.shape);
    let r_cols = ryo_table::table::service::columns(&rhs_table.shape);
    let mut pairs: Vec<(ColumnName, ColumnName)> = Vec::new();
    for lc in l_cols {
        if let Some(rc) = r_cols.iter().find(|rc| rc.kind == lc.kind) {
            pairs.push((lc.name.clone(), rc.name.clone()));
        }
    }
    if pairs.is_empty() {
        return None;
    }
    let key_count = if pairs.len() >= 2 && rng.chance(2, 3) {
        2_usize + rng.pick_index((pairs.len() - 1).min(2))
    } else {
        1_usize
    };
    let start = rng.pick_index(pairs.len());
    let mut left_on = Vec::with_capacity(key_count);
    let mut right_on = Vec::with_capacity(key_count);
    for offset in 0..key_count {
        let (ln, rn) = &pairs[(start + offset) % pairs.len()];
        if !left_on.contains(ln) {
            left_on.push(ln.clone());
            right_on.push(rn.clone());
        }
    }
    Some(GenStep {
        call: OperatorCall::Antijoin(AntijoinArguments {
            left: 0_usize.into(),
            right: 1_usize.into(),
            left_on,
            right_on,
        }),
        inputs: vec![lhs_input, rhs_input],
    })
}

/// Build a `Project` step over `src`.
fn build_project(rng: &mut Rng, src_input: GenInput, src_table: &RefTable) -> GenStep {
    let cols = ryo_table::table::service::columns(&src_table.shape);
    let keep = 1_usize + rng.pick_index(cols.len().min(3));
    let start = rng.pick_index(cols.len());
    let mut kept = Vec::with_capacity(keep);
    for offset in 0..keep {
        let name = cols[(start + offset) % cols.len()].name.clone();
        if !kept.contains(&name) {
            kept.push(name);
        }
    }
    GenStep {
        call: OperatorCall::Project(ProjectArguments {
            from: 0_usize.into(),
            columns: kept,
        }),
        inputs: vec![src_input],
    }
}

/// Build a `Union` step over 2 or 3 schema-compatible sources.
fn build_union(rng: &mut Rng, pool: &[(GenInput, &RefTable)]) -> Option<GenStep> {
    let first_idx = rng.pick_index(pool.len());
    let (first_in, first_tbl) = pool[first_idx];
    let first_cols = ryo_table::table::service::columns(&first_tbl.shape);
    let compatible: Vec<GenInput> = pool
        .iter()
        .filter(|(_, tbl)| {
            let cols = ryo_table::table::service::columns(&tbl.shape);
            cols.len() == first_cols.len()
                && first_cols.iter().all(|fc| {
                    cols.iter()
                        .any(|col| col.name == fc.name && col.kind == fc.kind)
                })
        })
        .map(|(input, _)| *input)
        .collect();
    if compatible.len() < 2 {
        return None;
    }
    let second_in = compatible[rng.pick_index(compatible.len())];
    let mut inputs = vec![first_in, second_in];
    let mut extra = Vec::new();
    if rng.chance(1, 3) {
        inputs.push(compatible[rng.pick_index(compatible.len())]);
        extra.push(2_usize.into());
    }
    Some(GenStep {
        call: OperatorCall::Union(UnionArguments {
            left: 0_usize.into(),
            right: 1_usize.into(),
            extra,
        }),
        inputs,
    })
}

/// Build a `GroupMin`, `GroupMax`, or `GroupCount(Every | Distinct)` step over `src`.
fn build_group(
    rng: &mut Rng,
    src_input: GenInput,
    src_table: &RefTable,
    step_idx: usize,
) -> Option<GenStep> {
    let cols = ryo_table::table::service::columns(&src_table.shape);
    if cols.is_empty() {
        return None;
    }
    let key_count = 1_usize + rng.pick_index(cols.len().min(2));
    let start = rng.pick_index(cols.len());
    let mut keys = Vec::with_capacity(key_count);
    for offset in 0..key_count {
        let name = cols[(start + offset) % cols.len()].name.clone();
        if !keys.contains(&name) {
            keys.push(name);
        }
    }
    match rng.pick_index(4) {
        0 | 1 => {
            let ord_col = cols
                .iter()
                .find(|col| col.kind == CellKind::Number)
                .or_else(|| cols.first())?;
            let args = GroupOrderArguments {
                from: 0_usize.into(),
                keys,
                order: ord_col.name.clone(),
            };
            let call = if rng.chance(1, 2) {
                OperatorCall::GroupMin(args)
            } else {
                OperatorCall::GroupMax(args)
            };
            Some(GenStep {
                call,
                inputs: vec![src_input],
            })
        }
        2 => Some(GenStep {
            call: OperatorCall::GroupCount(GroupCountArguments {
                from: 0_usize.into(),
                keys,
                count: col_name(&format!("cnt_{step_idx}")),
                distinct: CountedRows::Every,
            }),
            inputs: vec![src_input],
        }),
        _ => {
            let target = cols[rng.pick_index(cols.len())].name.clone();
            Some(GenStep {
                call: OperatorCall::GroupCount(GroupCountArguments {
                    from: 0_usize.into(),
                    keys,
                    count: col_name(&format!("dcnt_{step_idx}")),
                    distinct: CountedRows::Distinct(target),
                }),
                inputs: vec![src_input],
            })
        }
    }
}

/// Check whether `pos_col` values are unique within every partition defined by `key_cols`,
/// guaranteeing order-independent `Order` rank/step outputs even across join reorderings.
fn has_unique_position_per_partition(table: &RefTable, key_cols: &[usize], pos_col: usize) -> bool {
    let mut seen: Vec<(Vec<u64>, u64)> = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let pair = (
            key_cols.iter().map(|&idx| row[idx]).collect::<Vec<_>>(),
            row[pos_col],
        );
        if seen.contains(&pair) {
            return false;
        }
        seen.push(pair);
    }
    true
}

/// Build a partitioned `Order` step when `src_table` has unique partition positions.
fn build_order(
    rng: &mut Rng,
    src_input: GenInput,
    src_table: &RefTable,
    step_idx: usize,
) -> Option<GenStep> {
    let cols = ryo_table::table::service::columns(&src_table.shape);
    if cols.len() < 2 {
        return None;
    }
    let pos_idx = cols
        .iter()
        .position(|col| col.name.as_ref() == "pos")
        .or_else(|| cols.iter().position(|col| col.kind == CellKind::Number))?;
    let key_idx = rng.pick_index(cols.len());
    let key_cols = if cols.len() >= 3 && rng.chance(1, 3) {
        let second = (key_idx + 1) % cols.len();
        vec![key_idx, second]
    } else {
        vec![key_idx]
    };
    if !has_unique_position_per_partition(src_table, &key_cols, pos_idx) {
        return None;
    }
    // Avoid `CellKind::File` as `by` column since test `Context::path` spells every file identically.
    let orderable: Vec<usize> = cols
        .iter()
        .enumerate()
        .filter_map(|(idx, col)| (col.kind != CellKind::File).then_some(idx))
        .collect();
    if orderable.is_empty() {
        return None;
    }
    let by_idx = orderable[rng.pick_index(orderable.len())];
    let mode = if cols[by_idx].kind == CellKind::Symbol {
        OrderKind::Text
    } else if rng.chance(2, 3) {
        OrderKind::Number
    } else {
        OrderKind::Text
    };
    let direction = if rng.chance(1, 2) {
        SortDirection::Ascending
    } else {
        SortDirection::Descending
    };
    Some(GenStep {
        call: OperatorCall::Order(OrderArguments {
            from: 0_usize.into(),
            keys: key_cols.iter().map(|&idx| cols[idx].name.clone()).collect(),
            by: vec![OrderComparison {
                column: cols[by_idx].name.clone(),
                kind: mode,
                direction,
            }],
            position: cols[pos_idx].name.clone(),
            rank: col_name(&format!("rk_{step_idx}")),
            step: col_name(&format!("st_{step_idx}")),
        }),
        inputs: vec![src_input],
    })
}

/// Build a 1-to-many `Capture` step over a `Symbol` column of `src_table`.
fn build_capture(rng: &mut Rng, src_input: GenInput, src_table: &RefTable) -> Option<GenStep> {
    let cols = ryo_table::table::service::columns(&src_table.shape);
    let sym_col = cols.iter().find(|col| col.kind == CellKind::Symbol)?;
    let (pattern, separator, cap_names): (&str, CaptureSeparator, &[&str]) = match rng.pick_index(4)
    {
        0 => (
            "{left}/{*right}",
            CaptureSeparator::Written("/".to_owned().into()),
            &["left", "right"],
        ),
        1 => (
            "{*prefix}/{tail}",
            CaptureSeparator::Written("/".to_owned().into()),
            &["prefix", "tail"],
        ),
        2 => (
            "{head}/{mid}/{*rest}",
            CaptureSeparator::Written("/".to_owned().into()),
            &["head", "mid", "rest"],
        ),
        _ => (
            "{first}/{second}",
            CaptureSeparator::Unwritten,
            &["first", "second"],
        ),
    };
    let mut existing: Vec<ColumnName> = cols.iter().map(|col| col.name.clone()).collect();
    let captures: Vec<ColumnName> = cap_names
        .iter()
        .filter_map(|&slot| {
            let name = col_name(slot);
            if existing.contains(&name) {
                None
            } else {
                existing.push(name.clone());
                Some(name)
            }
        })
        .collect();
    Some(GenStep {
        call: OperatorCall::Capture(CaptureArguments {
            from: 0_usize.into(),
            path: sym_col.name.clone(),
            pattern: pattern.to_owned().into(),
            captures,
            separator,
        }),
        inputs: vec![src_input],
    })
}

/// Pick one random step from the available base and prior DAG sources.
fn generate_random_step(
    rng: &mut Rng,
    pool: &[(GenInput, &RefTable)],
    base_len: usize,
    step_idx: usize,
    is_last: bool,
) -> GenStep {
    let pick_source = |prng: &mut Rng| -> usize {
        if step_idx > 0 && prng.chance(2, 3) {
            base_len + prng.pick_index(step_idx)
        } else {
            prng.pick_index(pool.len())
        }
    };
    let kind_choice = if is_last && rng.chance(1, 3) {
        [2_usize, 3, 4, 5][rng.pick_index(4)]
    } else {
        rng.pick_index(8)
    };
    let generated = match kind_choice {
        0 => {
            let src_idx = pick_source(rng);
            Some(build_select_one(rng, pool[src_idx].0, pool[src_idx].1))
        }
        1 => {
            let lhs_idx = pick_source(rng);
            let rhs_idx = rng.pick_index(pool.len());
            build_select_two(
                rng,
                pool[lhs_idx].0,
                pool[lhs_idx].1,
                pool[rhs_idx].0,
                pool[rhs_idx].1,
            )
        }
        2 => {
            let lhs_idx = pick_source(rng);
            let rhs_idx = rng.pick_index(pool.len());
            build_antijoin(
                rng,
                pool[lhs_idx].0,
                pool[lhs_idx].1,
                pool[rhs_idx].0,
                pool[rhs_idx].1,
            )
        }
        3 => build_union(rng, pool),
        4 => {
            let src_idx = pick_source(rng);
            Some(build_project(rng, pool[src_idx].0, pool[src_idx].1))
        }
        5 => {
            let src_idx = pick_source(rng);
            build_group(rng, pool[src_idx].0, pool[src_idx].1, step_idx)
        }
        6 => {
            let src_idx = pick_source(rng);
            build_order(rng, pool[src_idx].0, pool[src_idx].1, step_idx)
        }
        _ => {
            let src_idx = pick_source(rng);
            build_capture(rng, pool[src_idx].0, pool[src_idx].1)
        }
    };
    generated.unwrap_or_else(|| {
        let src_idx = pick_source(rng);
        build_select_one(rng, pool[src_idx].0, pool[src_idx].1)
    })
}

/// Generate one random 3-to-6-node DAG and verify real vs naive reference outputs bit-for-bit.
fn run_random_dag_case(case_idx: usize, rng: &mut Rng, coverage: &mut Coverage) {
    let catalog_mode = rng.chance(1, 2);
    let (mut ref_dict, sym_ids) = base_dictionary();
    let (base_tables, base_inputs) = generate_base_tables(rng, &sym_ids, catalog_mode);
    let warmup_tables = rng.chance(1, 3).then(|| {
        let (warm, _) = generate_base_tables(rng, &sym_ids, catalog_mode);
        warm
    });

    let node_count = 3_usize + rng.pick_index(4);
    let mut steps: Vec<GenStep> = Vec::with_capacity(node_count);
    let mut step_tables: Vec<RefTable> = Vec::with_capacity(node_count);

    for step_idx in 0..node_count {
        let mut pool: Vec<(GenInput, &RefTable)> = base_inputs
            .iter()
            .copied()
            .zip(base_tables.iter())
            .collect();
        for (prev_idx, prev_tbl) in step_tables.iter().enumerate() {
            pool.push((GenInput::Node(u32::try_from(prev_idx).unwrap()), prev_tbl));
        }
        let step = generate_random_step(
            rng,
            &pool,
            base_inputs.len(),
            step_idx,
            step_idx + 1 == node_count,
        );
        let resolved: Vec<&RefTable> = step
            .inputs
            .iter()
            .map(|input| match *input {
                GenInput::Catalog(idx) | GenInput::Relation(idx) => {
                    &base_tables[usize::try_from(idx).unwrap()]
                }
                GenInput::Node(idx) => &step_tables[usize::try_from(idx).unwrap()],
            })
            .collect();
        let next_ref = eval_operator(&step.call, &resolved, &mut ref_dict);
        steps.push(step);
        step_tables.push(next_ref);
    }

    let mut expected_dict = base_dictionary().0;
    let expected = eval_plan_reference(&steps, &base_tables, &mut expected_dict);
    let (actual_shape, actual_rows, actual_dict) = run_real_plan(
        &steps,
        &base_tables,
        warmup_tables.as_deref(),
        base_dictionary().0,
        false,
        coverage,
    );
    if !actual_rows.is_empty() {
        coverage.non_empty_outputs += 1;
    }
    assert_eq!(
        actual_shape,
        expected.shape,
        "case {case_idx} shape mismatch (catalog={catalog_mode}, steps={})",
        steps.len()
    );
    let actual_canon = canonicalize_rows(&actual_shape, &actual_rows, &actual_dict);
    let expected_canon = canonicalize_rows(&expected.shape, &expected.rows, &expected_dict);
    assert_eq!(
        actual_canon,
        expected_canon,
        "case {case_idx} output mismatch (catalog={catalog_mode}, steps={})",
        steps.len()
    );
}

/// Exercise 80-row skewed multi-key `Antijoin` plans that trigger dynamic composite-hash fallback
/// (both left-indexed and right-indexed branches) against the naive reference evaluator.
fn run_skewed_antijoin_fallback_case(case_idx: usize, rng: &mut Rng, coverage: &mut Coverage) {
    let catalog_mode = case_idx.is_multiple_of(2);
    let schema = make_shape(&[
        ("file", CellKind::File),
        ("k0", CellKind::Node),
        ("k1", CellKind::Number),
        ("k2", CellKind::Span),
    ]);
    let left_len = if rng.chance(1, 2) { 80_usize } else { 40_usize };
    let right_len = if left_len == 80 { 72_usize } else { 96_usize };
    let right_shift = u64::try_from(rng.pick_index(4)).unwrap();
    let mut make_skewed = |len: usize, shift: u64| -> RefTable {
        let mut rows = Vec::with_capacity(len);
        for idx in 0..len {
            let file_val = if catalog_mode {
                0_u64
            } else {
                u64::try_from(idx % 2).unwrap()
            };
            let k0_val = (1_u64 << 42_u32) | 7_u64;
            let k1_val = if rng.chance(1, 10) {
                u64::MAX
            } else {
                u64::try_from((idx % 35) + usize::try_from(shift).unwrap()).unwrap()
            };
            let k2_val =
                (u64::try_from(idx % 4).unwrap() << 32_u32) | u64::try_from(idx % 17).unwrap();
            let row = vec![file_val, k0_val, k1_val, k2_val];
            if !catalog_mode || !rows.contains(&row) {
                rows.push(row);
            }
        }
        RefTable {
            shape: schema.clone(),
            rows,
        }
    };
    let left_tbl = make_skewed(left_len, 0);
    let right_tbl = make_skewed(right_len, right_shift);
    let base_tables = vec![left_tbl, right_tbl];
    let mk_in = |idx: u32| {
        if catalog_mode {
            GenInput::Catalog(idx)
        } else {
            GenInput::Relation(idx)
        }
    };
    let keys = vec![
        col_name("file"),
        col_name("k0"),
        col_name("k1"),
        col_name("k2"),
    ];
    let steps = vec![GenStep {
        call: OperatorCall::Antijoin(AntijoinArguments {
            left: 0_usize.into(),
            right: 1_usize.into(),
            left_on: keys.clone(),
            right_on: keys,
        }),
        inputs: vec![mk_in(0), mk_in(1)],
    }];
    let mut ref_dict = base_dictionary().0;
    let expected = eval_plan_reference(&steps, &base_tables, &mut ref_dict);
    let (actual_shape, actual_rows, actual_dict) = run_real_plan(
        &steps,
        &base_tables,
        None,
        base_dictionary().0,
        false,
        coverage,
    );
    if !actual_rows.is_empty() {
        coverage.non_empty_outputs += 1;
    }
    assert_eq!(
        actual_shape, expected.shape,
        "skewed antijoin fallback shape mismatch at case {case_idx}"
    );
    assert_eq!(
        canonicalize_rows(&actual_shape, &actual_rows, &actual_dict),
        canonicalize_rows(&expected.shape, &expected.rows, &ref_dict),
        "skewed antijoin fallback mismatch at case {case_idx}"
    );
}

/// Build a single-source `col <op> rhs` filter `OperatorCall::Select`.
fn simple_num_filter(col: &str, op: Comparator, rhs: i64) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0_usize.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: op,
                left: Box::new(col_expr(None, &col_name(col))),
                right: Box::new(PlanExpression::Number(PlanNumber::Whole(rhs.into()))),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Build the 17-step `HeavyPartition` closed subgraph + selective driver join DAG.
fn build_heavy_partition_steps(catalog_mode: bool) -> Vec<GenStep> {
    let mk_in = |idx: u32| {
        if catalog_mode {
            GenInput::Catalog(idx)
        } else {
            GenInput::Relation(idx)
        }
    };
    let mut steps = Vec::with_capacity(17);
    steps.push(GenStep {
        call: simple_num_filter("val", Comparator::GreaterOrEqual, 0),
        inputs: vec![mk_in(0)],
    });
    steps.push(GenStep {
        call: simple_num_filter("val", Comparator::Equal, 4),
        inputs: vec![GenInput::Node(0)],
    });
    for step_idx in 2_u32..14_u32 {
        let prev = if step_idx == 2 {
            GenInput::Node(0)
        } else {
            GenInput::Node(step_idx - 1)
        };
        steps.push(GenStep {
            call: OperatorCall::Antijoin(AntijoinArguments {
                left: 0_usize.into(),
                right: 1_usize.into(),
                left_on: vec![col_name("grp"), col_name("val")],
                right_on: vec![col_name("grp"), col_name("val")],
            }),
            inputs: vec![prev, GenInput::Node(1)],
        });
    }
    steps.push(GenStep {
        call: OperatorCall::Order(OrderArguments {
            from: 0_usize.into(),
            keys: vec![col_name("grp")],
            by: vec![OrderComparison {
                column: col_name("val"),
                kind: OrderKind::Number,
                direction: SortDirection::Ascending,
            }],
            position: col_name("pos"),
            rank: col_name("rk"),
            step: col_name("st"),
        }),
        inputs: vec![GenInput::Node(13)],
    });
    steps.push(GenStep {
        call: simple_num_filter("grp", Comparator::GreaterOrEqual, 0),
        inputs: vec![mk_in(2)],
    });
    let join_cond = PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(col_expr(Some("d"), &col_name("grp"))),
        right: Box::new(col_expr(Some("h"), &col_name("grp"))),
    });
    steps.push(GenStep {
        call: OperatorCall::Select(SelectArguments {
            sources: vec![
                SelectSource {
                    step: 0_usize.into(),
                    alias: SourceAlias::Written("d".to_owned().into()),
                },
                SelectSource {
                    step: 1_usize.into(),
                    alias: SourceAlias::Written("h".to_owned().into()),
                },
            ],
            columns: SelectedColumns::Items(
                vec![
                    SelectItem {
                        name: col_name("grp"),
                        value: col_expr(Some("d"), &col_name("grp")),
                    },
                    SelectItem {
                        name: col_name("val"),
                        value: col_expr(Some("h"), &col_name("val")),
                    },
                    SelectItem {
                        name: col_name("rk"),
                        value: col_expr(Some("h"), &col_name("rk")),
                    },
                    SelectItem {
                        name: col_name("st"),
                        value: col_expr(Some("h"), &col_name("st")),
                    },
                ]
                .into(),
            ),
            condition: RowCondition::Tested(join_cond.into()),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }),
        inputs: vec![GenInput::Node(15), GenInput::Node(14)],
    });
    steps
}

/// Exercise 15-node `HeavyPartition` closed partition-keyed subgraphs joined to a 0..3-row driver.
fn run_heavy_partition_pushdown_case(case_idx: usize, rng: &mut Rng, coverage: &mut Coverage) {
    let catalog_mode = case_idx.is_multiple_of(2);
    let data_shape = make_shape(&[
        ("file", CellKind::File),
        ("grp", CellKind::Node),
        ("val", CellKind::Number),
        ("pos", CellKind::Number),
    ]);
    let driver_shape = make_shape(&[("file", CellKind::File), ("grp", CellKind::Node)]);
    let mut data_rows = Vec::new();
    for idx in 0_u64..132_u64 {
        let grp = (u64::from(idx % 44 == 0) << 33_u32) | (idx % 44);
        let val = i64::try_from(idx % 5).unwrap().cast_unsigned();
        data_rows.push(vec![0_u64, grp, val, idx]);
    }
    let driver_len = rng.pick_index(4);
    let mut driver_rows = Vec::with_capacity(driver_len);
    for _ in 0..driver_len {
        let pick = u64::try_from(rng.pick_index(46)).unwrap();
        let grp = (u64::from(pick == 0) << 33_u32) | pick;
        let row = vec![0_u64, grp];
        if !catalog_mode || !driver_rows.contains(&row) {
            driver_rows.push(row);
        }
    }
    let base_tables = vec![
        RefTable {
            shape: data_shape.clone(),
            rows: data_rows,
        },
        RefTable {
            shape: data_shape,
            rows: Vec::new(),
        },
        RefTable {
            shape: driver_shape,
            rows: driver_rows,
        },
    ];
    let steps = build_heavy_partition_steps(catalog_mode);

    let mut ref_dict = base_dictionary().0;
    let expected = eval_plan_reference(&steps, &base_tables, &mut ref_dict);
    let (actual_shape, actual_rows, actual_dict) = run_real_plan(
        &steps,
        &base_tables,
        None,
        base_dictionary().0,
        true,
        coverage,
    );
    if !actual_rows.is_empty() {
        coverage.non_empty_outputs += 1;
    }
    assert_eq!(
        actual_shape, expected.shape,
        "heavy partition pushdown shape mismatch at case {case_idx}"
    );
    assert_eq!(
        canonicalize_rows(&actual_shape, &actual_rows, &actual_dict),
        canonicalize_rows(&expected.shape, &expected.rows, &ref_dict),
        "heavy partition pushdown mismatch at case {case_idx}"
    );
}

#[test]
fn seeded_differential_reference_oracle() {
    let mut rng = Rng::new(SEED);
    let mut coverage = Coverage::default();

    for case_idx in 0_usize..380_usize {
        run_random_dag_case(case_idx, &mut rng, &mut coverage);
    }
    for case_idx in 0_usize..10_usize {
        run_skewed_antijoin_fallback_case(case_idx, &mut rng, &mut coverage);
    }
    for case_idx in 0_usize..10_usize {
        run_heavy_partition_pushdown_case(case_idx, &mut rng, &mut coverage);
    }

    assert!(
        coverage.catalog_plans >= 100 && coverage.relation_plans >= 100,
        "must cover both SingleFileClean and General prepared plans: clean={} general={}",
        coverage.catalog_plans,
        coverage.relation_plans
    );
    assert!(
        coverage.blind_dedup_plans >= 10,
        "must trigger reachable MultiplicityBlindness::Blind dedup plans: {}",
        coverage.blind_dedup_plans
    );
    assert!(
        coverage.probed_plans >= 15,
        "must cover reachable ProbeMark::Probed semijoins: {}",
        coverage.probed_plans
    );
    assert!(
        coverage.counted_plans >= 15,
        "must cover reachable CountMark::Counted selects: {}",
        coverage.counted_plans
    );
    assert!(
        coverage.multi_antijoin_plans >= 20,
        "must cover reachable multi-column Antijoin plans: {}",
        coverage.multi_antijoin_plans
    );
    assert!(
        coverage.union_plans >= 15 && coverage.project_plans >= 15,
        "must cover reachable Union and Project: union={} project={}",
        coverage.union_plans,
        coverage.project_plans
    );
    assert!(
        coverage.group_extreme_plans >= 10
            && coverage.group_count_every_plans >= 8
            && coverage.group_count_distinct_plans >= 8,
        "must cover reachable GroupMin/GroupMax/GroupCount: extreme={} every={} distinct={}",
        coverage.group_extreme_plans,
        coverage.group_count_every_plans,
        coverage.group_count_distinct_plans
    );
    assert!(
        coverage.order_plans >= 10 && coverage.capture_plans >= 10,
        "must cover reachable Order and Capture: order={} capture={}",
        coverage.order_plans,
        coverage.capture_plans
    );
    assert_eq!(
        coverage.heavy_partition_targeted_plans, 5,
        "all 5 SingleFileClean targeted heavy-partition plans must engage HeavyPartition"
    );
    assert!(
        coverage.non_empty_outputs >= 150,
        "oracle must produce substantial non-empty outputs: {}",
        coverage.non_empty_outputs
    );
    std::io::Write::write_fmt(
        &mut std::io::stderr().lock(),
        format_args!(
            "differential oracle: 400 plans verified (non_empty={}, blind={}, heavy_part={}, clean={}, general={})\n",
            coverage.non_empty_outputs,
            coverage.blind_dedup_plans,
            coverage.heavy_partition_targeted_plans,
            coverage.catalog_plans,
            coverage.relation_plans
        ),
    )
    .expect("write differential oracle report");
}
