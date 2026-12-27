//! Stack-independent iterative `Drop` and typed-zipper `Clone` implementations for recursive RyoQL AST types.

use super::{
    EdgeKeySpec, PatternAxis, PatternEdge, PatternPath, Quantifier, WrittenCompareBinding,
    WrittenComparePredicate, WrittenComparison, WrittenDistinctSpec, WrittenOptionalPredicate,
    WrittenPattern, WrittenValue,
};
use crate::query_tokens::types::WordText;
use ryo_relations::cells::types::Integer;
use std::{mem, slice};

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

/// Clone non-recursive metadata of one `PatternEdge`.
fn clone_edge_header(edge: &PatternEdge) -> EdgeHeader {
    EdgeHeader {
        axis: edge.axis.clone(),
        through: edge.through.clone(),
        seal: edge.seal,
        key: edge.key.clone(),
    }
}

/// Clone non-recursive fields of `pat`, pre-sizing its edge vectors for iterative population.
fn clone_pattern_shell(pat: &WrittenPattern) -> WrittenPattern {
    WrittenPattern {
        bind: pat.bind.clone(),
        head: pat.head.clone(),
        class: pat.class,
        spatial: pat.spatial.clone(),
        properties: Vec::from(pat.properties.as_slice()),
        edges: Vec::with_capacity(pat.edges.len()),
        edge_alternatives: Vec::with_capacity(pat.edge_alternatives.len()),
    }
}

/// Active destination slot on a parent `WrittenPattern` waiting for its cloned child target.
enum PatternEdgeSlot<'a> {
    /// Child target completes one edge in `node.edges`.
    Main {
        /// Header for the active child edge.
        header: EdgeHeader,
        /// Remaining unvisited edges in `edges`.
        rest_edges: slice::Iter<'a, PatternEdge>,
        /// Remaining unvisited alternative blocks in `edge_alternatives`.
        rest_alts: slice::Iter<'a, Vec<PatternEdge>>,
    },
    /// Child target completes one edge in `cur_alt`.
    Alt {
        /// Header for the active child edge.
        header: EdgeHeader,
        /// Cloned edges accumulated in the active alternative block.
        cur_alt: Vec<PatternEdge>,
        /// Remaining unvisited edges in the active alternative block.
        rest_cur_alt: slice::Iter<'a, PatternEdge>,
        /// Remaining unvisited alternative blocks in `edge_alternatives`.
        rest_alts: slice::Iter<'a, Vec<PatternEdge>>,
    },
}

/// Typed zipper parent frame for iterative `WrittenPattern::clone`.
struct PatternParentFrame<'a> {
    /// Partially assembled parent `WrittenPattern`.
    node: WrittenPattern,
    /// Exact edge slot awaiting the active child target.
    slot: PatternEdgeSlot<'a>,
}

/// Next step while advancing a `WrittenPattern` through its direct and alternative edges.
enum PatternAdvance<'a> {
    /// Descend into `target` after pushing `parent` onto the zipper stack.
    Descend {
        /// Suspended parent waiting for `target`'s clone.
        parent: PatternParentFrame<'a>,
        /// Child pattern to clone next.
        target: &'a WrittenPattern,
    },
    /// All edges of `node` are cloned and attached.
    Done(WrittenPattern),
}

/// Whether `advance_pattern_alts` is resuming an in-progress alternative block or starting fresh.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AltResume {
    /// Start at the next alternative block in `rest_alts`.
    NextBlock,
    /// Continue iterating edges inside `cur_alt` before moving to `rest_alts`.
    CurrentBlock,
}

/// Advance through remaining alternative blocks starting at `rest_cur_alt` and `rest_alts`.
fn advance_pattern_alts<'a>(
    mut node: WrittenPattern,
    cur_alt: Vec<PatternEdge>,
    mut rest_cur_alt: slice::Iter<'a, PatternEdge>,
    mut rest_alts: slice::Iter<'a, Vec<PatternEdge>>,
    resume: AltResume,
) -> PatternAdvance<'a> {
    if resume == AltResume::CurrentBlock {
        if let Some(edge) = rest_cur_alt.next() {
            return PatternAdvance::Descend {
                parent: PatternParentFrame {
                    node,
                    slot: PatternEdgeSlot::Alt {
                        header: clone_edge_header(edge),
                        cur_alt,
                        rest_cur_alt,
                        rest_alts,
                    },
                },
                target: &edge.target,
            };
        }
        node.edge_alternatives.push(cur_alt);
    }
    let mut empty_blocks = 0_usize;
    let mut next_block = None;
    for alt in &mut rest_alts {
        if let Some((first, tail)) = alt.split_first() {
            next_block = Some((first, tail, alt.len()));
            break;
        }
        empty_blocks = empty_blocks.saturating_add(1);
    }
    if empty_blocks > 0 {
        node.edge_alternatives
            .resize_with(node.edge_alternatives.len() + empty_blocks, Vec::new);
    }
    if let Some((edge, tail, alt_len)) = next_block {
        return PatternAdvance::Descend {
            parent: PatternParentFrame {
                node,
                slot: PatternEdgeSlot::Alt {
                    header: clone_edge_header(edge),
                    cur_alt: Vec::with_capacity(alt_len),
                    rest_cur_alt: tail.iter(),
                    rest_alts,
                },
            },
            target: &edge.target,
        };
    }
    PatternAdvance::Done(node)
}

/// Advance a `WrittenPattern` through its remaining main edges and alternative blocks.
fn advance_pattern_main<'a>(
    node: WrittenPattern,
    mut rest_edges: slice::Iter<'a, PatternEdge>,
    rest_alts: slice::Iter<'a, Vec<PatternEdge>>,
) -> PatternAdvance<'a> {
    if let Some(edge) = rest_edges.next() {
        return PatternAdvance::Descend {
            parent: PatternParentFrame {
                node,
                slot: PatternEdgeSlot::Main {
                    header: clone_edge_header(edge),
                    rest_edges,
                    rest_alts,
                },
            },
            target: &edge.target,
        };
    }
    advance_pattern_alts(node, Vec::new(), [].iter(), rest_alts, AltResume::NextBlock)
}

/// Attach a completed child `target` into `parent` and advance `parent` to its next child or completion.
fn attach_pattern_child(
    mut parent: PatternParentFrame<'_>,
    target: WrittenPattern,
) -> PatternAdvance<'_> {
    match parent.slot {
        PatternEdgeSlot::Main {
            header,
            rest_edges,
            rest_alts,
        } => {
            parent.node.edges.push(PatternEdge {
                axis: header.axis,
                through: header.through,
                seal: header.seal,
                key: header.key,
                target,
            });
            advance_pattern_main(parent.node, rest_edges, rest_alts)
        }
        PatternEdgeSlot::Alt {
            header,
            mut cur_alt,
            rest_cur_alt,
            rest_alts,
        } => {
            cur_alt.push(PatternEdge {
                axis: header.axis,
                through: header.through,
                seal: header.seal,
                key: header.key,
                target,
            });
            advance_pattern_alts(
                parent.node,
                cur_alt,
                rest_cur_alt,
                rest_alts,
                AltResume::CurrentBlock,
            )
        }
    }
}

impl Clone for WrittenPattern {
    fn clone(&self) -> Self {
        if self.edges.is_empty() && self.edge_alternatives.is_empty() {
            return clone_pattern_shell(self);
        }
        let mut stack: Vec<PatternParentFrame<'_>> = Vec::new();
        let mut step = advance_pattern_main(
            clone_pattern_shell(self),
            self.edges.iter(),
            self.edge_alternatives.iter(),
        );
        loop {
            match step {
                PatternAdvance::Descend { parent, target } => {
                    stack.push(parent);
                    step = advance_pattern_main(
                        clone_pattern_shell(target),
                        target.edges.iter(),
                        target.edge_alternatives.iter(),
                    );
                }
                PatternAdvance::Done(built) => {
                    let Some(parent) = stack.pop() else {
                        return built;
                    };
                    step = attach_pattern_child(parent, built);
                }
            }
        }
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

/// Binary arithmetic operator kind for `WrittenValue`.
#[derive(Clone, Copy)]
enum BinaryValueOp {
    /// `WrittenValue::Add`.
    Add,
    /// `WrittenValue::Subtract`.
    Subtract,
}

/// Typed zipper parent frame for iterative `WrittenValue::clone`.
enum ValueParentFrame<'a> {
    /// Cloning elements of `WrittenValue::Tuple`.
    Tuple {
        /// Already-cloned leading elements.
        out: Vec<WrittenValue>,
        /// Remaining elements after the active child.
        rest: slice::Iter<'a, WrittenValue>,
    },
    /// Cloning arguments of `WrittenValue::Call`.
    Call {
        /// Cloned function name.
        name: WordText,
        /// Already-cloned leading arguments.
        out: Vec<WrittenValue>,
        /// Remaining arguments after the active child.
        rest: slice::Iter<'a, WrittenValue>,
    },
    /// Cloning the left operand of a binary arithmetic `WrittenValue`.
    BinaryLhs {
        /// Binary arithmetic operator.
        op: BinaryValueOp,
        /// Right operand awaiting cloning after `lhs`.
        rhs: &'a WrittenValue,
    },
    /// Cloning the right operand of a binary arithmetic `WrittenValue`.
    BinaryRhs {
        /// Binary arithmetic operator.
        op: BinaryValueOp,
        /// Already-cloned left operand.
        lhs: Box<WrittenValue>,
    },
}

/// Outcome of entering one `WrittenValue` node in the typed zipper.
enum ValueEnter<'a> {
    /// Leaf or empty collection cloned directly.
    Done(WrittenValue),
    /// Descend into `child` after pushing `parent` onto the zipper stack.
    Descend {
        /// Suspended parent frame awaiting `child`'s clone.
        parent: ValueParentFrame<'a>,
        /// Child value to clone next.
        child: &'a WrittenValue,
    },
}

/// Enter `val`, cloning leaves directly or returning the first child descent frame.
fn enter_written_value(val: &WrittenValue) -> ValueEnter<'_> {
    match val {
        WrittenValue::Path(query) => ValueEnter::Done(WrittenValue::Path(query.clone())),
        WrittenValue::Bytes(word) => ValueEnter::Done(WrittenValue::Bytes(word.clone())),
        WrittenValue::ByteSet(set) => ValueEnter::Done(WrittenValue::ByteSet(set.clone())),
        WrittenValue::NumberSet(set) => ValueEnter::Done(WrittenValue::NumberSet(set.clone())),
        WrittenValue::Param(word) => ValueEnter::Done(WrittenValue::Param(word.clone())),
        WrittenValue::TupleSet(set) => ValueEnter::Done(WrittenValue::TupleSet(set.clone())),
        WrittenValue::Number(num) => ValueEnter::Done(WrittenValue::Number(*num)),
        WrittenValue::Property(slot, prop) => {
            ValueEnter::Done(WrittenValue::Property(slot.clone(), prop.clone()))
        }
        WrittenValue::Tuple(items) => {
            let mut rest = items.iter();
            match rest.next() {
                Some(first) => ValueEnter::Descend {
                    parent: ValueParentFrame::Tuple {
                        out: Vec::with_capacity(items.len()),
                        rest,
                    },
                    child: first,
                },
                None => ValueEnter::Done(WrittenValue::Tuple(Vec::new())),
            }
        }
        WrittenValue::Call(name, args) => {
            let mut rest = args.iter();
            match rest.next() {
                Some(first) => ValueEnter::Descend {
                    parent: ValueParentFrame::Call {
                        name: name.clone(),
                        out: Vec::with_capacity(args.len()),
                        rest,
                    },
                    child: first,
                },
                None => ValueEnter::Done(WrittenValue::Call(name.clone(), Vec::new())),
            }
        }
        WrittenValue::Add(lhs, rhs) => ValueEnter::Descend {
            parent: ValueParentFrame::BinaryLhs {
                op: BinaryValueOp::Add,
                rhs,
            },
            child: lhs,
        },
        WrittenValue::Subtract(lhs, rhs) => ValueEnter::Descend {
            parent: ValueParentFrame::BinaryLhs {
                op: BinaryValueOp::Subtract,
                rhs,
            },
            child: lhs,
        },
    }
}

/// Attach a completed child `built` into `parent` and either descend into the next sibling or finish.
fn attach_written_value(parent: ValueParentFrame<'_>, built: WrittenValue) -> ValueEnter<'_> {
    match parent {
        ValueParentFrame::Tuple { mut out, mut rest } => {
            out.push(built);
            match rest.next() {
                Some(next) => ValueEnter::Descend {
                    parent: ValueParentFrame::Tuple { out, rest },
                    child: next,
                },
                None => ValueEnter::Done(WrittenValue::Tuple(out)),
            }
        }
        ValueParentFrame::Call {
            name,
            mut out,
            mut rest,
        } => {
            out.push(built);
            match rest.next() {
                Some(next) => ValueEnter::Descend {
                    parent: ValueParentFrame::Call { name, out, rest },
                    child: next,
                },
                None => ValueEnter::Done(WrittenValue::Call(name, out)),
            }
        }
        ValueParentFrame::BinaryLhs { op, rhs } => ValueEnter::Descend {
            parent: ValueParentFrame::BinaryRhs {
                op,
                lhs: Box::new(built),
            },
            child: rhs,
        },
        ValueParentFrame::BinaryRhs { op, lhs } => ValueEnter::Done(match op {
            BinaryValueOp::Add => WrittenValue::Add(lhs, Box::new(built)),
            BinaryValueOp::Subtract => WrittenValue::Subtract(lhs, Box::new(built)),
        }),
    }
}

impl Clone for WrittenValue {
    fn clone(&self) -> Self {
        let mut stack: Vec<ValueParentFrame<'_>> = Vec::new();
        let mut step = enter_written_value(self);
        loop {
            match step {
                ValueEnter::Descend { parent, child } => {
                    stack.push(parent);
                    step = enter_written_value(child);
                }
                ValueEnter::Done(built) => {
                    let Some(parent) = stack.pop() else {
                        return built;
                    };
                    step = attach_written_value(parent, built);
                }
            }
        }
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

/// Binary logical connective for `WrittenComparePredicate`.
#[derive(Clone, Copy)]
enum BinaryPredOp {
    /// `WrittenComparePredicate::And`.
    And,
    /// `WrittenComparePredicate::Or`.
    Or,
}

/// Boxed non-recursive header of `WrittenComparePredicate::Count` keeping `PredParentFrame` compact.
struct CountPredHeader {
    /// Cloned binding.
    binding: WrittenCompareBinding,
    /// Cloned distinct spec.
    distinct: WrittenDistinctSpec,
    /// Cloned operator.
    operator: WordText,
    /// Cloned right-hand value.
    rhs: WrittenValue,
}

/// Typed zipper parent frame for iterative `WrittenComparePredicate::clone`.
enum PredParentFrame<'a> {
    /// Cloning the left operand of `And` / `Or`.
    BinaryLhs {
        /// Logical connective.
        op: BinaryPredOp,
        /// Right operand awaiting cloning.
        rhs: &'a WrittenComparePredicate,
    },
    /// Cloning the right operand of `And` / `Or`.
    BinaryRhs {
        /// Logical connective.
        op: BinaryPredOp,
        /// Already-cloned left operand.
        lhs: Box<WrittenComparePredicate>,
    },
    /// Cloning the child predicate of `NotExists`.
    NotExists(WrittenCompareBinding),
    /// Cloning the child predicate of `Exists`.
    Exists(WrittenCompareBinding),
    /// Cloning the child predicate of `Count`.
    Count(Box<CountPredHeader>),
}

/// Outcome of entering one `WrittenComparePredicate` node in the typed zipper.
enum PredEnter<'a> {
    /// Leaf predicate cloned directly.
    Done(WrittenComparePredicate),
    /// Descend into `child` after pushing `parent` onto the zipper stack.
    Descend {
        /// Suspended parent frame awaiting `child`'s clone.
        parent: PredParentFrame<'a>,
        /// Child predicate to clone next.
        child: &'a WrittenComparePredicate,
    },
}

/// Construct a zero-allocation leaf sentinel predicate used only when dismantling predicates in `Drop`.
fn empty_compare_pred() -> WrittenComparePredicate {
    WrittenComparePredicate::Compare(WrittenComparison {
        left: WrittenValue::Number(Integer::from(0_i64)),
        operator: WordText::from(""),
        right: WrittenValue::Number(Integer::from(0_i64)),
    })
}

/// Enter `pred`, cloning leaves directly or returning the first child descent frame.
fn enter_compare_pred(pred: &WrittenComparePredicate) -> PredEnter<'_> {
    match pred {
        WrittenComparePredicate::Compare(cmp) => {
            PredEnter::Done(WrittenComparePredicate::Compare(cmp.clone()))
        }
        WrittenComparePredicate::Cyclic {
            edge_relation,
            src_column,
            dst_column,
            from_expr,
            to_expr,
        } => PredEnter::Done(WrittenComparePredicate::Cyclic {
            edge_relation: edge_relation.clone(),
            src_column: src_column.clone(),
            dst_column: dst_column.clone(),
            from_expr: from_expr.clone(),
            to_expr: to_expr.clone(),
        }),
        WrittenComparePredicate::NotExists {
            binding,
            predicate: WrittenOptionalPredicate::Unconditional,
        } => PredEnter::Done(WrittenComparePredicate::NotExists {
            binding: binding.clone(),
            predicate: WrittenOptionalPredicate::Unconditional,
        }),
        WrittenComparePredicate::Exists {
            binding,
            predicate: WrittenOptionalPredicate::Unconditional,
        } => PredEnter::Done(WrittenComparePredicate::Exists {
            binding: binding.clone(),
            predicate: WrittenOptionalPredicate::Unconditional,
        }),
        WrittenComparePredicate::Count {
            binding,
            distinct,
            predicate: WrittenOptionalPredicate::Unconditional,
            operator,
            rhs,
        } => PredEnter::Done(WrittenComparePredicate::Count {
            binding: binding.clone(),
            distinct: distinct.clone(),
            predicate: WrittenOptionalPredicate::Unconditional,
            operator: operator.clone(),
            rhs: rhs.clone(),
        }),
        WrittenComparePredicate::And(lhs, rhs) => PredEnter::Descend {
            parent: PredParentFrame::BinaryLhs {
                op: BinaryPredOp::And,
                rhs,
            },
            child: lhs,
        },
        WrittenComparePredicate::Or(lhs, rhs) => PredEnter::Descend {
            parent: PredParentFrame::BinaryLhs {
                op: BinaryPredOp::Or,
                rhs,
            },
            child: lhs,
        },
        WrittenComparePredicate::NotExists {
            binding,
            predicate: WrittenOptionalPredicate::Predicate(inner),
        } => PredEnter::Descend {
            parent: PredParentFrame::NotExists(binding.clone()),
            child: inner,
        },
        WrittenComparePredicate::Exists {
            binding,
            predicate: WrittenOptionalPredicate::Predicate(inner),
        } => PredEnter::Descend {
            parent: PredParentFrame::Exists(binding.clone()),
            child: inner,
        },
        WrittenComparePredicate::Count {
            binding,
            distinct,
            predicate: WrittenOptionalPredicate::Predicate(inner),
            operator,
            rhs,
        } => PredEnter::Descend {
            parent: PredParentFrame::Count(Box::new(CountPredHeader {
                binding: binding.clone(),
                distinct: distinct.clone(),
                operator: operator.clone(),
                rhs: rhs.clone(),
            })),
            child: inner,
        },
    }
}

/// Attach a completed child `built` into `parent` and either descend into the right operand or finish.
fn attach_compare_pred(
    parent: PredParentFrame<'_>,
    built: WrittenComparePredicate,
) -> PredEnter<'_> {
    match parent {
        PredParentFrame::BinaryLhs { op, rhs } => PredEnter::Descend {
            parent: PredParentFrame::BinaryRhs {
                op,
                lhs: Box::new(built),
            },
            child: rhs,
        },
        PredParentFrame::BinaryRhs { op, lhs } => PredEnter::Done(match op {
            BinaryPredOp::And => WrittenComparePredicate::And(lhs, Box::new(built)),
            BinaryPredOp::Or => WrittenComparePredicate::Or(lhs, Box::new(built)),
        }),
        PredParentFrame::NotExists(binding) => {
            PredEnter::Done(WrittenComparePredicate::NotExists {
                binding,
                predicate: WrittenOptionalPredicate::Predicate(Box::new(built)),
            })
        }
        PredParentFrame::Exists(binding) => PredEnter::Done(WrittenComparePredicate::Exists {
            binding,
            predicate: WrittenOptionalPredicate::Predicate(Box::new(built)),
        }),
        PredParentFrame::Count(header) => PredEnter::Done(WrittenComparePredicate::Count {
            binding: header.binding,
            distinct: header.distinct,
            predicate: WrittenOptionalPredicate::Predicate(Box::new(built)),
            operator: header.operator,
            rhs: header.rhs,
        }),
    }
}

impl Clone for WrittenComparePredicate {
    fn clone(&self) -> Self {
        let mut stack: Vec<PredParentFrame<'_>> = Vec::new();
        let mut step = enter_compare_pred(self);
        loop {
            match step {
                PredEnter::Descend { parent, child } => {
                    stack.push(parent);
                    step = enter_compare_pred(child);
                }
                PredEnter::Done(built) => {
                    let Some(parent) = stack.pop() else {
                        return built;
                    };
                    step = attach_compare_pred(parent, built);
                }
            }
        }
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
