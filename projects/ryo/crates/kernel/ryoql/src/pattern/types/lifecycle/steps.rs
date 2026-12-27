//! Single-node zipper transition constructors for iterative `Clone` of recursive RyoQL AST types.

use super::super::{
    EdgeKeySpec, PatternAxis, PatternEdge, PatternPath, Quantifier, WrittenCompareBinding,
    WrittenComparePredicate, WrittenDistinctSpec, WrittenOptionalPredicate, WrittenPattern,
    WrittenValue,
};
use crate::query_tokens::types::WordText;
use std::slice;

/// Non-recursive metadata of one `PatternEdge` preserved across iterative cloning.
pub(super) struct EdgeHeader {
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
pub(super) fn clone_pattern_shell(pat: &WrittenPattern) -> WrittenPattern {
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
pub(super) enum PatternEdgeSlot<'a> {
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
pub(super) struct PatternParentFrame<'a> {
    /// Partially assembled parent `WrittenPattern`.
    node: WrittenPattern,
    /// Exact edge slot awaiting the active child target.
    slot: PatternEdgeSlot<'a>,
}

/// Next step while advancing a `WrittenPattern` through its direct and alternative edges.
pub(super) enum PatternAdvance<'a> {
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

/// Advance through remaining alternative blocks starting at `rest_cur_alt` and `rest_alts`.
fn advance_pattern_alts<'a>(
    mut node: WrittenPattern,
    cur_alt: Vec<PatternEdge>,
    mut rest_cur_alt: slice::Iter<'a, PatternEdge>,
    mut rest_alts: slice::Iter<'a, Vec<PatternEdge>>,
    has_cur_alt: AltResume,
) -> PatternAdvance<'a> {
    if has_cur_alt == AltResume::CurrentBlock {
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

/// Whether `advance_pattern_alts` is resuming an in-progress alternative block or starting fresh.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AltResume {
    /// Start at the next alternative block in `rest_alts`.
    NextBlock,
    /// Continue iterating edges inside `cur_alt` before moving to `rest_alts`.
    CurrentBlock,
}

/// Advance a `WrittenPattern` through its remaining main edges and alternative blocks.
pub(super) fn advance_pattern_main<'a>(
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
pub(super) fn attach_pattern_child(
    mut parent: PatternParentFrame<'_>,
    target: WrittenPattern,
) -> PatternAdvance<'_> {
    match parent.slot {
        PatternEdgeSlot::Main {
            header,
            mut rest_edges,
            rest_alts,
        } => {
            parent.node.edges.push(PatternEdge {
                axis: header.axis,
                through: header.through,
                seal: header.seal,
                key: header.key,
                target,
            });
            if let Some(edge) = rest_edges.next() {
                return PatternAdvance::Descend {
                    parent: PatternParentFrame {
                        node: parent.node,
                        slot: PatternEdgeSlot::Main {
                            header: clone_edge_header(edge),
                            rest_edges,
                            rest_alts,
                        },
                    },
                    target: &edge.target,
                };
            }
            advance_pattern_alts(
                parent.node,
                Vec::new(),
                [].iter(),
                rest_alts,
                AltResume::NextBlock,
            )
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

/// Binary arithmetic operator kind for `WrittenValue`.
#[derive(Clone, Copy)]
pub(super) enum BinaryValueOp {
    /// `WrittenValue::Add`.
    Add,
    /// `WrittenValue::Subtract`.
    Subtract,
}

/// Typed zipper parent frame for iterative `WrittenValue::clone`.
pub(super) enum ValueParentFrame<'a> {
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
pub(super) enum ValueEnter<'a> {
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
pub(super) fn enter_written_value(val: &WrittenValue) -> ValueEnter<'_> {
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
pub(super) fn attach_written_value(
    parent: ValueParentFrame<'_>,
    built: WrittenValue,
) -> ValueEnter<'_> {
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

/// Binary logical connective for `WrittenComparePredicate`.
#[derive(Clone, Copy)]
pub(super) enum BinaryPredOp {
    /// `WrittenComparePredicate::And`.
    And,
    /// `WrittenComparePredicate::Or`.
    Or,
}

/// Boxed non-recursive header of `WrittenComparePredicate::Count` keeping `PredParentFrame` compact.
pub(super) struct CountPredHeader {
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
pub(super) enum PredParentFrame<'a> {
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
pub(super) enum PredEnter<'a> {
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

/// Enter `pred`, cloning leaves directly or returning the first child descent frame.
pub(super) fn enter_compare_pred(pred: &WrittenComparePredicate) -> PredEnter<'_> {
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
pub(super) fn attach_compare_pred(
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
