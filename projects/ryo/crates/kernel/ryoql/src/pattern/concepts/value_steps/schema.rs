//! Single-node zipper transitions for iterative `WrittenValue` and `WrittenComparePredicate` cloning.
use crate::pattern::types::{
    WrittenCompareBinding, WrittenComparePredicate, WrittenComparison, WrittenDistinctSpec,
    WrittenOptionalPredicate, WrittenValue,
};
use crate::query_tokens::types::WordText;
use ryo_relations::cells::types::Integer;
use std::slice::Iter;

/// Binary arithmetic operator kind for `WrittenValue`.
#[derive(Clone, Copy)]
pub(in crate::pattern) enum BinaryValueOp {
    /// `WrittenValue::Add`.
    Add,
    /// `WrittenValue::Subtract`.
    Subtract,
}

/// Typed zipper parent frame for iterative `WrittenValue::clone`.
pub(in crate::pattern) enum ValueParentFrame<'a> {
    /// Cloning elements of `WrittenValue::Tuple`.
    Tuple {
        /// Already-cloned leading elements.
        out: Vec<WrittenValue>,
        /// Remaining elements after the active child.
        rest: Iter<'a, WrittenValue>,
    },
    /// Cloning arguments of `WrittenValue::Call`.
    Call {
        /// Cloned function name.
        name: WordText,
        /// Already-cloned leading arguments.
        out: Vec<WrittenValue>,
        /// Remaining arguments after the active child.
        rest: Iter<'a, WrittenValue>,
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

/// Outcome of entering or attaching one `WrittenValue` node in the typed zipper.
pub(in crate::pattern) enum ValueEnter<'a> {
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

impl<'a> From<&'a WrittenValue> for ValueEnter<'a> {
    fn from(val: &'a WrittenValue) -> Self {
        match val {
            WrittenValue::Path(query) => Self::Done(WrittenValue::Path(query.clone())),
            WrittenValue::Bytes(word) => Self::Done(WrittenValue::Bytes(word.clone())),
            WrittenValue::ByteSet(set) => Self::Done(WrittenValue::ByteSet(set.clone())),
            WrittenValue::NumberSet(set) => Self::Done(WrittenValue::NumberSet(set.clone())),
            WrittenValue::Param(word) => Self::Done(WrittenValue::Param(word.clone())),
            WrittenValue::TupleSet(set) => Self::Done(WrittenValue::TupleSet(set.clone())),
            WrittenValue::Number(num) => Self::Done(WrittenValue::Number(*num)),
            WrittenValue::Property(slot, prop) => {
                Self::Done(WrittenValue::Property(slot.clone(), prop.clone()))
            }
            WrittenValue::Tuple(items) => {
                let mut rest = items.iter();
                match rest.next() {
                    Some(first) => Self::Descend {
                        parent: ValueParentFrame::Tuple {
                            out: Vec::with_capacity(items.len()),
                            rest,
                        },
                        child: first,
                    },
                    None => Self::Done(WrittenValue::Tuple(Vec::new())),
                }
            }
            WrittenValue::Call(name, args) => {
                let mut rest = args.iter();
                match rest.next() {
                    Some(first) => Self::Descend {
                        parent: ValueParentFrame::Call {
                            name: name.clone(),
                            out: Vec::with_capacity(args.len()),
                            rest,
                        },
                        child: first,
                    },
                    None => Self::Done(WrittenValue::Call(name.clone(), Vec::new())),
                }
            }
            WrittenValue::Add(lhs, rhs) => Self::Descend {
                parent: ValueParentFrame::BinaryLhs {
                    op: BinaryValueOp::Add,
                    rhs,
                },
                child: lhs,
            },
            WrittenValue::Subtract(lhs, rhs) => Self::Descend {
                parent: ValueParentFrame::BinaryLhs {
                    op: BinaryValueOp::Subtract,
                    rhs,
                },
                child: lhs,
            },
        }
    }
}

/// Input pairing a suspended parent frame with its newly cloned child value.
pub(in crate::pattern) struct ValueAttach<'a> {
    /// Suspended parent frame waiting on `built`.
    pub(in crate::pattern) parent: ValueParentFrame<'a>,
    /// Newly cloned child value.
    pub(in crate::pattern) built: WrittenValue,
}

impl<'a> From<ValueAttach<'a>> for ValueEnter<'a> {
    fn from(attach: ValueAttach<'a>) -> Self {
        let ValueAttach { parent, built } = attach;
        match parent {
            ValueParentFrame::Tuple { mut out, mut rest } => {
                out.push(built);
                match rest.next() {
                    Some(next) => Self::Descend {
                        parent: ValueParentFrame::Tuple { out, rest },
                        child: next,
                    },
                    None => Self::Done(WrittenValue::Tuple(out)),
                }
            }
            ValueParentFrame::Call {
                name,
                mut out,
                mut rest,
            } => {
                out.push(built);
                match rest.next() {
                    Some(next) => Self::Descend {
                        parent: ValueParentFrame::Call { name, out, rest },
                        child: next,
                    },
                    None => Self::Done(WrittenValue::Call(name, out)),
                }
            }
            ValueParentFrame::BinaryLhs { op, rhs } => Self::Descend {
                parent: ValueParentFrame::BinaryRhs {
                    op,
                    lhs: Box::new(built),
                },
                child: rhs,
            },
            ValueParentFrame::BinaryRhs { op, lhs } => Self::Done(match op {
                BinaryValueOp::Add => WrittenValue::Add(lhs, Box::new(built)),
                BinaryValueOp::Subtract => WrittenValue::Subtract(lhs, Box::new(built)),
            }),
        }
    }
}

/// Binary logical connective for `WrittenComparePredicate`.
#[derive(Clone, Copy)]
pub(in crate::pattern) enum ComparePredBinaryOp {
    /// `WrittenComparePredicate::And`.
    And,
    /// `WrittenComparePredicate::Or`.
    Or,
}

/// Boxed non-recursive header of `WrittenComparePredicate::Count` keeping frames compact.
pub(in crate::pattern) struct CountPredHeader {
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
pub(in crate::pattern) enum ComparePredCloneFrame<'a> {
    /// Cloning the left operand of `And` / `Or`.
    BinaryLhs {
        /// Logical connective.
        op: ComparePredBinaryOp,
        /// Right operand awaiting cloning.
        rhs: &'a WrittenComparePredicate,
    },
    /// Cloning the right operand of `And` / `Or`.
    BinaryRhs {
        /// Logical connective.
        op: ComparePredBinaryOp,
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

/// Outcome of entering or attaching one `WrittenComparePredicate` node in the typed zipper.
pub(in crate::pattern) enum PredEnter<'a> {
    /// Leaf predicate cloned directly.
    Done(WrittenComparePredicate),
    /// Descend into `child` after pushing `parent` onto the zipper stack.
    Descend {
        /// Suspended parent frame awaiting `child`'s clone.
        parent: ComparePredCloneFrame<'a>,
        /// Child predicate to clone next.
        child: &'a WrittenComparePredicate,
    },
}

impl<'a> From<&'a WrittenComparePredicate> for PredEnter<'a> {
    fn from(pred: &'a WrittenComparePredicate) -> Self {
        match pred {
            WrittenComparePredicate::Compare(cmp) => {
                Self::Done(WrittenComparePredicate::Compare(cmp.clone()))
            }
            WrittenComparePredicate::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            } => Self::Done(WrittenComparePredicate::Cyclic {
                edge_relation: edge_relation.clone(),
                src_column: src_column.clone(),
                dst_column: dst_column.clone(),
                from_expr: from_expr.clone(),
                to_expr: to_expr.clone(),
            }),
            WrittenComparePredicate::NotExists {
                binding,
                predicate: WrittenOptionalPredicate::Unconditional,
            } => Self::Done(WrittenComparePredicate::NotExists {
                binding: binding.clone(),
                predicate: WrittenOptionalPredicate::Unconditional,
            }),
            WrittenComparePredicate::Exists {
                binding,
                predicate: WrittenOptionalPredicate::Unconditional,
            } => Self::Done(WrittenComparePredicate::Exists {
                binding: binding.clone(),
                predicate: WrittenOptionalPredicate::Unconditional,
            }),
            WrittenComparePredicate::Count {
                binding,
                distinct,
                predicate: WrittenOptionalPredicate::Unconditional,
                operator,
                rhs,
            } => Self::Done(WrittenComparePredicate::Count {
                binding: binding.clone(),
                distinct: distinct.clone(),
                predicate: WrittenOptionalPredicate::Unconditional,
                operator: operator.clone(),
                rhs: rhs.clone(),
            }),
            WrittenComparePredicate::And(lhs, rhs) => Self::Descend {
                parent: ComparePredCloneFrame::BinaryLhs {
                    op: ComparePredBinaryOp::And,
                    rhs,
                },
                child: lhs,
            },
            WrittenComparePredicate::Or(lhs, rhs) => Self::Descend {
                parent: ComparePredCloneFrame::BinaryLhs {
                    op: ComparePredBinaryOp::Or,
                    rhs,
                },
                child: lhs,
            },
            WrittenComparePredicate::NotExists {
                binding,
                predicate: WrittenOptionalPredicate::Predicate(inner),
            } => Self::Descend {
                parent: ComparePredCloneFrame::NotExists(binding.clone()),
                child: inner,
            },
            WrittenComparePredicate::Exists {
                binding,
                predicate: WrittenOptionalPredicate::Predicate(inner),
            } => Self::Descend {
                parent: ComparePredCloneFrame::Exists(binding.clone()),
                child: inner,
            },
            WrittenComparePredicate::Count {
                binding,
                distinct,
                predicate: WrittenOptionalPredicate::Predicate(inner),
                operator,
                rhs,
            } => Self::Descend {
                parent: ComparePredCloneFrame::Count(Box::new(CountPredHeader {
                    binding: binding.clone(),
                    distinct: distinct.clone(),
                    operator: operator.clone(),
                    rhs: rhs.clone(),
                })),
                child: inner,
            },
        }
    }
}

/// Input pairing a suspended parent predicate frame with its newly cloned child predicate.
pub(in crate::pattern) struct PredAttach<'a> {
    /// Suspended parent predicate frame waiting on `built`.
    pub(in crate::pattern) parent: ComparePredCloneFrame<'a>,
    /// Newly cloned child predicate.
    pub(in crate::pattern) built: WrittenComparePredicate,
}

impl<'a> From<PredAttach<'a>> for PredEnter<'a> {
    fn from(attach: PredAttach<'a>) -> Self {
        let PredAttach { parent, built } = attach;
        match parent {
            ComparePredCloneFrame::BinaryLhs { op, rhs } => Self::Descend {
                parent: ComparePredCloneFrame::BinaryRhs {
                    op,
                    lhs: Box::new(built),
                },
                child: rhs,
            },
            ComparePredCloneFrame::BinaryRhs { op, lhs } => Self::Done(match op {
                ComparePredBinaryOp::And => WrittenComparePredicate::And(lhs, Box::new(built)),
                ComparePredBinaryOp::Or => WrittenComparePredicate::Or(lhs, Box::new(built)),
            }),
            ComparePredCloneFrame::NotExists(binding) => {
                Self::Done(WrittenComparePredicate::NotExists {
                    binding,
                    predicate: WrittenOptionalPredicate::Predicate(Box::new(built)),
                })
            }
            ComparePredCloneFrame::Exists(binding) => Self::Done(WrittenComparePredicate::Exists {
                binding,
                predicate: WrittenOptionalPredicate::Predicate(Box::new(built)),
            }),
            ComparePredCloneFrame::Count(header) => Self::Done(WrittenComparePredicate::Count {
                binding: header.binding,
                distinct: header.distinct,
                predicate: WrittenOptionalPredicate::Predicate(Box::new(built)),
                operator: header.operator,
                rhs: header.rhs,
            }),
        }
    }
}

/// Zero-allocation sentinel leaf used to replace boxed children during iterative `Drop`.
pub(in crate::pattern) struct EmptyPredLeaf(pub(in crate::pattern) WrittenComparePredicate);

impl From<Integer> for EmptyPredLeaf {
    fn from(zero: Integer) -> Self {
        Self(WrittenComparePredicate::Compare(WrittenComparison {
            left: WrittenValue::Number(zero),
            operator: WordText::from(""),
            right: WrittenValue::Number(zero),
        }))
    }
}
