//! Stack-independent iterative `Drop` and `Clone` implementations for recursive RyoQL AST types.

use super::{
    CaptureName, EdgeKeySpec, ElementClass, NodeProperty, PatternAxis, PatternEdge, PatternHead,
    PatternPath, Quantifier, WrittenCompareBinding, WrittenComparePredicate, WrittenComparison,
    WrittenDistinctSpec, WrittenOptionalPredicate, WrittenPattern, WrittenSpatialFilter,
    WrittenValue,
};
use crate::query_tokens::types::WordText;
use ryo_relations::cells::types::Integer;
use std::mem;

/// Non-recursive metadata of one `PatternEdge` preserved across iterative cloning.
struct EdgeHeader {
    /// Navigation axis.
    axis: PatternAxis,
    /// Optional wrapper path.
    through: PatternPath,
    /// Quantifier seal.
    seal: Quantifier,
    /// Optional sibling key.
    key: EdgeKeySpec,
}

/// Deferred assembly frame for iterative `WrittenPattern::clone`.
struct PatternBuildFrame {
    /// Cloned capture binding name.
    bind: CaptureName,
    /// Cloned pattern head.
    head: PatternHead,
    /// Element class.
    class: ElementClass,
    /// Cloned spatial filter.
    spatial: WrittenSpatialFilter,
    /// Cloned node properties.
    properties: Vec<NodeProperty>,
    /// Cloned non-recursive edge headers for `edges`.
    edge_headers: Vec<EdgeHeader>,
    /// Cloned non-recursive edge headers for each alternative block in `edge_alternatives`.
    alt_headers: Vec<Vec<EdgeHeader>>,
}

/// Worklist step for iterative `WrittenPattern::clone`.
enum PatternCloneStep<'a> {
    /// Enter `WrittenPattern`, schedule children, and push its assembly frame.
    Enter(&'a WrittenPattern),
    /// Pop assembled child targets from `results` and construct the parent `WrittenPattern`.
    Finish(PatternBuildFrame),
}

/// Clone non-recursive headers of a single edge slice.
fn clone_edge_headers(edges: &[PatternEdge]) -> Vec<EdgeHeader> {
    edges
        .iter()
        .map(|edge| EdgeHeader {
            axis: edge.axis.clone(),
            through: edge.through.clone(),
            seal: edge.seal,
            key: edge.key.clone(),
        })
        .collect()
}

/// Clone non-recursive headers for every alternative edge block in `alts`.
fn clone_alt_headers(alts: &[Vec<PatternEdge>]) -> Vec<Vec<EdgeHeader>> {
    alts.iter().map(|alt| clone_edge_headers(alt)).collect()
}

/// Push all child targets of `pat` onto `work` in reverse order so they evaluate left-to-right.
fn push_pattern_children<'a>(pat: &'a WrittenPattern, work: &mut Vec<PatternCloneStep<'a>>) {
    work.extend(
        pat.edge_alternatives
            .iter()
            .rev()
            .flat_map(|alt| alt.iter().rev())
            .map(|edge| PatternCloneStep::Enter(&edge.target)),
    );
    work.extend(
        pat.edges
            .iter()
            .rev()
            .map(|edge| PatternCloneStep::Enter(&edge.target)),
    );
}

/// Reassemble one `PatternEdge` slice from its headers and drained target iterator.
fn rebuild_edges(
    headers: Vec<EdgeHeader>,
    targets: &mut impl Iterator<Item = WrittenPattern>,
) -> Vec<PatternEdge> {
    let mut out = Vec::with_capacity(headers.len());
    for header in headers {
        if let Some(target) = targets.next() {
            out.push(PatternEdge {
                axis: header.axis,
                through: header.through,
                seal: header.seal,
                key: header.key,
                target,
            });
        }
    }
    out
}

/// Reassemble `WrittenPattern` from `frame` and the tail of `results`.
fn finish_pattern_frame(
    frame: PatternBuildFrame,
    results: &mut Vec<WrittenPattern>,
) -> WrittenPattern {
    let alt_total: usize = frame.alt_headers.iter().map(Vec::len).sum();
    let total = frame.edge_headers.len() + alt_total;
    let start = results.len().saturating_sub(total);
    let mut drained = results.drain(start..);
    let edges = rebuild_edges(frame.edge_headers, &mut drained);
    let mut edge_alternatives = Vec::with_capacity(frame.alt_headers.len());
    for alt in frame.alt_headers {
        edge_alternatives.push(rebuild_edges(alt, &mut drained));
    }
    WrittenPattern {
        bind: frame.bind,
        head: frame.head,
        class: frame.class,
        spatial: frame.spatial,
        properties: frame.properties,
        edges,
        edge_alternatives,
    }
}

/// Clone non-recursive fields of a leaf `WrittenPattern` with no child edges.
fn clone_pattern_leaf(pat: &WrittenPattern) -> WrittenPattern {
    WrittenPattern {
        bind: pat.bind.clone(),
        head: pat.head.clone(),
        class: pat.class,
        spatial: pat.spatial.clone(),
        properties: Vec::from(pat.properties.as_slice()),
        edges: Vec::new(),
        edge_alternatives: Vec::new(),
    }
}

/// Capture non-recursive fields and edge headers of `pat` into a deferred assembly frame.
fn build_pattern_frame(pat: &WrittenPattern) -> PatternBuildFrame {
    PatternBuildFrame {
        bind: pat.bind.clone(),
        head: pat.head.clone(),
        class: pat.class,
        spatial: pat.spatial.clone(),
        properties: Vec::from(pat.properties.as_slice()),
        edge_headers: clone_edge_headers(&pat.edges),
        alt_headers: clone_alt_headers(&pat.edge_alternatives),
    }
}

impl Clone for WrittenPattern {
    fn clone(&self) -> Self {
        if self.edges.is_empty() && self.edge_alternatives.is_empty() {
            return clone_pattern_leaf(self);
        }
        let mut work = vec![PatternCloneStep::Enter(self)];
        let mut results: Vec<Self> = Vec::new();
        while let Some(step) = work.pop() {
            match step {
                PatternCloneStep::Enter(pat) => {
                    let frame = build_pattern_frame(pat);
                    work.push(PatternCloneStep::Finish(frame));
                    push_pattern_children(pat, &mut work);
                }
                PatternCloneStep::Finish(frame) => {
                    let built = finish_pattern_frame(frame, &mut results);
                    results.push(built);
                }
            }
        }
        results.pop().unwrap_or_else(|| clone_pattern_leaf(self))
    }
}

impl Drop for WrittenPattern {
    fn drop(&mut self) {
        if self.edges.is_empty() && self.edge_alternatives.is_empty() {
            return;
        }
        let mut stack: Vec<PatternEdge> = Vec::new();
        stack.append(&mut self.edges);
        stack.extend(self.edge_alternatives.drain(..).flatten());
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
            stack.extend(edge.target.edge_alternatives.drain(..).flatten());
        }
    }
}

/// Deferred assembly frame for iterative `WrittenValue::clone`.
enum ValueFinish {
    /// Reconstruct `WrittenValue::Tuple` from the last `usize` results.
    Tuple(usize),
    /// Reconstruct `WrittenValue::Call` from `WordText` and the last `usize` results.
    Call(WordText, usize),
    /// Reconstruct `WrittenValue::Add` from the last 2 results.
    Add,
    /// Reconstruct `WrittenValue::Subtract` from the last 2 results.
    Subtract,
}

/// Worklist step for iterative `WrittenValue::clone`.
enum ValueCloneStep<'a> {
    /// Inspect and clone a `WrittenValue`.
    Enter(&'a WrittenValue),
    /// Assemble a compound `WrittenValue` from cloned children.
    Finish(ValueFinish),
}

/// Result of attempting to clone a `WrittenValue` directly as a leaf without entering the worklist.
enum LeafWrittenValue {
    /// Non-recursive leaf cloned directly.
    Leaf(WrittenValue),
    /// Compound variant requiring iterative worklist traversal.
    Compound,
}

/// Clone a leaf (non-recursive) `WrittenValue` directly.
fn clone_leaf_value(val: &WrittenValue) -> LeafWrittenValue {
    match val {
        WrittenValue::Path(query) => LeafWrittenValue::Leaf(WrittenValue::Path(query.clone())),
        WrittenValue::Bytes(word) => LeafWrittenValue::Leaf(WrittenValue::Bytes(word.clone())),
        WrittenValue::ByteSet(set) => LeafWrittenValue::Leaf(WrittenValue::ByteSet(set.clone())),
        WrittenValue::NumberSet(set) => {
            LeafWrittenValue::Leaf(WrittenValue::NumberSet(set.clone()))
        }
        WrittenValue::Param(word) => LeafWrittenValue::Leaf(WrittenValue::Param(word.clone())),
        WrittenValue::TupleSet(set) => LeafWrittenValue::Leaf(WrittenValue::TupleSet(set.clone())),
        WrittenValue::Number(num) => LeafWrittenValue::Leaf(WrittenValue::Number(*num)),
        WrittenValue::Property(slot, prop) => {
            LeafWrittenValue::Leaf(WrittenValue::Property(slot.clone(), prop.clone()))
        }
        WrittenValue::Tuple(_)
        | WrittenValue::Call(..)
        | WrittenValue::Add(..)
        | WrittenValue::Subtract(..) => LeafWrittenValue::Compound,
    }
}

/// Pop children from `results` to assemble one compound `WrittenValue`.
fn finish_value_frame(frame: ValueFinish, results: &mut Vec<WrittenValue>) -> WrittenValue {
    match frame {
        ValueFinish::Tuple(len) => {
            let start = results.len().saturating_sub(len);
            WrittenValue::Tuple(results.drain(start..).collect())
        }
        ValueFinish::Call(name, len) => {
            let start = results.len().saturating_sub(len);
            WrittenValue::Call(name, results.drain(start..).collect())
        }
        ValueFinish::Add => {
            let rhs = results
                .pop()
                .unwrap_or(WrittenValue::Number(Integer::from(0_i64)));
            let lhs = results
                .pop()
                .unwrap_or(WrittenValue::Number(Integer::from(0_i64)));
            WrittenValue::Add(Box::new(lhs), Box::new(rhs))
        }
        ValueFinish::Subtract => {
            let rhs = results
                .pop()
                .unwrap_or(WrittenValue::Number(Integer::from(0_i64)));
            let lhs = results
                .pop()
                .unwrap_or(WrittenValue::Number(Integer::from(0_i64)));
            WrittenValue::Subtract(Box::new(lhs), Box::new(rhs))
        }
    }
}

/// Schedule child clone steps for a compound `WrittenValue`.
fn schedule_compound_value<'a>(val: &'a WrittenValue, work: &mut Vec<ValueCloneStep<'a>>) {
    match val {
        WrittenValue::Tuple(items) => {
            work.push(ValueCloneStep::Finish(ValueFinish::Tuple(items.len())));
            work.extend(items.iter().rev().map(ValueCloneStep::Enter));
        }
        WrittenValue::Call(name, args) => {
            work.push(ValueCloneStep::Finish(ValueFinish::Call(
                name.clone(),
                args.len(),
            )));
            work.extend(args.iter().rev().map(ValueCloneStep::Enter));
        }
        WrittenValue::Add(lhs, rhs) => {
            work.push(ValueCloneStep::Finish(ValueFinish::Add));
            work.push(ValueCloneStep::Enter(rhs));
            work.push(ValueCloneStep::Enter(lhs));
        }
        WrittenValue::Subtract(lhs, rhs) => {
            work.push(ValueCloneStep::Finish(ValueFinish::Subtract));
            work.push(ValueCloneStep::Enter(rhs));
            work.push(ValueCloneStep::Enter(lhs));
        }
        WrittenValue::Path(_)
        | WrittenValue::Bytes(_)
        | WrittenValue::ByteSet(_)
        | WrittenValue::NumberSet(_)
        | WrittenValue::Param(_)
        | WrittenValue::TupleSet(_)
        | WrittenValue::Number(_)
        | WrittenValue::Property(..) => {}
    }
}

impl Clone for WrittenValue {
    fn clone(&self) -> Self {
        if let LeafWrittenValue::Leaf(leaf) = clone_leaf_value(self) {
            return leaf;
        }
        let mut work = vec![ValueCloneStep::Enter(self)];
        let mut results: Vec<Self> = Vec::new();
        while let Some(step) = work.pop() {
            match step {
                ValueCloneStep::Enter(val) => match clone_leaf_value(val) {
                    LeafWrittenValue::Leaf(leaf) => results.push(leaf),
                    LeafWrittenValue::Compound => schedule_compound_value(val, &mut work),
                },
                ValueCloneStep::Finish(frame) => {
                    let built = finish_value_frame(frame, &mut results);
                    results.push(built);
                }
            }
        }
        results.pop().unwrap_or(Self::Number(Integer::from(0_i64)))
    }
}

/// Push child `WrittenValue` nodes from `val` onto `stack`, neutralizing `val` into a leaf.
fn drain_value_children(val: &mut WrittenValue, stack: &mut Vec<WrittenValue>) {
    match val {
        WrittenValue::Tuple(items) | WrittenValue::Call(_, items) => {
            stack.append(items);
        }
        WrittenValue::Add(lhs, rhs) | WrittenValue::Subtract(lhs, rhs) => {
            stack.push(mem::replace(
                &mut **lhs,
                WrittenValue::Number(Integer::from(0_i64)),
            ));
            stack.push(mem::replace(
                &mut **rhs,
                WrittenValue::Number(Integer::from(0_i64)),
            ));
        }
        WrittenValue::Path(_)
        | WrittenValue::Bytes(_)
        | WrittenValue::ByteSet(_)
        | WrittenValue::NumberSet(_)
        | WrittenValue::Param(_)
        | WrittenValue::TupleSet(_)
        | WrittenValue::Number(_)
        | WrittenValue::Property(..) => {}
    }
}

impl Drop for WrittenValue {
    fn drop(&mut self) {
        if !matches!(
            self,
            Self::Tuple(_) | Self::Call(..) | Self::Add(..) | Self::Subtract(..)
        ) {
            return;
        }
        let mut stack: Vec<Self> = Vec::new();
        drain_value_children(self, &mut stack);
        while let Some(mut cur) = stack.pop() {
            drain_value_children(&mut cur, &mut stack);
        }
    }
}

/// Deferred assembly frame for iterative `WrittenComparePredicate::clone`.
enum PredFinish {
    /// Assemble `And(lhs, rhs)` from the last 2 results.
    And,
    /// Assemble `Or(lhs, rhs)` from the last 2 results.
    Or,
    /// Assemble `NotExists` with an explicit child predicate.
    NotExists(WrittenCompareBinding),
    /// Assemble `Exists` with an explicit child predicate.
    Exists(WrittenCompareBinding),
    /// Assemble `Count` with an explicit child predicate.
    Count {
        /// Cloned binding.
        binding: WrittenCompareBinding,
        /// Cloned distinct spec.
        distinct: WrittenDistinctSpec,
        /// Cloned operator.
        operator: WordText,
        /// Cloned right-hand value.
        rhs: WrittenValue,
    },
}

/// Worklist step for iterative `WrittenComparePredicate::clone`.
enum PredCloneStep<'a> {
    /// Inspect and clone a `WrittenComparePredicate`.
    Enter(&'a WrittenComparePredicate),
    /// Assemble a compound `WrittenComparePredicate` from cloned children.
    Finish(PredFinish),
}

/// Construct a zero-allocation leaf sentinel predicate used when dismantling compound predicates in `Drop`.
fn empty_compare_pred() -> WrittenComparePredicate {
    WrittenComparePredicate::Compare(WrittenComparison {
        left: WrittenValue::Number(Integer::from(0_i64)),
        operator: WordText::from(""),
        right: WrittenValue::Number(Integer::from(0_i64)),
    })
}

/// Result of attempting to clone a `WrittenComparePredicate` directly as a leaf.
enum LeafComparePred {
    /// Non-recursive leaf cloned directly.
    Leaf(WrittenComparePredicate),
    /// Compound predicate requiring iterative worklist traversal.
    Compound,
}

/// Clone a non-recursive `WrittenComparePredicate` directly if it has no child predicates.
fn clone_leaf_pred(pred: &WrittenComparePredicate) -> LeafComparePred {
    match pred {
        WrittenComparePredicate::Compare(cmp) => {
            LeafComparePred::Leaf(WrittenComparePredicate::Compare(cmp.clone()))
        }
        WrittenComparePredicate::Cyclic {
            edge_relation,
            src_column,
            dst_column,
            from_expr,
            to_expr,
        } => LeafComparePred::Leaf(WrittenComparePredicate::Cyclic {
            edge_relation: edge_relation.clone(),
            src_column: src_column.clone(),
            dst_column: dst_column.clone(),
            from_expr: from_expr.clone(),
            to_expr: to_expr.clone(),
        }),
        WrittenComparePredicate::NotExists {
            binding,
            predicate: WrittenOptionalPredicate::Unconditional,
        } => LeafComparePred::Leaf(WrittenComparePredicate::NotExists {
            binding: binding.clone(),
            predicate: WrittenOptionalPredicate::Unconditional,
        }),
        WrittenComparePredicate::Exists {
            binding,
            predicate: WrittenOptionalPredicate::Unconditional,
        } => LeafComparePred::Leaf(WrittenComparePredicate::Exists {
            binding: binding.clone(),
            predicate: WrittenOptionalPredicate::Unconditional,
        }),
        WrittenComparePredicate::Count {
            binding,
            distinct,
            predicate: WrittenOptionalPredicate::Unconditional,
            operator,
            rhs,
        } => LeafComparePred::Leaf(WrittenComparePredicate::Count {
            binding: binding.clone(),
            distinct: distinct.clone(),
            predicate: WrittenOptionalPredicate::Unconditional,
            operator: operator.clone(),
            rhs: rhs.clone(),
        }),
        WrittenComparePredicate::And(..)
        | WrittenComparePredicate::Or(..)
        | WrittenComparePredicate::NotExists { .. }
        | WrittenComparePredicate::Exists { .. }
        | WrittenComparePredicate::Count { .. } => LeafComparePred::Compound,
    }
}

/// Assemble one compound `WrittenComparePredicate` from `frame` and `results`.
fn finish_pred_frame(
    frame: PredFinish,
    results: &mut Vec<WrittenComparePredicate>,
) -> WrittenComparePredicate {
    match frame {
        PredFinish::And => {
            let rhs = results.pop().unwrap_or_else(empty_compare_pred);
            let lhs = results.pop().unwrap_or_else(empty_compare_pred);
            WrittenComparePredicate::And(Box::new(lhs), Box::new(rhs))
        }
        PredFinish::Or => {
            let rhs = results.pop().unwrap_or_else(empty_compare_pred);
            let lhs = results.pop().unwrap_or_else(empty_compare_pred);
            WrittenComparePredicate::Or(Box::new(lhs), Box::new(rhs))
        }
        PredFinish::NotExists(binding) => {
            let child = results.pop().unwrap_or_else(empty_compare_pred);
            WrittenComparePredicate::NotExists {
                binding,
                predicate: WrittenOptionalPredicate::Predicate(Box::new(child)),
            }
        }
        PredFinish::Exists(binding) => {
            let child = results.pop().unwrap_or_else(empty_compare_pred);
            WrittenComparePredicate::Exists {
                binding,
                predicate: WrittenOptionalPredicate::Predicate(Box::new(child)),
            }
        }
        PredFinish::Count {
            binding,
            distinct,
            operator,
            rhs,
        } => {
            let child = results.pop().unwrap_or_else(empty_compare_pred);
            WrittenComparePredicate::Count {
                binding,
                distinct,
                predicate: WrittenOptionalPredicate::Predicate(Box::new(child)),
                operator,
                rhs,
            }
        }
    }
}

/// Schedule child clone steps for a compound `WrittenComparePredicate`.
fn schedule_compound_pred<'a>(
    pred: &'a WrittenComparePredicate,
    work: &mut Vec<PredCloneStep<'a>>,
) {
    match pred {
        WrittenComparePredicate::And(lhs, rhs) => {
            work.push(PredCloneStep::Finish(PredFinish::And));
            work.push(PredCloneStep::Enter(rhs));
            work.push(PredCloneStep::Enter(lhs));
        }
        WrittenComparePredicate::Or(lhs, rhs) => {
            work.push(PredCloneStep::Finish(PredFinish::Or));
            work.push(PredCloneStep::Enter(rhs));
            work.push(PredCloneStep::Enter(lhs));
        }
        WrittenComparePredicate::NotExists {
            binding,
            predicate: WrittenOptionalPredicate::Predicate(inner),
        } => {
            work.push(PredCloneStep::Finish(PredFinish::NotExists(
                binding.clone(),
            )));
            work.push(PredCloneStep::Enter(inner));
        }
        WrittenComparePredicate::Exists {
            binding,
            predicate: WrittenOptionalPredicate::Predicate(inner),
        } => {
            work.push(PredCloneStep::Finish(PredFinish::Exists(binding.clone())));
            work.push(PredCloneStep::Enter(inner));
        }
        WrittenComparePredicate::Count {
            binding,
            distinct,
            predicate: WrittenOptionalPredicate::Predicate(inner),
            operator,
            rhs,
        } => {
            work.push(PredCloneStep::Finish(PredFinish::Count {
                binding: binding.clone(),
                distinct: distinct.clone(),
                operator: operator.clone(),
                rhs: rhs.clone(),
            }));
            work.push(PredCloneStep::Enter(inner));
        }
        WrittenComparePredicate::Compare(_)
        | WrittenComparePredicate::Cyclic { .. }
        | WrittenComparePredicate::NotExists {
            predicate: WrittenOptionalPredicate::Unconditional,
            ..
        }
        | WrittenComparePredicate::Exists {
            predicate: WrittenOptionalPredicate::Unconditional,
            ..
        }
        | WrittenComparePredicate::Count {
            predicate: WrittenOptionalPredicate::Unconditional,
            ..
        } => {}
    }
}

impl Clone for WrittenComparePredicate {
    fn clone(&self) -> Self {
        if let LeafComparePred::Leaf(leaf) = clone_leaf_pred(self) {
            return leaf;
        }
        let mut work = vec![PredCloneStep::Enter(self)];
        let mut results: Vec<Self> = Vec::new();
        while let Some(step) = work.pop() {
            match step {
                PredCloneStep::Enter(pred) => match clone_leaf_pred(pred) {
                    LeafComparePred::Leaf(leaf) => results.push(leaf),
                    LeafComparePred::Compound => schedule_compound_pred(pred, &mut work),
                },
                PredCloneStep::Finish(frame) => {
                    let built = finish_pred_frame(frame, &mut results);
                    results.push(built);
                }
            }
        }
        results.pop().unwrap_or_else(empty_compare_pred)
    }
}

/// Push child predicates from `pred` onto `stack`, neutralizing `pred` into a leaf.
fn drain_pred_children(
    pred: &mut WrittenComparePredicate,
    stack: &mut Vec<WrittenComparePredicate>,
) {
    match pred {
        WrittenComparePredicate::And(lhs, rhs) | WrittenComparePredicate::Or(lhs, rhs) => {
            stack.push(mem::replace(&mut **lhs, empty_compare_pred()));
            stack.push(mem::replace(&mut **rhs, empty_compare_pred()));
        }
        WrittenComparePredicate::NotExists { predicate, .. }
        | WrittenComparePredicate::Exists { predicate, .. }
        | WrittenComparePredicate::Count { predicate, .. } => {
            if let WrittenOptionalPredicate::Predicate(inner) =
                mem::replace(predicate, WrittenOptionalPredicate::Unconditional)
            {
                stack.push(*inner);
            }
        }
        WrittenComparePredicate::Compare(_) | WrittenComparePredicate::Cyclic { .. } => {}
    }
}

impl Drop for WrittenComparePredicate {
    fn drop(&mut self) {
        if matches!(
            self,
            Self::Compare(_)
                | Self::Cyclic { .. }
                | Self::NotExists {
                    predicate: WrittenOptionalPredicate::Unconditional,
                    ..
                }
                | Self::Exists {
                    predicate: WrittenOptionalPredicate::Unconditional,
                    ..
                }
                | Self::Count {
                    predicate: WrittenOptionalPredicate::Unconditional,
                    ..
                }
        ) {
            return;
        }
        let mut stack: Vec<Self> = Vec::new();
        drain_pred_children(self, &mut stack);
        while let Some(mut cur) = stack.pop() {
            drain_pred_children(&mut cur, &mut stack);
        }
    }
}
