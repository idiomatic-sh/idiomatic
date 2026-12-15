// ignore: idiomatic.arch/file-length - scalar expression binder state machine (descend/resume/finish across PlanExpression variants) is one cohesive unit; splitting would drill mutable BindingState across files
//! Bind source-column references and scalar calls once before scanning rows.
use super::interface::BindingServicePort;
#[cfg(test)]
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort as _;
use crate::compare::types::{
    ExpressionColumn, LiteralText, PlanConstant, PlanExpression, Scalar, SourceAlias,
};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;

use ryo_table::table::{schema::Shape, types::CellKind};

/// Extract literal glob patterns from a `glob_any` argument list.
fn glob_patterns(items: &[PlanExpression]) -> Result<Vec<LiteralText>, OperatorFault> {
    items
        .iter()
        .map(|item| match item {
            PlanExpression::Literal(PlanConstant::Text(text)) => Ok(text.clone()),
            PlanExpression::And(_)
            | PlanExpression::Call(_)
            | PlanExpression::Column(_)
            | PlanExpression::Compare(_)
            | PlanExpression::In(_)
            | PlanExpression::List(_)
            | PlanExpression::Literal(_)
            | PlanExpression::Not(_)
            | PlanExpression::NotIn(_)
            | PlanExpression::Number(_)
            | PlanExpression::Or(_) => Err(OperatorFault::WrongBinding),
        })
        .collect()
}

/// Compile a membership predicate into a `SymbolSet` bitset when all items are homogeneous literals.
fn build_member(
    left: Scalar,
    items: Vec<Scalar>,
    membership: crate::compare::types::Membership,
) -> Scalar {
    if items.is_empty() {
        return Scalar::MemberSet(
            Box::new(left),
            CellKind::Symbol,
            std::iter::empty::<crate::compare::types::LiteralWord>().collect(),
            membership,
        );
    }
    let homogeneous = match items.first() {
        Some(Scalar::Value(kind @ (CellKind::Symbol | CellKind::Number), _)) => {
            let expected = *kind;
            let mut words = Vec::with_capacity(items.len());
            let mut all_match = true;
            for item in &items {
                if let Scalar::Value(item_kind, word) = item
                    && *item_kind == expected
                {
                    words.push(*word);
                } else {
                    all_match = false;
                    break;
                }
            }
            all_match.then_some((expected, words))
        }
        _ => None,
    };
    if let Some((kind, words)) = homogeneous {
        Scalar::MemberSet(
            Box::new(left),
            kind,
            words
                .into_iter()
                .map(|word| crate::compare::types::LiteralWord(u64::from(word)))
                .collect(),
            membership,
        )
    } else {
        Scalar::Member(Box::new(left), items, membership)
    }
}

/// Transition `binder` to its post-condition columns stage.
fn start_columns(binder: &mut super::schema::SelectBinder<'_>, condition: Scalar) {
    use super::schema::{BoundColumns, SelectStage};
    use crate::operands::types::SelectedColumns;
    match &binder.arguments.columns {
        SelectedColumns::All => {
            binder.pending = None;
            binder.stage = SelectStage::Finish {
                condition,
                columns: BoundColumns::All,
            };
        }
        SelectedColumns::Items(items) => {
            let slice = items.as_ref().0.as_ref();
            if let Some((first, rest)) = slice.split_first() {
                binder.pending = Some(&first.value);
                binder.stage = SelectStage::Values {
                    condition,
                    remaining: rest,
                    bound: Vec::with_capacity(slice.len()),
                };
            } else {
                binder.pending = None;
                binder.stage = SelectStage::Finish {
                    condition,
                    columns: BoundColumns::Items(Vec::new()),
                };
            }
        }
    }
}

/// Start resumable binding of a `SelectArguments` condition and projected columns.
impl<'a> From<&'a crate::operator_catalog::types::SelectArguments>
    for super::schema::SelectBinder<'a>
{
    fn from(arguments: &'a crate::operator_catalog::types::SelectArguments) -> Self {
        use super::schema::{BindFrame, SelectBinder, SelectStage};
        use crate::operands::types::{ProbeMark, RowCondition};
        let mut binder = SelectBinder {
            arguments,
            pending: None,
            frames: Vec::new(),
            admission: None,
            stage: SelectStage::Condition,
        };
        let pushed = match &arguments.probe {
            ProbeMark::Filtered(extra) => Some(extra.as_ref()),
            ProbeMark::Unmarked | ProbeMark::Probed(_) => None,
        };
        match (&arguments.condition, pushed) {
            (RowCondition::Tested(expr), Some(extra)) => {
                binder.frames.push(BindFrame::AndLeft(extra));
                binder.pending = Some(expr.as_ref());
            }
            (RowCondition::Tested(expr), None) => {
                binder.pending = Some(expr.as_ref());
            }
            (RowCondition::Every, Some(extra)) => {
                binder.pending = Some(extra);
            }
            (RowCondition::Every, None) => {
                start_columns(&mut binder, Scalar::Value(CellKind::Flag, 1.into()));
            }
        }
        binder
    }
}

/// Apply a compiled predicate result from `CompareServicePort::bind` / `CompareServicePort::bind_globs` to the top frame.
fn resume_compiled(
    binder: &mut super::schema::SelectBinder<'_>,
    compiled: Result<crate::compare::types::BoundComparison, OperatorFault>,
) -> Result<Option<Scalar>, OperatorFault> {
    use super::schema::BindFrame;
    use crate::compare::types::Function;
    match binder.frames.pop() {
        Some(BindFrame::AwaitGlobs { target }) => {
            let test = compiled?;
            binder.frames.push(BindFrame::TestTarget(test));
            binder.pending = Some(target);
            Ok(None)
        }
        Some(BindFrame::AwaitLiteral {
            function,
            target,
            arguments,
        }) => match compiled {
            Ok(test) => {
                binder.frames.push(BindFrame::TestTarget(test));
                binder.pending = Some(target);
                Ok(None)
            }
            Err(OperatorFault::InvalidPattern(detail)) if function == Function::Matches => {
                let crate::operator_catalog::errors::InvalidPatternFault { pattern, reason } =
                    *detail;
                let _first = binder.admission.get_or_insert_with(|| {
                    Box::new(OperatorFault::InvalidPattern(Box::new(
                        crate::operator_catalog::errors::InvalidPatternFault {
                            pattern: pattern.clone(),
                            reason: reason.clone(),
                        },
                    )))
                });
                let reason = std::sync::Arc::new(reason);
                if let Some((first, rest)) = arguments.split_first() {
                    binder.frames.push(BindFrame::RejectedArgs {
                        pattern,
                        reason,
                        remaining: rest,
                        bound: Vec::with_capacity(arguments.len()),
                    });
                    binder.pending = Some(first);
                    Ok(None)
                } else {
                    Ok(Some(Scalar::RejectedPattern(pattern, reason, Vec::new())))
                }
            }
            Err(other) => Err(other),
        },
        None
        | Some(
            BindFrame::CompareLeft { .. }
            | BindFrame::CompareRight { .. }
            | BindFrame::AndLeft(_)
            | BindFrame::AndRight(_)
            | BindFrame::OrLeft(_)
            | BindFrame::OrRight(_)
            | BindFrame::Not
            | BindFrame::MemberLeft { .. }
            | BindFrame::MemberItems { .. }
            | BindFrame::CallArgs { .. }
            | BindFrame::RejectedArgs { .. }
            | BindFrame::TestTarget(_),
        ) => Err(OperatorFault::WrongBinding),
    }
}

/// Fold a completed `Scalar` into pending continuation frames until either the expression completes
/// or another sub-expression is queued in `binder.pending`.
fn reduce_scalar(
    binder: &mut super::schema::SelectBinder<'_>,
    mut value: Scalar,
) -> Result<Option<Scalar>, OperatorFault> {
    use super::schema::BindFrame;
    use crate::compare::types::AnswerScope;
    while let Some(frame) = binder.frames.pop() {
        match frame {
            BindFrame::CompareLeft { comparator, right } => {
                binder.frames.push(BindFrame::CompareRight {
                    comparator,
                    left: value,
                });
                binder.pending = Some(right);
                return Ok(None);
            }
            BindFrame::CompareRight { comparator, left } => {
                value = Scalar::Compare(comparator, Box::new(left), Box::new(value));
            }
            BindFrame::AndLeft(right) => {
                binder.frames.push(BindFrame::AndRight(value));
                binder.pending = Some(right);
                return Ok(None);
            }
            BindFrame::AndRight(left) => {
                value = Scalar::And(Box::new(left), Box::new(value));
            }
            BindFrame::OrLeft(right) => {
                binder.frames.push(BindFrame::OrRight(value));
                binder.pending = Some(right);
                return Ok(None);
            }
            BindFrame::OrRight(left) => {
                value = Scalar::Or(Box::new(left), Box::new(value));
            }
            BindFrame::Not => {
                value = Scalar::Not(Box::new(value));
            }
            BindFrame::MemberLeft { items, membership } => {
                if let Some((first, rest)) = items.split_first() {
                    binder.frames.push(BindFrame::MemberItems {
                        left: value,
                        remaining: rest,
                        bound: Vec::with_capacity(items.len()),
                        membership,
                    });
                    binder.pending = Some(first);
                    return Ok(None);
                }
                value = build_member(value, Vec::new(), membership);
            }
            BindFrame::TestTarget(test) => {
                value = Scalar::Test(test, Box::new(value), AnswerScope::Shared);
            }
            frame @ (BindFrame::MemberItems { .. }
            | BindFrame::CallArgs { .. }
            | BindFrame::RejectedArgs { .. }) => {
                let Some(done) = reduce_list_frame(binder, frame, value)? else {
                    return Ok(None);
                };
                value = done;
            }
            BindFrame::AwaitGlobs { .. } | BindFrame::AwaitLiteral { .. } => {
                return Err(OperatorFault::WrongBinding);
            }
        }
    }
    Ok(Some(value))
}

/// Append one bound item to a list-accumulating frame (`MemberItems`, `CallArgs`, or `RejectedArgs`).
fn reduce_list_frame<'a>(
    binder: &mut super::schema::SelectBinder<'a>,
    frame: super::schema::BindFrame<'a>,
    value: Scalar,
) -> Result<Option<Scalar>, OperatorFault> {
    use super::schema::BindFrame;
    match frame {
        BindFrame::MemberItems {
            left,
            remaining,
            mut bound,
            membership,
        } => {
            bound.push(value);
            if let Some((next, rest)) = remaining.split_first() {
                binder.frames.push(BindFrame::MemberItems {
                    left,
                    remaining: rest,
                    bound,
                    membership,
                });
                binder.pending = Some(next);
                Ok(None)
            } else {
                Ok(Some(build_member(left, bound, membership)))
            }
        }
        BindFrame::CallArgs {
            function,
            remaining,
            mut bound,
        } => {
            bound.push(value);
            if let Some((next, rest)) = remaining.split_first() {
                binder.frames.push(BindFrame::CallArgs {
                    function,
                    remaining: rest,
                    bound,
                });
                binder.pending = Some(next);
                Ok(None)
            } else {
                Ok(Some(Scalar::Call(function, bound)))
            }
        }
        BindFrame::RejectedArgs {
            pattern,
            reason,
            remaining,
            mut bound,
        } => {
            bound.push(value);
            if let Some((next, rest)) = remaining.split_first() {
                binder.frames.push(BindFrame::RejectedArgs {
                    pattern,
                    reason,
                    remaining: rest,
                    bound,
                });
                binder.pending = Some(next);
                Ok(None)
            } else {
                Ok(Some(Scalar::RejectedPattern(pattern, reason, bound)))
            }
        }
        BindFrame::CompareLeft { .. }
        | BindFrame::CompareRight { .. }
        | BindFrame::AndLeft(_)
        | BindFrame::AndRight(_)
        | BindFrame::OrLeft(_)
        | BindFrame::OrRight(_)
        | BindFrame::Not
        | BindFrame::MemberLeft { .. }
        | BindFrame::TestTarget(_)
        | BindFrame::AwaitGlobs { .. }
        | BindFrame::AwaitLiteral { .. } => Err(OperatorFault::WrongBinding),
    }
}

/// Resume an expression traversal with the same dictionary across binding requests.
pub(super) struct BindingService<'a, I, L> {
    /// Operation recorder borrowed from the selecting worker.
    kit: &'a I,
    /// The worker's configured literal and column resolver.
    literals: &'a L,
}

impl<'a, I: Instruments, L: ScalarLiteralsServicePort> BindingService<'a, I, L> {
    /// Bind once before starting a selection, including all resumed steps.
    pub(super) const fn new(kit: &'a I, literals: &'a L) -> Self {
        Self { kit, literals }
    }
}

impl<I: Instruments, L: ScalarLiteralsServicePort> BindingServicePort for BindingService<'_, I, L> {
    fn bind_select_step(
        &self,
        binder: &mut super::schema::SelectBinder<'_>,
        compiled: Option<Result<crate::compare::types::BoundComparison, OperatorFault>>,
        shapes: &[&Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<super::schema::SelectBindStep, OperatorFault> {
        use super::schema::SelectBindStep;
        let kit = self.kit;
        let point = concat!(module_path!(), stringify!(::bind_select_step)).into();
        let start = kit.enter(point);
        let result = self
            .literals
            .step_select_inner(binder, compiled, shapes, symbols)
            .map_err(|later| binder.admission.take().map_or(later, |first| *first));
        let outcome = match &result {
            Ok(SelectBindStep::Done(_)) => stringify!(Done),
            Ok(SelectBindStep::NeedGlobs(_)) => stringify!(NeedGlobs),
            Ok(SelectBindStep::NeedLiteral(_, _)) => stringify!(NeedLiteral),
            Err(_) => stringify!(Failed),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        result
    }
}

/// Column identity key for folding repeated equality or inequality tests into one `MemberSet`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct FoldColumn {
    /// Bound source ordinal.
    source: crate::steps::types::SourceOrdinal,
    /// Column ordinal within `source`.
    column: ryo_table::table::schema::ColumnNumber,
    /// Homogeneous cell domain (`Symbol` or `Number`).
    kind: CellKind,
}

/// Accumulated literal words for one [`FoldColumn`] across a flat `Or` or `And` chain.
struct FoldBucket {
    /// Target column identity.
    key: FoldColumn,
    /// Number of contributing leaves in the chain.
    hits: ryo_table::table::types::Count,
    /// Collected literal words from all contributing leaves.
    words: Vec<crate::compare::types::LiteralWord>,
    /// Whether the folded `MemberSet` has already been emitted in place of the first leaf.
    emitted: FoldEmitState,
}

/// Extracted column and literal words from a single foldable leaf.
struct FoldContribution {
    /// Target column identity.
    key: FoldColumn,
    /// Literal words contributed by this leaf.
    words: Vec<crate::compare::types::LiteralWord>,
}

/// Whether a [`FoldBucket`] has already emitted its replacement `MemberSet`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FoldEmitState {
    /// Replacement has not yet been emitted.
    Pending,
    /// Replacement was emitted at the first matching leaf's position.
    Emitted,
}

/// Extract a foldable [`FoldContribution`] from one leaf of an `Or` or `And` chain.
fn extract_fold_leaf(
    leaf: &Scalar,
    comparator: crate::compare::types::Comparator,
    membership: crate::compare::types::Membership,
) -> Option<FoldContribution> {
    match leaf {
        Scalar::Compare(op, left, right) if *op == comparator => {
            for (col_side, val_side) in [
                (left.as_ref(), right.as_ref()),
                (right.as_ref(), left.as_ref()),
            ] {
                if let (Scalar::Column(source, column, col_kind), Scalar::Value(val_kind, word)) =
                    (col_side, val_side)
                    && col_kind == val_kind
                    && matches!(col_kind, CellKind::Symbol | CellKind::Number)
                    && u64::from(*word) != u64::MAX
                {
                    return Some(FoldContribution {
                        key: FoldColumn {
                            source: *source,
                            column: *column,
                            kind: *col_kind,
                        },
                        words: vec![crate::compare::types::LiteralWord(u64::from(*word))],
                    });
                }
            }
            None
        }
        Scalar::MemberSet(left, val_kind, set, mem) if *mem == membership => {
            if let Scalar::Column(source, column, col_kind) = left.as_ref()
                && col_kind == val_kind
                && matches!(col_kind, CellKind::Symbol | CellKind::Number)
            {
                return Some(FoldContribution {
                    key: FoldColumn {
                        source: *source,
                        column: *column,
                        kind: *col_kind,
                    },
                    words: set.words.to_vec(),
                });
            }
            None
        }
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::And(..)
        | Scalar::Or(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => None,
    }
}

/// Only the two chains whose comparison and null semantics permit folding.
#[derive(Clone, Copy)]
enum FoldChain {
    /// Any equality suffices.
    Disjunction,
    /// Every inequality must hold and the subject must be present.
    Conjunction,
}

/// Fold `>= 2` pure `col = lit` leaves in an `Or` chain (or `col != lit` conjuncts in an `And` chain)
/// targeting the same `(source, column, kind)` into one `Scalar::MemberSet`.
fn fold_chain(leaves: Vec<Scalar>, chain: FoldChain) -> Scalar {
    use crate::compare::types::{Comparator, Membership};
    use crate::operator_catalog::concepts::select_execution::service::{Fallibility, has_fallible};
    let (comparator, membership) = match chain {
        FoldChain::Disjunction => (Comparator::Equal, Membership::Inside),
        FoldChain::Conjunction => (Comparator::NotEqual, Membership::OutsidePresent),
    };

    let all_pure = leaves
        .iter()
        .all(|leaf| has_fallible(leaf) == Fallibility::Pure);
    let mut buckets: Vec<FoldBucket> = Vec::new();
    let mut leaf_bucket: Vec<Option<ryo_table::table::types::Count>> = Vec::new();
    if all_pure {
        leaf_bucket.reserve(leaves.len());
        for leaf in &leaves {
            if let Some(FoldContribution { key, words }) =
                extract_fold_leaf(leaf, comparator, membership)
            {
                if let Some((idx, bucket)) = buckets
                    .iter_mut()
                    .enumerate()
                    .find(|(_, bucket)| bucket.key == key)
                {
                    bucket.hits =
                        ryo_table::table::types::Count::from(usize::from(bucket.hits) + 1);
                    bucket.words.extend(words);
                    leaf_bucket.push(Some(ryo_table::table::types::Count::from(idx)));
                } else {
                    let idx = buckets.len();
                    buckets.push(FoldBucket {
                        key,
                        hits: ryo_table::table::types::Count::from(1),
                        words,
                        emitted: FoldEmitState::Pending,
                    });
                    leaf_bucket.push(Some(ryo_table::table::types::Count::from(idx)));
                }
            } else {
                leaf_bucket.push(None);
            }
        }
    }
    let any_folded = buckets.iter().any(|bucket| usize::from(bucket.hits) >= 2);
    let mut combined: Option<Scalar> = None;
    let mut push_term = |term: Scalar| {
        combined = Some(match combined.take() {
            None => term,
            Some(acc) => match chain {
                FoldChain::Disjunction => Scalar::Or(Box::new(acc), Box::new(term)),
                FoldChain::Conjunction => Scalar::And(Box::new(acc), Box::new(term)),
            },
        });
    };
    if any_folded {
        for (leaf, slot) in leaves.into_iter().zip(leaf_bucket) {
            if let Some(bucket_idx) = slot
                && let Some(bucket) = buckets.get_mut(usize::from(bucket_idx))
                && usize::from(bucket.hits) >= 2
            {
                if bucket.emitted == FoldEmitState::Pending {
                    bucket.emitted = FoldEmitState::Emitted;
                    let key = bucket.key;
                    let set = bucket.words.iter().copied().collect();
                    push_term(Scalar::MemberSet(
                        Box::new(Scalar::Column(key.source, key.column, key.kind)),
                        key.kind,
                        set,
                        membership,
                    ));
                }
            } else {
                push_term(leaf);
            }
        }
    } else {
        for leaf in leaves {
            push_term(leaf);
        }
    }
    combined.unwrap_or_else(|| Scalar::Value(CellKind::Flag, 1.into()))
}

/// Flatten nested `Or` chains iteratively without deep recursion and fold homogeneous equalities
/// into `Scalar::MemberSet(..., Inside)` (and symmetrically `And` of `!=` into `OutsidePresent`).
fn fold_membership(expr: Scalar) -> Scalar {
    match expr {
        Scalar::Or(left, right) => {
            let mut stack = vec![*right, *left];
            let mut leaves = Vec::new();
            while let Some(current) = stack.pop() {
                match current {
                    Scalar::Or(inner_left, inner_right) => {
                        stack.push(*inner_right);
                        stack.push(*inner_left);
                    }
                    other @ (Scalar::Column(..)
                    | Scalar::Value(..)
                    | Scalar::Compare(..)
                    | Scalar::And(..)
                    | Scalar::Not(_)
                    | Scalar::Member(..)
                    | Scalar::MemberSet(..)
                    | Scalar::Test(..)
                    | Scalar::RejectedPattern(..)
                    | Scalar::Call(..)) => leaves.push(fold_membership(other)),
                }
            }
            fold_chain(leaves, FoldChain::Disjunction)
        }
        Scalar::And(left, right) => {
            let mut stack = vec![*right, *left];
            let mut leaves = Vec::new();
            while let Some(current) = stack.pop() {
                match current {
                    Scalar::And(inner_left, inner_right) => {
                        stack.push(*inner_right);
                        stack.push(*inner_left);
                    }
                    other @ (Scalar::Column(..)
                    | Scalar::Value(..)
                    | Scalar::Compare(..)
                    | Scalar::Or(..)
                    | Scalar::Not(_)
                    | Scalar::Member(..)
                    | Scalar::MemberSet(..)
                    | Scalar::Test(..)
                    | Scalar::RejectedPattern(..)
                    | Scalar::Call(..)) => leaves.push(fold_membership(other)),
                }
            }
            fold_chain(leaves, FoldChain::Conjunction)
        }
        Scalar::Not(inner) => Scalar::Not(Box::new(fold_membership(*inner))),
        Scalar::Compare(op, left, right) => Scalar::Compare(
            op,
            Box::new(fold_membership(*left)),
            Box::new(fold_membership(*right)),
        ),
        Scalar::Member(left, items, membership) => Scalar::Member(
            Box::new(fold_membership(*left)),
            items.into_iter().map(fold_membership).collect(),
            membership,
        ),
        Scalar::MemberSet(left, kind, set, membership) => {
            Scalar::MemberSet(Box::new(fold_membership(*left)), kind, set, membership)
        }
        Scalar::Test(test, left, scope) => {
            Scalar::Test(test, Box::new(fold_membership(*left)), scope)
        }
        Scalar::RejectedPattern(pattern, reason, args) => Scalar::RejectedPattern(
            pattern,
            reason,
            args.into_iter().map(fold_membership).collect(),
        ),
        Scalar::Call(function, args) => {
            Scalar::Call(function, args.into_iter().map(fold_membership).collect())
        }
        leaf @ (Scalar::Column(..) | Scalar::Value(..)) => leaf,
    }
}

/// Complete one top-level expression (`Condition` or one `Values` item) and advance `binder.stage`.
fn finish_stage_expr(
    binder: &mut super::schema::SelectBinder<'_>,
    done_expr: Scalar,
) -> Result<Option<super::schema::BoundSelect>, OperatorFault> {
    use super::schema::{BoundColumns, BoundSelect, SelectStage};
    let done_expr = fold_membership(done_expr);
    match std::mem::replace(&mut binder.stage, SelectStage::Condition) {
        SelectStage::Condition => {
            start_columns(binder, done_expr);
            Ok(None)
        }
        SelectStage::Values {
            condition,
            remaining,
            mut bound,
        } => {
            bound.push(done_expr);
            if let Some((next, rest)) = remaining.split_first() {
                binder.stage = SelectStage::Values {
                    condition,
                    remaining: rest,
                    bound,
                };
                binder.pending = Some(&next.value);
                Ok(None)
            } else {
                Ok(Some(BoundSelect {
                    condition,
                    columns: BoundColumns::Items(bound),
                    admission: binder.admission.take(),
                }))
            }
        }
        SelectStage::Finish { .. } => Err(OperatorFault::WrongBinding),
    }
}

#[cfg(test)]
use super::service_test::PureBinder;

#[cfg(test)]
impl<I: Instruments, Words: ryo_symbols::intern::interface::InternServicePort>
    PureBinder<I, Words>
{
    /// Construct a pure test binder with its selected kit.
    pub(crate) fn new(dictionaries: Words, instruments: I) -> Self {
        Self {
            dictionaries,
            functions: crate::compare::service::CompareService::new(
                crate::FunctionItems::all(),
                instruments,
            ),
        }
    }
    /// Bind a call expression using pure literal compilation (for unit tests).
    fn bind_pure_call<'a>(
        &self,
        expression: &crate::compare::types::FunctionCall,
        shapes: &[&Shape],
        aliases: &(impl Iterator<Item = &'a SourceAlias> + Clone),
        symbols: &mut ryo_symbols::intern::types::Dictionary,
        admission: &mut Option<Box<OperatorFault>>,
    ) -> Result<Scalar, OperatorFault> {
        use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort as _;
        use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort as _;
        use crate::compare::types::{AnswerScope, BoundComparison, BoundPredicate, Function};
        let bound = if expression.function == Function::GlobAny
            && let [left, PlanExpression::List(items)] = &*expression.arguments
        {
            let patterns = glob_patterns(items)?;
            let program = self
                .functions
                .glob_compiler()
                .compile_globs(patterns.iter().map(|pattern| {
                    crate::compare::concepts::glob_pattern::types::GlobText(pattern.as_ref())
                }));
            Ok(Scalar::Test(
                BoundComparison::from(BoundPredicate::Globs(program)),
                Box::new(self.bind_pure(left, shapes, aliases.clone(), symbols, admission)?),
                AnswerScope::Shared,
            ))
        } else if matches!(
            crate::compare::collections::functions::interface::FunctionKind::from(
                expression.function
            ),
            crate::compare::collections::functions::interface::FunctionKind::Predicate
        ) && let [left, PlanExpression::Literal(PlanConstant::Text(right))] =
            &*expression.arguments
        {
            self.functions
                .bind_literal(expression.function, right.as_ref().as_bytes().into())
                .and_then(|test| {
                    Ok(Scalar::Test(
                        test,
                        Box::new(self.bind_pure(
                            left,
                            shapes,
                            aliases.clone(),
                            symbols,
                            admission,
                        )?),
                        AnswerScope::Shared,
                    ))
                })
        } else {
            let mut arguments = Vec::with_capacity(expression.arguments.len());
            for value in &expression.arguments {
                arguments.push(self.bind_pure(
                    value,
                    shapes,
                    aliases.clone(),
                    symbols,
                    admission,
                )?);
            }
            Ok(Scalar::Call(expression.function, arguments))
        };
        match bound {
            Err(OperatorFault::InvalidPattern(detail))
                if expression.function == Function::Matches =>
            {
                let crate::operator_catalog::errors::InvalidPatternFault { pattern, reason } =
                    *detail;
                let _first = admission.get_or_insert_with(|| {
                    Box::new(OperatorFault::InvalidPattern(Box::new(
                        crate::operator_catalog::errors::InvalidPatternFault {
                            pattern: pattern.clone(),
                            reason: reason.clone(),
                        },
                    )))
                });
                let mut arguments = Vec::with_capacity(expression.arguments.len());
                for value in &expression.arguments {
                    arguments.push(self.bind_pure(
                        value,
                        shapes,
                        aliases.clone(),
                        symbols,
                        admission,
                    )?);
                }
                Ok(Scalar::RejectedPattern(
                    pattern,
                    std::sync::Arc::new(reason),
                    arguments,
                ))
            }
            other => other,
        }
    }
    /// Resolve column aliases and bind literal patterns using pure literal compilation (for unit tests).
    pub(crate) fn bind_pure<'a>(
        &self,
        expr: &PlanExpression,
        shapes: &[&Shape],
        aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
        admission: &mut Option<Box<OperatorFault>>,
    ) -> Result<Scalar, OperatorFault> {
        self.bind_pure_raw(expr, shapes, aliases, symbols, admission)
            .map(fold_membership)
    }
    /// Inner recursive helper for `bind_pure` prior to `fold_membership`.
    fn bind_pure_raw<'a>(
        &self,
        expr: &PlanExpression,
        shapes: &[&Shape],
        aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
        admission: &mut Option<Box<OperatorFault>>,
    ) -> Result<Scalar, OperatorFault> {
        use crate::compare::types::{Membership, PlanNumber};
        Ok(match expr {
            PlanExpression::Column(reference) => {
                return self.column(reference, shapes, aliases, symbols);
            }
            PlanExpression::Literal(PlanConstant::Text(text)) => {
                self.literal(symbols, text.as_ref().as_bytes().into())
            }
            PlanExpression::Number(PlanNumber::Whole(number))
            | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(number))) => {
                Scalar::Value(
                    CellKind::Number,
                    (i64::from(*number).cast_unsigned()).into(),
                )
            }
            PlanExpression::Compare(cmp) => Scalar::Compare(
                cmp.comparator,
                Box::new(self.bind_pure_raw(
                    &cmp.left,
                    shapes,
                    aliases.clone(),
                    symbols,
                    admission,
                )?),
                Box::new(self.bind_pure_raw(&cmp.right, shapes, aliases, symbols, admission)?),
            ),
            PlanExpression::And(pair) => Scalar::And(
                Box::new(self.bind_pure_raw(
                    &pair.left,
                    shapes,
                    aliases.clone(),
                    symbols,
                    admission,
                )?),
                Box::new(self.bind_pure_raw(&pair.right, shapes, aliases, symbols, admission)?),
            ),
            PlanExpression::Or(pair) => Scalar::Or(
                Box::new(self.bind_pure_raw(
                    &pair.left,
                    shapes,
                    aliases.clone(),
                    symbols,
                    admission,
                )?),
                Box::new(self.bind_pure_raw(&pair.right, shapes, aliases, symbols, admission)?),
            ),
            PlanExpression::Not(operand) => Scalar::Not(Box::new(
                self.bind_pure_raw(operand, shapes, aliases, symbols, admission)?,
            )),
            PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
                let PlanExpression::List(items) = pair.right.as_ref() else {
                    return Err(OperatorFault::WrongBinding);
                };
                let left =
                    self.bind_pure_raw(&pair.left, shapes, aliases.clone(), symbols, admission)?;
                let mut bound_items = Vec::with_capacity(items.len());
                for item in items {
                    bound_items.push(self.bind_pure_raw(
                        item,
                        shapes,
                        aliases.clone(),
                        symbols,
                        admission,
                    )?);
                }
                build_member(
                    left,
                    bound_items,
                    if matches!(expr, PlanExpression::NotIn(_)) {
                        Membership::Outside
                    } else {
                        Membership::Inside
                    },
                )
            }
            PlanExpression::Call(expression) => {
                return self.bind_pure_call(expression, shapes, &aliases, symbols, admission);
            }
            PlanExpression::List(_)
            | PlanExpression::Literal(_)
            | PlanExpression::Number(PlanNumber::Fraction(_)) => {
                return Err(OperatorFault::WrongBinding);
            }
        })
    }
}

use crate::compare::concepts::scalar_literals::interface::ScalarLiteralsServicePort;
impl<Owner: crate::compare::concepts::select_binding::interface::SelectBindingServicePort>
    ScalarLiteralsServicePort for Owner
{
    fn column<'a>(
        &self,
        column: &ExpressionColumn,
        shapes: &[&Shape],
        aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<Scalar, OperatorFault> {
        let mut matched = None;
        for (source_index, (alias, shape)) in aliases.zip(shapes).enumerate() {
            if matches!(column.alias, SourceAlias::Unwritten)
                || *alias == column.alias
                || (shapes.len() == 1 && matches!(alias, SourceAlias::Unwritten))
            {
                matched = Some(*shape);
                if let Ok(id) = ryo_table::table::schema::ColumnNumber::try_from((
                    *shape,
                    column.column.as_ref().into(),
                )) {
                    let index = usize::try_from(u32::from(id))
                        .map_err(|_overflow| OperatorFault::MissingInput)?;
                    let kind = shape
                        .as_ref()
                        .get(index)
                        .ok_or(OperatorFault::MissingInput)?
                        .kind;
                    return Ok(Scalar::Column(source_index.into(), id, kind));
                }
            }
        }
        if matches!(column.alias, SourceAlias::Unwritten) {
            Ok(self.literal(symbols, column.column.as_ref().as_bytes().into()))
        } else {
            Err(match matched {
                Some(shape) => OperatorFault::NoColumnNamed(Box::new(
                    crate::operator_catalog::errors::NoColumnNamedFault {
                        name: column.column.clone(),
                        shape: shape.clone(),
                    },
                )),
                None => OperatorFault::MissingInput,
            })
        }
    }
    fn literal(
        &self,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
        text: ryo_symbols::lookup::types::TextBytes<'_>,
    ) -> Scalar {
        Scalar::Value(
            CellKind::Symbol,
            u64::from(u32::from(self.literals().intern(symbols, text))).into(),
        )
    }
    fn descend_call<'a>(
        &self,
        binder: &mut super::schema::SelectBinder<'a>,
        expression: &'a crate::compare::types::FunctionCall,
        shapes: &[&Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<Option<Result<Scalar, super::schema::SelectBindStep>>, OperatorFault> {
        use super::schema::{BindFrame, SelectBindStep};
        use crate::compare::collections::functions::interface::FunctionKind;
        use crate::compare::types::{Function, PlanNumber};
        let aliases = binder.arguments.sources.iter().map(|source| &source.alias);
        if expression.function == Function::GlobAny
            && let [left, PlanExpression::List(items)] = &*expression.arguments
        {
            let patterns = glob_patterns(items)?;
            binder.frames.push(BindFrame::AwaitGlobs { target: left });
            return Ok(Some(Err(SelectBindStep::NeedGlobs(patterns))));
        }
        if matches!(
            FunctionKind::from(expression.function),
            FunctionKind::Predicate
        ) && let [left, right] = &*expression.arguments
        {
            match right {
                PlanExpression::Literal(PlanConstant::Text(text)) => {
                    binder.frames.push(BindFrame::AwaitLiteral {
                        function: expression.function,
                        target: left,
                        arguments: &expression.arguments,
                    });
                    return Ok(Some(Err(SelectBindStep::NeedLiteral(
                        expression.function,
                        text.clone(),
                    ))));
                }
                PlanExpression::Number(PlanNumber::Whole(number))
                | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(number))) => {
                    if expression.function == Function::FloatTextGreaterOrEqual {
                        return Ok(Some(Ok(Scalar::Value(CellKind::Flag, 0.into()))));
                    }
                    binder.frames.push(BindFrame::AwaitLiteral {
                        function: expression.function,
                        target: left,
                        arguments: &expression.arguments,
                    });
                    return Ok(Some(Err(SelectBindStep::NeedLiteral(
                        expression.function,
                        i64::from(*number).to_string().into(),
                    ))));
                }
                PlanExpression::Column(reference)
                    if matches!(reference.alias, SourceAlias::Unwritten)
                        && matches!(
                            self.column(reference, shapes, aliases, symbols),
                            Ok(Scalar::Value(CellKind::Symbol, _))
                        ) =>
                {
                    binder.frames.push(BindFrame::AwaitLiteral {
                        function: expression.function,
                        target: left,
                        arguments: &expression.arguments,
                    });
                    return Ok(Some(Err(SelectBindStep::NeedLiteral(
                        expression.function,
                        reference.column.as_ref().to_owned().into(),
                    ))));
                }
                PlanExpression::And(_)
                | PlanExpression::Call(_)
                | PlanExpression::Column(_)
                | PlanExpression::Compare(_)
                | PlanExpression::In(_)
                | PlanExpression::List(_)
                | PlanExpression::Literal(_)
                | PlanExpression::Not(_)
                | PlanExpression::NotIn(_)
                | PlanExpression::Number(_)
                | PlanExpression::Or(_) => {}
            }
        }
        if let Some((first, rest)) = expression.arguments.split_first() {
            binder.frames.push(BindFrame::CallArgs {
                function: expression.function,
                remaining: rest,
                bound: Vec::with_capacity(expression.arguments.len()),
            });
            binder.pending = Some(first);
            Ok(None)
        } else {
            Ok(Some(Ok(Scalar::Call(expression.function, Vec::new()))))
        }
    }
    fn descend_expression<'a>(
        &self,
        binder: &mut super::schema::SelectBinder<'a>,
        expr: &'a PlanExpression,
        shapes: &[&Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<Option<Result<Scalar, super::schema::SelectBindStep>>, OperatorFault> {
        use super::schema::BindFrame;
        use crate::compare::types::{Membership, PlanNumber};
        let aliases = binder.arguments.sources.iter().map(|source| &source.alias);
        match expr {
            PlanExpression::Column(reference) => {
                Ok(Some(Ok(self.column(reference, shapes, aliases, symbols)?)))
            }
            PlanExpression::Literal(PlanConstant::Text(text)) => Ok(Some(Ok(
                self.literal(symbols, text.as_ref().as_bytes().into())
            ))),
            PlanExpression::Number(PlanNumber::Whole(number))
            | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(number))) => {
                Ok(Some(Ok(Scalar::Value(
                    CellKind::Number,
                    i64::from(*number).cast_unsigned().into(),
                ))))
            }
            PlanExpression::Compare(cmp) => {
                binder.frames.push(BindFrame::CompareLeft {
                    comparator: cmp.comparator,
                    right: &cmp.right,
                });
                binder.pending = Some(&cmp.left);
                Ok(None)
            }
            PlanExpression::And(pair) => {
                binder.frames.push(BindFrame::AndLeft(&pair.right));
                binder.pending = Some(&pair.left);
                Ok(None)
            }
            PlanExpression::Or(pair) => {
                binder.frames.push(BindFrame::OrLeft(&pair.right));
                binder.pending = Some(&pair.left);
                Ok(None)
            }
            PlanExpression::Not(operand) => {
                binder.frames.push(BindFrame::Not);
                binder.pending = Some(operand);
                Ok(None)
            }
            PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
                let PlanExpression::List(items) = pair.right.as_ref() else {
                    return Err(OperatorFault::WrongBinding);
                };
                let membership = if matches!(expr, PlanExpression::NotIn(_)) {
                    Membership::Outside
                } else {
                    Membership::Inside
                };
                binder
                    .frames
                    .push(BindFrame::MemberLeft { items, membership });
                binder.pending = Some(&pair.left);
                Ok(None)
            }
            PlanExpression::Call(expression) => {
                self.descend_call(binder, expression, shapes, symbols)
            }
            PlanExpression::List(_)
            | PlanExpression::Literal(_)
            | PlanExpression::Number(PlanNumber::Fraction(_)) => Err(OperatorFault::WrongBinding),
        }
    }
    fn step_select_inner(
        &self,
        binder: &mut super::schema::SelectBinder<'_>,
        compiled: Option<Result<crate::compare::types::BoundComparison, OperatorFault>>,
        shapes: &[&Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<super::schema::SelectBindStep, OperatorFault> {
        use super::schema::{BoundSelect, SelectBindStep, SelectStage};
        let mut ready = if let Some(res) = compiled {
            resume_compiled(binder, res)?
        } else {
            None
        };
        loop {
            if let Some(value) = ready.take() {
                if let Some(done_expr) = reduce_scalar(binder, value)?
                    && let Some(finished) = finish_stage_expr(binder, done_expr)?
                {
                    return Ok(SelectBindStep::Done(finished));
                }
                continue;
            }
            if let Some(expr) = binder.pending.take() {
                match self.descend_expression(binder, expr, shapes, symbols)? {
                    Some(Ok(leaf)) => ready = Some(leaf),
                    Some(Err(need)) => return Ok(need),
                    None => {}
                }
                continue;
            }
            match std::mem::replace(&mut binder.stage, SelectStage::Condition) {
                SelectStage::Finish { condition, columns } => {
                    return Ok(SelectBindStep::Done(BoundSelect {
                        condition,
                        columns,
                        admission: binder.admission.take(),
                    }));
                }
                SelectStage::Condition | SelectStage::Values { .. } => {
                    return Err(OperatorFault::WrongBinding);
                }
            }
        }
    }
}

use ryo_symbols::intern::interface::InternServicePort as _;

#[cfg(test)]
impl<I, Words: ryo_symbols::intern::interface::InternServicePort>
    crate::compare::concepts::select_binding::interface::SelectBindingServicePort
    for PureBinder<I, Words>
{
    type Words = Words;
    fn literals(&self) -> &Words {
        &self.dictionaries
    }
}
