//! Surviving-candidate condition evaluation, windowing, extents, and comment directive filtering.

use super::interface::EvaluatorServicePort;
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use crate::direct_match::schema::{
    BoundNode, BoundSlot, CommentDirectiveGrammar, CompiledClause, CompiledCondition,
    CompiledOrGroup, CompiledPolicy, ConditionRegex, DirectHit, DirectProgram, EquiJoinProperty,
    HitFactors, NodeIdentity, StructuralHit, value_has_window,
};
use instrumentation::{Instruments, PointName};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, Compatibility, Disposition, FloatPrecision, LiteralKey, RawComment,
    ScopedAnnotation, SuppressionRequest, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{AnnotationKind, NodeOperator};
use ryo_language::{ByteSpan, Flag, KindBits, NameText, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, MatchExtent, MatchProperty, MatchValue, PolicyRequest, PolicyScope, Series,
};
use ryo_table::table::types::Count;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// Measured surviving-candidate evaluator.
pub(super) struct EvaluatorService<I, G> {
    /// Exclusive measurement kit.
    instruments: I,
    /// Flow-graph reachability evaluator for `MatchValue::Path`.
    reachability: G,
}

impl<I: Instruments, G> EvaluatorService<I, G> {
    /// Bind the evaluator to its recorder and flow-reachability service.
    pub(super) const fn new(instruments: I, reachability: G) -> Self {
        Self {
            instruments,
            reachability,
        }
    }
}

/// Typed scalar value during condition evaluation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Scalar<'a> {
    /// Borrowed or owned byte slice.
    Bytes(Cow<'a, [u8]>),
    /// Signed integer scalar.
    Number(i64),
    /// Canonical expression key for structural compatibility checks.
    Expression(&'a ryo_language::walk::concepts::syntax_stream::schema::ExpressionKey),
    /// Lexical float ordering key with optional inferred single-precision alternate.
    Float(&'a str, &'a FloatPrecision),
}

/// Internal condition evaluation failure (rejection, not an engine error).
#[derive(Clone, Copy)]
enum EvalReject {
    /// Undefined operand or out-of-range slice.
    Undefined,
    /// Predicate evaluated to false.
    Mismatch,
}

/// One candidate row paired with its materialized `(slot, property)` facts.
type FactRow<Node> = (
    Vec<BoundSlot<Node>>,
    Vec<(Count, SyntaxProperty, SyntaxValue)>,
);

/// Grouped correlated rows keyed by `(clause_idx, identity_id, identity_start, identity_end)`.
type WindowGroups<Node> = BTreeMap<(usize, NodeIdentity, u32, u32), Vec<FactRow<Node>>>;

/// Computed window aggregate paired with its owning condition.
type WindowResult<'c> = (&'c CompiledCondition, Result<i64, EvalReject>);

/// Line and range suppression marks compiled from comment directives for one rule name.
#[derive(Default)]
struct DirectiveMarks {
    /// Zero-based line indices suppressed by `disable-line` / `disable-next-line`.
    lines: FxHashSet<usize>,
    /// Byte offset ranges suppressed by `disable` .. `enable`.
    ranges: Vec<Range<u32>>,
}

/// Active candidate row buffers mutated while evaluating `or` condition groups.
struct OrEvalCtx<'a, Node> {
    /// Mutable line-start index shared across the file.
    line_starts: &'a mut Vec<usize>,
    /// Current binding tuple (may have collection item spans).
    bindings: &'a [BoundSlot<Node>],
    /// Immutable original owners for fact reads.
    fact_owners: &'a [BoundSlot<Node>],
    /// Materialized `(slot, property, value)` triples for this row.
    facts: &'a mut Vec<(Count, SyntaxProperty, SyntaxValue)>,
}

/// Active candidate row buffers mutated while materializing lazy facts.
struct RowState<'a, Node> {
    /// Mutable line-start index shared across the file.
    line_starts: &'a mut Vec<usize>,
    /// Current binding tuple (may have collection item spans).
    bindings: &'a [BoundSlot<Node>],
    /// Immutable original owners for fact reads.
    fact_owners: &'a [BoundSlot<Node>],
    /// Materialized `(slot, property, value)` triples for this row.
    facts: &'a mut Vec<(Count, SyntaxProperty, SyntaxValue)>,
    /// Pending expanded rows scheduled by collections or flow paths.
    pending: &'a mut Vec<FactRow<Node>>,
}

impl<I, G> EvaluatorServicePort for EvaluatorService<I, G>
where
    I: Instruments,
    G: FlowReachabilityServicePort + Send + Sync,
{
    fn file_guards_hold(
        &self,
        guards: &[CompiledCondition],
        or_groups: &[CompiledOrGroup],
        file: NameText<'_>,
    ) -> bool {
        let empty_starts = Vec::new();
        let check = |guard: &CompiledCondition| {
            let ctx = EvalCtx {
                ops: &NoTreeOps,
                bindings: &[],
                source: &[],
                file,
                line_starts: &empty_starts,
                facts: &[],
                window: Err(EvalReject::Undefined),
            };
            eval_condition(guard, &ctx).is_ok()
        };
        guards.iter().all(check)
            && or_groups
                .iter()
                .all(|group| group.0.iter().any(|branch| branch.iter().all(check)))
    }

    fn evaluate<T, Pol>(
        &self,
        program: &DirectProgram,
        tree: &T,
        policy: &Pol,
        file: NameText<'_>,
        source: &[u8],
        hits: Vec<StructuralHit<T::Node>>,
    ) -> Result<Vec<DirectHit>, WalkError>
    where
        T: SyntaxTreeServicePort,
        Pol: PolicyServicePort,
    {
        if hits.is_empty() {
            return Ok(Vec::new());
        }
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.evaluate_hits(program, tree, policy, file, source, hits)
            })
    }
}

/// Mutable per-file output accumulators passed during projection.
struct OutputState<Facts> {
    /// Accepted findings ready for publication.
    published: Vec<DirectHit>,
    /// Findings awaiting comment-directive filtering.
    governed: Vec<(DirectHit, usize)>,
    /// Findings excluded by `MatchExtent::Exclude`.
    excluded: FxHashSet<((usize, NodeIdentity), (u32, u32))>,
    /// Earliest projected span per `(rule, id)` for `MatchExtent::First`.
    earliest: FxHashMap<(usize, NodeIdentity), (u32, u32)>,
    /// Lazily populated byte offsets of line starts.
    line_starts: Vec<usize>,
    /// Lazily prepared language policy facts (`#[allow(...)]`, etc.).
    policy_facts: OnceCell<Facts>,
}

/// Apply comment directives, exclude/first filtering, and deterministic dedup.
fn finalize_hits<T, Facts>(
    program: &DirectProgram,
    tree: &T,
    source: &[u8],
    mut out: OutputState<Facts>,
) -> Result<Vec<DirectHit>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    if !out.governed.is_empty() {
        let comments = tree.comments();
        if comments.is_empty() {
            for (candidate, _) in out.governed {
                out.published.push(candidate);
            }
        } else {
            let starts = ensure_line_starts(source, &mut out.line_starts);
            apply_comment_directives(
                program,
                source,
                starts,
                comments,
                &mut out.governed,
                &mut out.published,
            )?;
        }
    }
    out.published.retain(|item| {
        !out.excluded
            .contains(&((item.rule, item.id), (item.start, item.end)))
            && out
                .earliest
                .get(&(item.rule, item.id))
                .is_none_or(|span| *span == (item.start, item.end))
    });
    out.published
        .sort_unstable_by_key(|item| (item.rule, item.id, item.start, item.end));
    out.published.dedup();
    Ok(out.published)
}

/// Order CFG-needing candidates first so adapters build semantic+CFG at most once per file.
fn prioritize_cfg_hits<Node>(program: &DirectProgram, hits: &mut [StructuralHit<Node>]) {
    let has_cfg = hits.iter().any(|hit| {
        program
            .clauses
            .get(hit.clause.0)
            .is_some_and(|clause| clause.needs_cfg == Flag::Raised)
    });
    if has_cfg {
        hits.sort_by_key(|hit| {
            u8::from(
                program
                    .clauses
                    .get(hit.clause.0)
                    .is_none_or(|clause| clause.needs_cfg == Flag::Lowered),
            )
        });
    }
}

/// Shared read-only file inputs for surviving-candidate fact materialization.
struct FileView<'a, T, Pol> {
    /// Read-only native syntax tree.
    tree: &'a T,
    /// Language-supplied attribute suppression policy.
    policy: &'a Pol,
    /// Original UTF-8 source bytes.
    source: &'a [u8],
    /// Logical file name.
    file: NameText<'a>,
}

impl<I, G> EvaluatorService<I, G>
where
    I: Instruments,
    G: FlowReachabilityServicePort + Send + Sync,
{
    /// Evaluate all surviving structural hits for one file and produce deduplicated `DirectHit`s.
    fn evaluate_hits<T, Pol>(
        &self,
        program: &DirectProgram,
        tree: &T,
        policy: &Pol,
        file: NameText<'_>,
        source: &[u8],
        hits: Vec<StructuralHit<T::Node>>,
    ) -> Result<Vec<DirectHit>, WalkError>
    where
        T: SyntaxTreeServicePort,
        Pol: PolicyServicePort,
    {
        let view = FileView {
            tree,
            policy,
            source,
            file,
        };
        let mut out = OutputState::<Pol::Facts> {
            published: Vec::new(),
            governed: Vec::new(),
            excluded: FxHashSet::default(),
            earliest: FxHashMap::default(),
            line_starts: Vec::new(),
            policy_facts: OnceCell::new(),
        };
        let mut groups: WindowGroups<T::Node> = BTreeMap::new();
        let mut hits = hits;
        prioritize_cfg_hits(program, &mut hits);

        for hit in hits {
            let clause = program
                .clauses
                .get(hit.clause.0)
                .ok_or(WalkError::Library)?;
            let mut initial_rows = match hit.factors {
                HitFactors::Row(bindings) => vec![(bindings, Vec::new())],
                HitFactors::Factored { prefix, columns } => {
                    expand_factored_hit(clause, prefix, columns, &view)?
                }
            };
            for (init_bindings, init_facts) in initial_rows.drain(..) {
                let owners = (clause.has_collection == Flag::Raised).then(|| init_bindings.clone());
                let mut pending: Vec<FactRow<T::Node>> = vec![(init_bindings, init_facts)];

                'row: while let Some((bindings, mut facts)) = pending.pop() {
                    let fact_owners = owners.as_deref().unwrap_or(&bindings);
                    for cond in &clause.conditions {
                        let mut row_state = RowState {
                            line_starts: &mut out.line_starts,
                            bindings: &bindings,
                            fact_owners,
                            facts: &mut facts,
                            pending: &mut pending,
                        };
                        if !self.materialize_and_check(cond, &view, &mut row_state)? {
                            continue 'row;
                        }
                    }
                    if self.eval_or_groups(
                        &clause.or_groups,
                        &view,
                        &mut OrEvalCtx {
                            line_starts: &mut out.line_starts,
                            bindings: &bindings,
                            fact_owners,
                            facts: &mut facts,
                        },
                    )? == Flag::Lowered
                    {
                        continue 'row;
                    }
                    if clause.has_window == Flag::Raised {
                        if let Ok(key) = output_identity(clause.extent, &bindings) {
                            groups
                                .entry((hit.clause.0, key.id, key.start, key.end))
                                .or_default()
                                .push((bindings, facts));
                        }
                    } else {
                        record_projection(clause, hit.clause.0, &bindings, &view, &mut out)?;
                    }
                }
            }
        }

        for ((clause_idx, ..), group) in groups {
            let clause = program.clauses.get(clause_idx).ok_or(WalkError::Library)?;
            let windows = compute_windows(clause, &group, source);
            for (bindings, facts) in group {
                let starts = ensure_line_starts(source, &mut out.line_starts);
                if windows.iter().all(|(cond, value)| {
                    let ctx = EvalCtx {
                        ops: tree,
                        bindings: &bindings,
                        source,
                        file,
                        line_starts: starts,
                        facts: &facts,
                        window: *value,
                    };
                    eval_condition(cond, &ctx).is_ok()
                }) {
                    record_projection(clause, clause_idx, &bindings, &view, &mut out)?;
                }
            }
        }

        finalize_hits(program, tree, source, out)
    }

    /// Evaluate non-file parenthesized `or` condition groups for a single candidate row.
    fn eval_or_groups<T, Pol>(
        &self,
        groups: &[CompiledOrGroup],
        view: &FileView<'_, T, Pol>,
        ctx: &mut OrEvalCtx<'_, T::Node>,
    ) -> Result<Flag, WalkError>
    where
        T: SyntaxTreeServicePort,
        Pol: PolicyServicePort,
    {
        for group in groups {
            let mut matched = Flag::Lowered;
            'branch: for branch in &group.0 {
                let mark = ctx.facts.len();
                for cond in branch {
                    let mut branch_pending = Vec::new();
                    let mut row_state = RowState {
                        line_starts: ctx.line_starts,
                        bindings: ctx.bindings,
                        fact_owners: ctx.fact_owners,
                        facts: ctx.facts,
                        pending: &mut branch_pending,
                    };
                    if !self.materialize_and_check(cond, view, &mut row_state)? {
                        ctx.facts.truncate(mark);
                        continue 'branch;
                    }
                }
                matched = Flag::Raised;
                break;
            }
            if matched == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    /// Materialize lazy facts for one condition, expanding collections/flow paths if needed.
    fn materialize_and_check<T, Pol>(
        &self,
        cond: &CompiledCondition,
        view: &FileView<'_, T, Pol>,
        row: &mut RowState<'_, T::Node>,
    ) -> Result<bool, WalkError>
    where
        T: SyntaxTreeServicePort,
        Pol: PolicyServicePort,
    {
        for &(slot, property) in &cond.reads {
            if row
                .facts
                .iter()
                .any(|(seen_slot, seen_prop, _)| *seen_slot == slot && *seen_prop == property)
            {
                continue;
            }
            let Some(owner) = find_slot(row.fact_owners, slot) else {
                return Ok(false);
            };
            let value = match owner.node {
                BoundNode::Node(native) => view.tree.fact(native, property)?,
                BoundNode::Token {
                    owner: parent,
                    token,
                } => view.tree.token_fact(parent, token, property)?,
                BoundNode::Leaf => SyntaxValue::Absent,
            };

            if let MatchValue::Path(query) = &cond.condition.right {
                let SyntaxValue::Number(entry_num) = value else {
                    return Ok(false);
                };
                let Ok(entry) = usize::try_from(i64::from(entry_num)) else {
                    return Ok(false);
                };
                let graph = view.tree.flow_graph()?;
                let owner_span = ByteSpan {
                    start: owner.start.into(),
                    end: owner.end.into(),
                };
                for span in self
                    .reachability
                    .paths(graph, entry.into(), query, owner_span)?
                {
                    let mut next_bindings = row.bindings.to_vec();
                    if let Some(target) = find_slot_mut(&mut next_bindings, slot) {
                        target.start = u32::from(span.start);
                        target.end = u32::from(span.end);
                    }
                    let mut next_facts = row.facts.clone();
                    next_facts.push((slot, property, SyntaxValue::Number(entry_num)));
                    row.pending.push((next_bindings, next_facts));
                }
                return Ok(false);
            }

            if let SyntaxValue::Items(items) = &value {
                expand_items(slot, property, owner, items, row)?;
                return Ok(false);
            }

            row.facts.push((slot, property, value));
        }

        if matches!(cond.condition.right, MatchValue::Path(_))
            || value_has_window(&cond.condition.left) == Flag::Raised
            || value_has_window(&cond.condition.right) == Flag::Raised
        {
            return Ok(true);
        }

        let starts = ensure_line_starts(view.source, row.line_starts);
        let ctx = EvalCtx {
            ops: view.tree,
            bindings: row.bindings,
            source: view.source,
            file: view.file,
            line_starts: starts,
            facts: row.facts,
            window: Err(EvalReject::Undefined),
        };
        Ok(eval_condition(cond, &ctx).is_ok())
    }
}

/// Exact non-inferred literal inside an `ExpressionKey` for canonical equi-join bucketing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ExactLiteral {
    /// Non-empty integer suffix.
    Integer(Box<str>),
    /// Explicit double precision bit pattern.
    Double(u64),
}

/// Exact hashable join key for canonical prefix-major equi-joins in `evaluator`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum JoinKey {
    /// Signed integer key (`FieldIndex`, `Start`, `End`, `BindingId`, `ScopeId`, etc.).
    Number(i64),
    /// Exact byte sequence (`Text`, `StaticName`, `StringDecoded`, etc.).
    Bytes(Box<[u8]>),
    /// Exact non-inferred `ExpressionKey` whose `Compatibility` reduces to structural equality.
    Expression {
        /// Canonical structural expression shape.
        shape: Box<str>,
        /// Exact literal keys in source order.
        literals: Box<[ExactLiteral]>,
    },
}

/// Classification of one slot's equi-join property value.
enum JoinBucket {
    /// Undefined/absent value; cannot satisfy `Comparison::Equal`.
    Unsatisfiable,
    /// Context-sensitive value (`Single`/`Inferred`/empty-integer `ExpressionKey`); pairs with all valid rows.
    Wildcard,
    /// Exact deterministic key safe for hash-bucketing.
    Exact(JoinKey),
}

/// Classify a `SyntaxValue` for equi-join bucketing, failing loudly on unexpected `Items`.
fn classify_syntax_value(value: &SyntaxValue) -> Result<JoinBucket, WalkError> {
    match value {
        SyntaxValue::Number(num) => Ok(JoinBucket::Exact(JoinKey::Number(i64::from(*num)))),
        SyntaxValue::Text(text) => Ok(JoinBucket::Exact(JoinKey::Bytes(text.as_bytes().into()))),
        SyntaxValue::Expression(key) => {
            let mut exact_literals = Vec::with_capacity(key.literals.len());
            for lit in &key.literals {
                match lit {
                    LiteralKey::Integer(digits) if !digits.is_empty() => {
                        exact_literals.push(ExactLiteral::Integer(digits.clone()));
                    }
                    LiteralKey::Double(bits) => {
                        exact_literals.push(ExactLiteral::Double(*bits));
                    }
                    LiteralKey::Integer(_) | LiteralKey::Single(_) | LiteralKey::Inferred(..) => {
                        return Ok(JoinBucket::Wildcard);
                    }
                }
            }
            Ok(JoinBucket::Exact(JoinKey::Expression {
                shape: key.shape.clone(),
                literals: exact_literals.into_boxed_slice(),
            }))
        }
        SyntaxValue::Absent => Ok(JoinBucket::Unsatisfiable),
        SyntaxValue::Items(_) => Err(WalkError::Library),
        SyntaxValue::FloatOrder { .. }
        | SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::PatternStatus(_) => Ok(JoinBucket::Wildcard),
    }
}

/// Evaluate one `EquiJoinProperty` on `bindings` (reusing cached `facts` when already materialized).
fn eval_join_property<T, Pol>(
    view: &FileView<'_, T, Pol>,
    bindings: &[BoundSlot<T::Node>],
    facts: &mut Vec<(Count, SyntaxProperty, SyntaxValue)>,
    slot: Count,
    property: EquiJoinProperty,
) -> Result<JoinBucket, WalkError>
where
    T: SyntaxTreeServicePort,
    Pol: PolicyServicePort,
{
    let Some(bound) = find_slot(bindings, slot) else {
        return Ok(JoinBucket::Unsatisfiable);
    };
    match property {
        EquiJoinProperty::FieldIndex => {
            let val = i64::try_from(bound.field_index.0).map_err(|_err| WalkError::Library)?;
            Ok(JoinBucket::Exact(JoinKey::Number(val)))
        }
        EquiJoinProperty::Start => Ok(JoinBucket::Exact(JoinKey::Number(i64::from(bound.start)))),
        EquiJoinProperty::End => Ok(JoinBucket::Exact(JoinKey::Number(i64::from(bound.end)))),
        EquiJoinProperty::Text => {
            let Ok(bytes) = slice_bytes(view.source, bound.start, bound.end) else {
                return Ok(JoinBucket::Unsatisfiable);
            };
            Ok(JoinBucket::Exact(JoinKey::Bytes(bytes.into())))
        }
        EquiJoinProperty::Fact(prop) => {
            if let Some((_, _, existing)) = facts
                .iter()
                .find(|(seen_slot, seen_prop, _)| *seen_slot == slot && *seen_prop == prop)
            {
                return classify_syntax_value(existing);
            }
            let value = match bound.node {
                BoundNode::Node(native) => view.tree.fact(native, prop)?,
                BoundNode::Token { owner, token } => view.tree.token_fact(owner, token, prop)?,
                BoundNode::Leaf => SyntaxValue::Absent,
            };
            let bucket = classify_syntax_value(&value)?;
            facts.push((slot, prop, value));
            Ok(bucket)
        }
    }
}

/// Merge two sorted ascending index slices without duplicates, preserving exact column order.
fn merge_sorted_indices(exact: &[usize], wildcards: &[usize], out: &mut Vec<usize>) {
    out.clear();
    let (mut left_idx, mut right_idx) = (0_usize, 0_usize);
    while let (Some(&left_val), Some(&right_val)) = (exact.get(left_idx), wildcards.get(right_idx))
    {
        match left_val.cmp(&right_val) {
            Ordering::Less => {
                out.push(left_val);
                left_idx += 1;
            }
            Ordering::Greater => {
                out.push(right_val);
                right_idx += 1;
            }
            Ordering::Equal => {
                out.push(left_val);
                left_idx += 1;
                right_idx += 1;
            }
        }
    }
    if let Some(rest) = exact.get(left_idx..) {
        out.extend_from_slice(rest);
    }
    if let Some(rest) = wildcards.get(right_idx..) {
        out.extend_from_slice(rest);
    }
}

/// Join `current` prefix rows with `column` in exact prefix-major order using one canonical equi-join.
fn hash_join_column<T, Pol>(
    view: &FileView<'_, T, Pol>,
    current: Vec<FactRow<T::Node>>,
    column: &[Vec<BoundSlot<T::Node>>],
    left_slot: Count,
    right_slot: Count,
    property: EquiJoinProperty,
) -> Result<Vec<FactRow<T::Node>>, WalkError>
where
    T: SyntaxTreeServicePort,
    Pol: PolicyServicePort,
{
    let mut right_index: FxHashMap<JoinKey, Vec<usize>> =
        FxHashMap::with_capacity_and_hasher(column.len(), FxBuildHasher);
    let mut right_wildcards = Vec::new();
    let mut right_valid = Vec::new();
    let mut right_facts: Vec<Vec<(Count, SyntaxProperty, SyntaxValue)>> =
        Vec::with_capacity(column.len());

    for (col_idx, suffix) in column.iter().enumerate() {
        let mut facts = Vec::new();
        match eval_join_property(view, suffix, &mut facts, right_slot, property)? {
            JoinBucket::Unsatisfiable => {}
            JoinBucket::Wildcard => {
                right_wildcards.push(col_idx);
                right_valid.push(col_idx);
            }
            JoinBucket::Exact(key) => {
                right_index.entry(key).or_default().push(col_idx);
                right_valid.push(col_idx);
            }
        }
        right_facts.push(facts);
    }
    if right_valid.is_empty() {
        return Ok(Vec::new());
    }

    let mut out = Vec::new();
    let mut merged_indices = Vec::new();
    for (prefix_bindings, mut prefix_facts) in current {
        let bucket = eval_join_property(
            view,
            &prefix_bindings,
            &mut prefix_facts,
            left_slot,
            property,
        )?;
        let indices: &[usize] = match bucket {
            JoinBucket::Unsatisfiable => continue,
            JoinBucket::Wildcard => &right_valid,
            JoinBucket::Exact(key) => {
                let exact = right_index.get(&key).map_or(&[][..], Vec::as_slice);
                if right_wildcards.is_empty() {
                    exact
                } else {
                    merge_sorted_indices(exact, &right_wildcards, &mut merged_indices);
                    &merged_indices
                }
            }
        };
        for &col_idx in indices {
            if let (Some(suffix), Some(suffix_facts)) =
                (column.get(col_idx), right_facts.get(col_idx))
            {
                let mut bindings = Vec::with_capacity(prefix_bindings.len() + suffix.len());
                bindings.extend_from_slice(&prefix_bindings);
                bindings.extend_from_slice(suffix);
                let mut facts = Vec::with_capacity(prefix_facts.len() + suffix_facts.len());
                facts.extend_from_slice(&prefix_facts);
                facts.extend_from_slice(suffix_facts);
                out.push((bindings, facts));
            }
        }
    }
    Ok(out)
}

/// Expand one factored root structural hit into surviving `FactRow`s in canonical prefix-major order.
fn expand_factored_hit<T, Pol>(
    clause: &CompiledClause,
    prefix: Vec<BoundSlot<T::Node>>,
    columns: Vec<Vec<Vec<BoundSlot<T::Node>>>>,
    view: &FileView<'_, T, Pol>,
) -> Result<Vec<FactRow<T::Node>>, WalkError>
where
    T: SyntaxTreeServicePort,
    Pol: PolicyServicePort,
{
    let mut current: Vec<FactRow<T::Node>> = vec![(prefix, Vec::new())];
    for column in columns {
        if current.is_empty() || column.is_empty() {
            return Ok(Vec::new());
        }
        let Some((first_left, _)) = current.first() else {
            return Ok(Vec::new());
        };
        let Some(first_right) = column.first() else {
            return Ok(Vec::new());
        };
        let mut matched_join = None;
        for join in &clause.equi_joins {
            let left_in_cur = first_left.iter().any(|item| item.slot == join.left);
            let right_in_col = first_right.iter().any(|item| item.slot == join.right);
            if left_in_cur && right_in_col {
                matched_join = Some((join.left, join.right, join.property));
                break;
            }
            let right_in_cur = first_left.iter().any(|item| item.slot == join.right);
            let left_in_col = first_right.iter().any(|item| item.slot == join.left);
            if right_in_cur && left_in_col {
                matched_join = Some((join.right, join.left, join.property));
                break;
            }
        }
        if let Some((left_slot, right_slot, property)) = matched_join {
            current = hash_join_column(view, current, &column, left_slot, right_slot, property)?;
        } else {
            let mut next = Vec::with_capacity(current.len().saturating_mul(column.len()));
            for (prefix_bindings, prefix_facts) in &current {
                for suffix in &column {
                    let mut bindings = Vec::with_capacity(prefix_bindings.len() + suffix.len());
                    bindings.extend_from_slice(prefix_bindings);
                    bindings.extend_from_slice(suffix);
                    next.push((bindings, prefix_facts.clone()));
                }
            }
            current = next;
        }
    }
    Ok(current)
}

/// Expand a `SyntaxValue::Items` collection into per-item candidate rows.
fn expand_items<Node>(
    slot: Count,
    property: SyntaxProperty,
    owner: BoundSlot<Node>,
    items: &[SyntaxItem],
    row: &mut RowState<'_, Node>,
) -> Result<(), WalkError>
where
    Node: Copy,
{
    for item in items {
        let text = render_item(property, item)?;
        let mut next_bindings = row.bindings.to_vec();
        if let Some(target) = find_slot_mut(&mut next_bindings, slot) {
            if matches!(
                property,
                SyntaxProperty::BindingDeclaration | SyntaxProperty::BindingTarget
            ) {
                target.start = u32::from(item.span.start);
                target.end = u32::from(item.span.end);
                if property == SyntaxProperty::BindingDeclaration {
                    target.id = NodeIdentity {
                        start: target.start,
                        end: target.end,
                        kind: 0,
                    };
                }
            } else {
                target.start = owner
                    .start
                    .checked_add(u32::from(item.span.start))
                    .ok_or(WalkError::Library)?;
                target.end = owner
                    .start
                    .checked_add(u32::from(item.span.end))
                    .ok_or(WalkError::Library)?;
                if target.start > target.end || target.end > owner.end {
                    return Err(WalkError::Library);
                }
            }
        }
        let mut next_facts = row.facts.clone();
        next_facts.push((slot, property, SyntaxValue::Text(text)));
        row.pending.push((next_bindings, next_facts));
    }
    Ok(())
}

/// Find a captured slot by its `Count` index.
fn find_slot<Node>(bindings: &[BoundSlot<Node>], slot: Count) -> Option<BoundSlot<Node>>
where
    Node: Copy,
{
    bindings.iter().copied().find(|entry| entry.slot == slot)
}

/// Find a mutable captured slot by its `Count` index.
fn find_slot_mut<Node>(
    bindings: &mut [BoundSlot<Node>],
    slot: Count,
) -> Option<&mut BoundSlot<Node>> {
    bindings.iter_mut().find(|entry| entry.slot == slot)
}

/// Resolve the identity slot (`Keyed`/`Exclude` or primary `slot 0`).
fn output_identity<Node>(
    extent: MatchExtent,
    bindings: &[BoundSlot<Node>],
) -> Result<BoundSlot<Node>, EvalReject>
where
    Node: Copy,
{
    let slot = match extent {
        MatchExtent::Keyed(index) | MatchExtent::Exclude(index) => index,
        MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Span(_)
        | MatchExtent::FromLine(_)
        | MatchExtent::ThroughLine(_)
        | MatchExtent::Gap(_)
        | MatchExtent::LineUntil(_)
        | MatchExtent::Since(_)
        | MatchExtent::Until(_) => Count(0),
    };
    find_slot(bindings, slot).ok_or(EvalReject::Undefined)
}

/// Collect scoped suppression annotations using `tree.root()` + `tree.children()` ONLY when
/// a `Suppress` candidate actually survives and the grammar declares an `AnnotationKind`.
fn collect_scoped_annotations<T>(tree: &T, attr_kind: KindBits) -> Vec<ScopedAnnotation>
where
    T: SyntaxTreeServicePort,
{
    let mut out = Vec::new();
    let root = tree.root();
    let root_span = tree.node(root).span;
    let mut stack = vec![(root, root_span)];
    let mut children = Vec::new();
    while let Some((node, owner_span)) = stack.pop() {
        children.clear();
        tree.children(node, &mut children);
        for &child in &children {
            let facts = tree.node(child);
            if facts.kind == attr_kind {
                out.push(ScopedAnnotation {
                    span: facts.span,
                    owner: owner_span,
                });
            }
        }
        for child in children.iter().rev().copied() {
            let span = tree.node(child).span;
            stack.push((child, span));
        }
    }
    out
}

/// Resolve policy suppression lazily ONLY on a surviving candidate.
fn policy_disposition<T, Pol>(
    request: &PolicyRequest,
    bindings: &[BoundSlot<T::Node>],
    candidate: DirectHit,
    view: &FileView<'_, T, Pol>,
    facts_cell: &OnceCell<Pol::Facts>,
) -> Result<Disposition, WalkError>
where
    T: SyntaxTreeServicePort,
    Pol: PolicyServicePort,
{
    let shared = facts_cell.get_or_init(|| {
        let mut prepared = Pol::Facts::default();
        let annotations = match view.tree.annotation_kind() {
            AnnotationKind::Absent => Vec::new(),
            AnnotationKind::Kind(attr_kind) => collect_scoped_annotations(view.tree, attr_kind),
        };
        view.policy
            .prepare(ByteSlice::from(view.source), &annotations, &mut prepared);
        prepared
    });
    let (start, end) = match request.owner {
        PolicyScope::Binding(index) => {
            let owner = find_slot(bindings, index).ok_or(WalkError::Library)?;
            (owner.start, owner.end)
        }
        PolicyScope::Finding => (candidate.start, candidate.end),
    };
    Ok(view.policy.decide(
        shared,
        SuppressionRequest {
            kind: request.kind,
            argument: request.argument.as_ref().into(),
            span: ByteSpan {
                start: start.into(),
                end: end.into(),
            },
        },
    ))
}

/// Project one surviving binding row into `out`.
fn record_projection<T, Pol>(
    clause: &CompiledClause,
    clause_idx: usize,
    bindings: &[BoundSlot<T::Node>],
    view: &FileView<'_, T, Pol>,
    out: &mut OutputState<Pol::Facts>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
    Pol: PolicyServicePort,
{
    let Ok(candidate) = project_extent(clause, bindings, view.source, &mut out.line_starts) else {
        return Ok(());
    };
    if matches!(clause.extent, MatchExtent::Exclude(_)) {
        let _inserted = out.excluded.insert((
            (candidate.rule, candidate.id),
            (candidate.start, candidate.end),
        ));
        return Ok(());
    }
    if clause.extent == MatchExtent::First {
        let span = (candidate.start, candidate.end);
        let entry = out
            .earliest
            .entry((candidate.rule, candidate.id))
            .or_insert(span);
        *entry = span.min(*entry);
    }
    match &clause.policy {
        CompiledPolicy::Comments(_) => out.governed.push((candidate, clause_idx)),
        CompiledPolicy::Suppress(request) => {
            if policy_disposition(request, bindings, candidate, view, &out.policy_facts)?
                == Disposition::Publish
            {
                out.published.push(candidate);
            }
        }
        CompiledPolicy::Unconditional => {
            out.published.push(candidate);
        }
    }
    Ok(())
}

/// Compute the output span across all 11 `MatchExtent` modes.
fn project_extent<Node>(
    clause: &CompiledClause,
    bindings: &[BoundSlot<Node>],
    source: &[u8],
    line_starts: &mut Vec<usize>,
) -> Result<DirectHit, EvalReject>
where
    Node: Copy,
{
    let first = find_slot(bindings, Count(0)).ok_or(EvalReject::Undefined)?;
    let (start, end) = match clause.extent {
        MatchExtent::Exclude(_)
        | MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Keyed(_) => (first.start, first.end),
        MatchExtent::Span(slot) => {
            let last = find_slot(bindings, slot).ok_or(EvalReject::Undefined)?;
            (first.start.min(last.start), first.end.max(last.end))
        }
        MatchExtent::FromLine(slot) | MatchExtent::LineUntil(slot) => {
            let last = find_slot(bindings, slot).ok_or(EvalReject::Undefined)?;
            let starts = ensure_line_starts(source, line_starts);
            let pos = usize::try_from(first.start.min(last.start))
                .map_err(|_err| EvalReject::Undefined)?;
            let line = starts.partition_point(|&line_start| line_start <= pos);
            let begin_usize = *starts
                .get(line.checked_sub(1).ok_or(EvalReject::Undefined)?)
                .ok_or(EvalReject::Undefined)?;
            let begin = u32::try_from(begin_usize).map_err(|_err| EvalReject::Undefined)?;
            let stop = if matches!(clause.extent, MatchExtent::LineUntil(_)) {
                last.start
            } else {
                first.end.max(last.end)
            };
            (begin, stop)
        }
        MatchExtent::ThroughLine(slot) => {
            let last = find_slot(bindings, slot).ok_or(EvalReject::Undefined)?;
            let starts = ensure_line_starts(source, line_starts);
            let pos = usize::try_from(last.end.saturating_sub(1).max(last.start))
                .map_err(|_err| EvalReject::Undefined)?;
            let line = starts.partition_point(|&line_start| line_start <= pos);
            let stop_usize = starts.get(line).copied().unwrap_or(source.len());
            let stop = u32::try_from(stop_usize).map_err(|_err| EvalReject::Undefined)?;
            (first.start, stop)
        }
        MatchExtent::Since(slot) => {
            let last = find_slot(bindings, slot).ok_or(EvalReject::Undefined)?;
            (first.end, last.end)
        }
        MatchExtent::Until(slot) => {
            let last = find_slot(bindings, slot).ok_or(EvalReject::Undefined)?;
            (first.start, last.start)
        }
        MatchExtent::Gap(slot) => {
            let last = find_slot(bindings, slot).ok_or(EvalReject::Undefined)?;
            (first.end, last.start)
        }
    };
    if start > end {
        return Err(EvalReject::Undefined);
    }
    let identity = output_identity(clause.extent, bindings)?;
    Ok(DirectHit {
        rule: clause.rule,
        id: identity.id,
        start,
        end,
    })
}

/// Static operator lookup for condition evaluation (zero-cost no-op for pre-parse file guards).
trait OpLookup<Node> {
    /// Return the node's direct operator token, if any.
    fn node_operator(&self, node: Node) -> NodeOperator;
}

impl<T: SyntaxTreeServicePort> OpLookup<T::Node> for T {
    #[inline]
    fn node_operator(&self, node: T::Node) -> NodeOperator {
        self.operator(node)
    }
}

/// Zero-sized operator lookup for pre-parse file-only condition evaluation.
struct NoTreeOps;

impl OpLookup<()> for NoTreeOps {
    #[inline]
    fn node_operator(&self, (): ()) -> NodeOperator {
        NodeOperator::Absent
    }
}

/// Bundled read-only evaluation context for scalar condition expressions.
struct EvalCtx<'a, Node, O> {
    /// Static operator lookup.
    ops: &'a O,
    /// Bound slot table for the current candidate row.
    bindings: &'a [BoundSlot<Node>],
    /// Raw UTF-8 source bytes.
    source: &'a [u8],
    /// Logical file path.
    file: NameText<'a>,
    /// Line-start byte offsets.
    line_starts: &'a [usize],
    /// Materialized provider facts for this candidate row.
    facts: &'a [(Count, SyntaxProperty, SyntaxValue)],
    /// Optional window aggregate value.
    window: Result<i64, EvalReject>,
}

/// Evaluate one compiled condition against materialized facts and optional window aggregate.
fn eval_condition<Node, O>(
    cond: &CompiledCondition,
    ctx: &EvalCtx<'_, Node, O>,
) -> Result<(), EvalReject>
where
    Node: Copy,
    O: OpLookup<Node>,
{
    let left = eval_value(&cond.condition.left, ctx)?;
    let right = eval_value(&cond.condition.right, ctx)?;
    match cond.condition.comparison {
        Comparison::Matches | Comparison::Excludes => {
            let Scalar::Bytes(bytes) = left else {
                return Err(EvalReject::Undefined);
            };
            let ConditionRegex::Pattern(pattern) = &cond.regex else {
                return Err(EvalReject::Undefined);
            };
            let matched = pattern.is_match(&bytes);
            if matched == (cond.condition.comparison == Comparison::Matches) {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        Comparison::In | Comparison::NotIn => {
            let Scalar::Bytes(bytes) = left else {
                return Err(EvalReject::Undefined);
            };
            let MatchValue::ByteSet(values) = &cond.condition.right else {
                return Err(EvalReject::Undefined);
            };
            let matched = values
                .iter()
                .any(|item| item.as_ref().as_bytes() == bytes.as_ref());
            if matched == (cond.condition.comparison == Comparison::In) {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        cmp @ (Comparison::Equal
        | Comparison::Unequal
        | Comparison::Less
        | Comparison::AtMost
        | Comparison::Greater
        | Comparison::AtLeast) => {
            let order = compare_scalars(&left, &right);
            let satisfied = match cmp {
                Comparison::Equal => order == Ordering::Equal,
                Comparison::Unequal => order != Ordering::Equal,
                Comparison::Less => order == Ordering::Less,
                Comparison::Greater => order == Ordering::Greater,
                Comparison::AtMost => order != Ordering::Greater,
                Comparison::AtLeast => order != Ordering::Less,
                Comparison::Matches | Comparison::Excludes | Comparison::In | Comparison::NotIn => {
                    false
                }
            };
            if satisfied {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
    }
}

/// Compare two typed scalars honoring `ExpressionKey` compatibility and inferred float precision.
fn compare_scalars(left: &Scalar<'_>, right: &Scalar<'_>) -> Ordering {
    match (left, right) {
        (Scalar::Expression(lhs), Scalar::Expression(rhs))
            if Compatibility::from((*lhs, *rhs)) == Compatibility::Compatible =>
        {
            Ordering::Equal
        }
        (
            Scalar::Float(_, FloatPrecision::Inferred(single)),
            Scalar::Float(rhs, FloatPrecision::Single),
        ) => single.as_str().cmp(*rhs),
        (
            Scalar::Float(lhs, FloatPrecision::Single),
            Scalar::Float(_, FloatPrecision::Inferred(single)),
        ) => (*lhs).cmp(single.as_str()),
        (Scalar::Float(lhs, _), Scalar::Float(rhs, _)) => lhs.cmp(rhs),
        _ => left.cmp(right),
    }
}

/// Evaluate one `MatchValue` expression.
fn eval_value<'a, Node, O>(
    expr: &'a MatchValue,
    ctx: &EvalCtx<'a, Node, O>,
) -> Result<Scalar<'a>, EvalReject>
where
    Node: Copy,
    O: OpLookup<Node>,
{
    match expr {
        MatchValue::Bytes(text) => Ok(Scalar::Bytes(Cow::Borrowed(text.as_ref().as_bytes()))),
        MatchValue::ByteSet(_) => Ok(Scalar::Bytes(Cow::Borrowed(&[]))),
        MatchValue::Path(_) => Err(EvalReject::Undefined),
        MatchValue::Number(value) => Ok(Scalar::Number(i64::from(*value))),
        MatchValue::Read(_, MatchProperty::File) => {
            Ok(Scalar::Bytes(Cow::Borrowed(ctx.file.0.as_bytes())))
        }
        MatchValue::Read(slot, prop) => {
            let bound = find_slot(ctx.bindings, *slot).ok_or(EvalReject::Undefined)?;
            eval_property(bound, *prop, ctx)
        }
        MatchValue::Between(lhs, rhs) => {
            let left = find_slot(ctx.bindings, *lhs).ok_or(EvalReject::Undefined)?;
            let right = find_slot(ctx.bindings, *rhs).ok_or(EvalReject::Undefined)?;
            Ok(Scalar::Bytes(Cow::Borrowed(slice_bytes(
                ctx.source,
                left.end,
                right.start,
            )?)))
        }
        MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..) => {
            Ok(Scalar::Number(ctx.window?))
        }
        MatchValue::BitLength(input, base_expr) => {
            let Scalar::Bytes(digits) = eval_value(input, ctx)? else {
                return Err(EvalReject::Undefined);
            };
            let Scalar::Number(base_i64) = eval_value(base_expr, ctx)? else {
                return Err(EvalReject::Undefined);
            };
            let base = u32::try_from(base_i64).map_err(|_err| EvalReject::Undefined)?;
            if !(2..=36).contains(&base) {
                return Err(EvalReject::Undefined);
            }
            let text = std::str::from_utf8(&digits).map_err(|_err| EvalReject::Undefined)?;
            let val = u128::from_str_radix(&text.replace('_', ""), base)
                .map_err(|_err| EvalReject::Undefined)?;
            Ok(Scalar::Number(i64::from(val.bit_width())))
        }
        MatchValue::StripPrefix(inner, fix) | MatchValue::StripSuffix(inner, fix) => {
            let Scalar::Bytes(bytes) = eval_value(inner, ctx)? else {
                return Err(EvalReject::Undefined);
            };
            let needle = fix.as_ref().as_bytes();
            let is_prefix = matches!(expr, MatchValue::StripPrefix(..));
            let strip = |slice: &'a [u8]| {
                if is_prefix {
                    slice.strip_prefix(needle)
                } else {
                    slice.strip_suffix(needle)
                }
            };
            let stripped = match bytes {
                Cow::Borrowed(slice) => Cow::Borrowed(strip(slice).ok_or(EvalReject::Mismatch)?),
                Cow::Owned(vec) => {
                    let out = if is_prefix {
                        vec.strip_prefix(needle)
                    } else {
                        vec.strip_suffix(needle)
                    }
                    .ok_or(EvalReject::Mismatch)?;
                    Cow::Owned(out.to_vec())
                }
            };
            Ok(Scalar::Bytes(stripped))
        }
        MatchValue::Add(lhs, rhs) | MatchValue::Subtract(lhs, rhs) => {
            let Scalar::Number(left) = eval_value(lhs, ctx)? else {
                return Err(EvalReject::Undefined);
            };
            let Scalar::Number(right) = eval_value(rhs, ctx)? else {
                return Err(EvalReject::Undefined);
            };
            let out = if matches!(expr, MatchValue::Add(..)) {
                left.checked_add(right)
            } else {
                left.checked_sub(right)
            }
            .ok_or(EvalReject::Undefined)?;
            Ok(Scalar::Number(out))
        }
    }
}

/// Evaluate one `MatchProperty` on a bound slot.
fn eval_property<'a, Node, O>(
    slot: BoundSlot<Node>,
    prop: MatchProperty,
    ctx: &EvalCtx<'a, Node, O>,
) -> Result<Scalar<'a>, EvalReject>
where
    Node: Copy,
    O: OpLookup<Node>,
{
    let source = ctx.source;
    let file = ctx.file;
    let line_starts = ctx.line_starts;
    let facts = ctx.facts;
    match prop {
        MatchProperty::File => Ok(Scalar::Bytes(Cow::Borrowed(file.0.as_bytes()))),
        MatchProperty::Text => Ok(Scalar::Bytes(Cow::Borrowed(slice_bytes(
            source, slot.start, slot.end,
        )?))),
        MatchProperty::Op => {
            let BoundNode::Node(native) = slot.node else {
                return Err(EvalReject::Undefined);
            };
            let NodeOperator::Present { span: op_span, .. } = ctx.ops.node_operator(native) else {
                return Err(EvalReject::Undefined);
            };
            Ok(Scalar::Bytes(Cow::Borrowed(slice_bytes(
                source,
                u32::from(op_span.start),
                u32::from(op_span.end),
            )?)))
        }
        MatchProperty::FieldIndex => Ok(Scalar::Number(
            i64::try_from(slot.field_index.0).map_err(|_err| EvalReject::Undefined)?,
        )),
        MatchProperty::Start => Ok(Scalar::Number(i64::from(slot.start))),
        MatchProperty::End => Ok(Scalar::Number(i64::from(slot.end))),
        MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
            let pos = if prop == MatchProperty::EndLine {
                slot.end.saturating_sub(1).max(slot.start)
            } else {
                slot.start
            };
            let offset = usize::try_from(pos).map_err(|_err| EvalReject::Undefined)?;
            if offset > source.len() {
                return Err(EvalReject::Undefined);
            }
            let line = line_starts.partition_point(|&start| start <= offset);
            let value = if prop == MatchProperty::Column {
                let line_start = *line_starts
                    .get(line.checked_sub(1).ok_or(EvalReject::Undefined)?)
                    .ok_or(EvalReject::Undefined)?;
                offset - line_start + 1
            } else {
                line
            };
            Ok(Scalar::Number(
                i64::try_from(value).map_err(|_err| EvalReject::Undefined)?,
            ))
        }
        MatchProperty::Fact(property) => {
            let (_, _, value) = facts
                .iter()
                .find(|(seen_slot, seen_prop, _)| *seen_slot == slot.slot && *seen_prop == property)
                .ok_or(EvalReject::Undefined)?;
            match value {
                SyntaxValue::BindingState(state) => {
                    let name: NameText<'static> = (*state).into();
                    Ok(Scalar::Bytes(Cow::Borrowed(name.0.as_bytes())))
                }
                SyntaxValue::BindingAccess(access) => {
                    let name: NameText<'static> = (*access).into();
                    Ok(Scalar::Bytes(Cow::Borrowed(name.0.as_bytes())))
                }
                SyntaxValue::PatternStatus(status) => {
                    let name: NameText<'static> = (*status).into();
                    Ok(Scalar::Bytes(Cow::Borrowed(name.0.as_bytes())))
                }
                SyntaxValue::Absent | SyntaxValue::Items(_) => Err(EvalReject::Undefined),
                SyntaxValue::Number(num) => Ok(Scalar::Number(i64::from(*num))),
                SyntaxValue::FloatOrder { key, precision } => Ok(Scalar::Float(key, precision)),
                SyntaxValue::Expression(key) => Ok(Scalar::Expression(key)),
                SyntaxValue::Text(text) => Ok(Scalar::Bytes(Cow::Borrowed(text.as_bytes()))),
            }
        }
    }
}

/// Compute window aggregates (`Maximum`, `DistinctCount`, `SameSet`) for one grouped projection.
fn compute_windows<'c, Node>(
    clause: &'c CompiledClause,
    group: &[FactRow<Node>],
    source: &[u8],
) -> Vec<WindowResult<'c>>
where
    Node: Copy,
{
    let mut out = Vec::new();
    for cond in &clause.conditions {
        for operand in [&cond.condition.left, &cond.condition.right] {
            if let Some(value) = eval_window_expr(operand, group, source) {
                out.push((cond, value));
                break;
            }
        }
    }
    out
}

/// Evaluate one window aggregate expression if `expr` contains one.
fn eval_window_expr<Node>(
    expr: &MatchValue,
    group: &[FactRow<Node>],
    source: &[u8],
) -> Option<Result<i64, EvalReject>>
where
    Node: Copy,
{
    match expr {
        MatchValue::SameSet(lhs, rhs) => {
            let col = |slot: Count| -> Result<BTreeSet<&[u8]>, EvalReject> {
                group
                    .iter()
                    .map(|(bindings, _)| {
                        let item = find_slot(bindings, slot).ok_or(EvalReject::Undefined)?;
                        slice_bytes(source, item.start, item.end)
                    })
                    .collect()
            };
            Some(col(*lhs).and_then(|left| col(*rhs).map(|right| i64::from(left == right))))
        }
        MatchValue::DistinctCount(series) => Some(eval_series(series, group).and_then(|vals| {
            let distinct = vals.into_iter().collect::<BTreeSet<_>>().len();
            i64::try_from(distinct).map_err(|_err| EvalReject::Undefined)
        })),
        MatchValue::Maximum(series) => Some(
            eval_series(series, group)
                .and_then(|vals| vals.into_iter().max().ok_or(EvalReject::Undefined)),
        ),
        MatchValue::StripPrefix(inner, _) | MatchValue::StripSuffix(inner, _) => {
            eval_window_expr(inner, group, source)
        }
        MatchValue::BitLength(left, right)
        | MatchValue::Add(left, right)
        | MatchValue::Subtract(left, right) => {
            eval_window_expr(left, group, source).or_else(|| eval_window_expr(right, group, source))
        }
        MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::Number(_)
        | MatchValue::Read(..)
        | MatchValue::Between(..) => None,
    }
}

/// Evaluate a numeric `Series` over correlated rows.
fn eval_series<Node>(series: &Series, rows: &[FactRow<Node>]) -> Result<Vec<i64>, EvalReject>
where
    Node: Copy,
{
    match series {
        Series::Start(slot) => rows
            .iter()
            .map(|(bindings, _)| {
                find_slot(bindings, *slot)
                    .map(|item| i64::from(item.start))
                    .ok_or(EvalReject::Undefined)
            })
            .collect(),
        Series::Column(slot, prop) => rows
            .iter()
            .map(|(_, facts)| {
                let (_, _, SyntaxValue::Number(num)) = facts
                    .iter()
                    .find(|(seen_slot, seen_prop, _)| seen_slot == slot && seen_prop == prop)
                    .ok_or(EvalReject::Undefined)?
                else {
                    return Err(EvalReject::Undefined);
                };
                Ok(i64::from(*num))
            })
            .collect(),
        Series::Difference(lhs, rhs) => eval_series(lhs, rows)?
            .into_iter()
            .zip(eval_series(rhs, rows)?)
            .map(|(left, right)| left.checked_sub(right).ok_or(EvalReject::Undefined))
            .collect(),
        Series::PriorMax(values, keys) => {
            let mut output = eval_series(values, rows)?;
            let mut ordered: Vec<(i64, &mut i64)> = eval_series(keys, rows)?
                .into_iter()
                .zip(output.iter_mut())
                .collect();
            ordered.sort_by_key(|(key, _)| *key);
            let mut max_so_far: Option<i64> = None;
            for (_, val) in ordered {
                let current = *val;
                *val = max_so_far.unwrap_or(current);
                max_so_far = Some(current.max(*val));
            }
            Ok(output)
        }
    }
}

/// Render one `SyntaxItem` into its canonical string key.
fn render_item(property: SyntaxProperty, item: &SyntaxItem) -> Result<String, WalkError> {
    let name: NameText<'static> = match (property, &item.key) {
        (SyntaxProperty::PatternReference, SyntaxItemKey::PatternReference(val)) => (*val).into(),
        (SyntaxProperty::PatternIssue, SyntaxItemKey::PatternIssue(val)) => (*val).into(),
        (SyntaxProperty::PatternSequence, SyntaxItemKey::PatternSequence(val)) => (*val).into(),
        (SyntaxProperty::PatternClass, SyntaxItemKey::PatternClass(val)) => (*val).into(),
        (
            SyntaxProperty::PatternCharacter,
            SyntaxItemKey::PatternCharacter { escape, code_point },
        ) => {
            let notation = NameText::from(*escape);
            if let CharacterEscape::Octal(digits) = escape {
                return Ok(format!("{} {digits} U+{code_point:04X}", notation.0));
            }
            return Ok(format!("{} U+{code_point:04X}", notation.0));
        }
        (
            SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration,
            SyntaxItemKey::Text(text),
        ) => return Ok(text.to_string()),
        (_, _) => return Err(WalkError::Library),
    };
    Ok(name.0.to_owned())
}

/// Borrow `source[start..end]` safely.
fn slice_bytes(source: &[u8], start: u32, end: u32) -> Result<&[u8], EvalReject> {
    let lo = usize::try_from(start).map_err(|_err| EvalReject::Undefined)?;
    let hi = usize::try_from(end).map_err(|_err| EvalReject::Undefined)?;
    source.get(lo..hi).ok_or(EvalReject::Undefined)
}

/// Populate `line_starts` once on demand.
fn ensure_line_starts<'a>(source: &[u8], starts: &'a mut Vec<usize>) -> &'a [usize] {
    if starts.is_empty() {
        starts.push(0);
        for (idx, &byte) in source.iter().enumerate() {
            if byte == b'\n' {
                starts.push(idx + 1);
            }
        }
    }
    starts
}

/// Build per-rule directive suppression marks from raw comments.
fn index_comment_directives<'a>(
    directive: &regex::bytes::Regex,
    entry: &regex::bytes::Regex,
    source: &'a [u8],
    starts: &[usize],
    comments: &[RawComment],
) -> Result<FxHashMap<&'a [u8], DirectiveMarks>, WalkError> {
    let mut marks: FxHashMap<&'a [u8], DirectiveMarks> = FxHashMap::default();
    let mut line = 0_usize;
    let mut previous = 0_u32;

    for comment in comments {
        let start_u32 = u32::from(comment.span.start);
        let end_u32 = u32::from(comment.span.end);
        if start_u32 < previous
            || comment.body.start < comment.span.start
            || comment.body.end > comment.span.end
            || slice_bytes(source, start_u32, end_u32).is_err()
        {
            return Err(WalkError::Library);
        }
        previous = end_u32;
        let body = slice_bytes(
            source,
            u32::from(comment.body.start),
            u32::from(comment.body.end),
        )
        .map_err(|_err| WalkError::Library)?;
        let Some(captures) = directive.captures(body) else {
            continue;
        };
        let start_usize = usize::try_from(start_u32).map_err(|_err| WalkError::Library)?;
        while starts
            .get(line + 1)
            .is_some_and(|&next| next <= start_usize)
        {
            line += 1;
        }
        let first_line = line;
        let end_usize = usize::try_from(end_u32).map_err(|_err| WalkError::Library)?;
        while starts.get(line + 1).is_some_and(|&next| next <= end_usize) {
            line += 1;
        }
        let mut record = |name: &'a [u8]| -> Result<(), WalkError> {
            let entry_marks = marks.entry(name).or_default();
            if captures.name("same").is_some() {
                let _first = entry_marks.lines.insert(first_line);
                let _last = entry_marks.lines.insert(line);
            } else if captures.name("next").is_some() {
                let _next = entry_marks.lines.insert(line + 1);
            } else if captures.name("disable").is_some() {
                if entry_marks
                    .ranges
                    .last()
                    .is_none_or(|range| range.end != u32::MAX)
                {
                    entry_marks.ranges.push(end_u32..u32::MAX);
                }
            } else if captures.name("enable").is_some() {
                if let Some(range) = entry_marks.ranges.last_mut()
                    && range.end == u32::MAX
                {
                    range.end = start_u32;
                }
            } else {
                return Err(WalkError::Library);
            }
            Ok(())
        };
        if let Some(list) = captures.name("list")
            && !list.as_bytes().trim_ascii().is_empty()
        {
            for item in entry.captures_iter(list.as_bytes()) {
                let name = item.name("name").ok_or(WalkError::Library)?.as_bytes();
                if !name.is_empty() {
                    record(name)?;
                }
            }
        } else {
            record(&[])?;
        }
    }
    Ok(marks)
}

/// Apply pack-defined comment directives using RyoQL's named capture groups
/// (`same`, `next`, `disable`, `enable`, `list`, `name`) with zero hardcoded spellings.
fn apply_comment_directives(
    program: &DirectProgram,
    source: &[u8],
    starts: &[usize],
    comments: &[RawComment],
    governed: &mut [(DirectHit, usize)],
    published: &mut Vec<DirectHit>,
) -> Result<(), WalkError> {
    let CommentDirectiveGrammar::Active { directive, entry } = &program.comment_grammar else {
        for &(hit, _) in governed.iter() {
            published.push(hit);
        }
        return Ok(());
    };
    let marks = index_comment_directives(directive, entry, source, starts, comments)?;

    governed.sort_unstable_by_key(|(hit, _)| (hit.start, hit.end));
    let mut hit_line = 0_usize;
    for &(candidate, clause_idx) in governed.iter() {
        let pos = usize::try_from(candidate.start).map_err(|_err| WalkError::Library)?;
        while starts.get(hit_line + 1).is_some_and(|&next| next <= pos) {
            hit_line += 1;
        }
        let CompiledPolicy::Comments(rule_name) = &program
            .clauses
            .get(clause_idx)
            .ok_or(WalkError::Library)?
            .policy
        else {
            published.push(candidate);
            continue;
        };
        let suppressed = [&[][..], rule_name.as_bytes()].into_iter().any(|key| {
            marks.get(key).is_some_and(|entry_marks| {
                entry_marks.lines.contains(&hit_line)
                    || entry_marks
                        .ranges
                        .iter()
                        .any(|range| candidate.start < range.end && candidate.end > range.start)
            })
        });
        if !suppressed {
            published.push(candidate);
        }
    }
    Ok(())
}
