//! The `expression_types` service: basic type inclusion, union, and binary operator inference.

use super::interface::ExpressionTypes;
use crate::domain::expression_types::types::{BasicType, Resolution, TypeInclusion};

/// Check whether the left type is included in the right type.
fn subtype(left: BasicType, right: BasicType) -> TypeInclusion {
    if left == right
        || matches!(
            (left, right),
            (
                BasicType::Boolean,
                BasicType::Integer | BasicType::Float | BasicType::Complex
            ) | (BasicType::Integer, BasicType::Float | BasicType::Complex)
                | (BasicType::Float, BasicType::Complex)
        )
    {
        TypeInclusion::Included
    } else {
        TypeInclusion::Separate
    }
}

use crate::domain::nodes::types::Node;

/// The `expression_types` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ExpressionTypesService;

impl ExpressionTypes for ExpressionTypesService {
    fn union(&self, left: Resolution, right: Resolution) -> Resolution {
        match (left, right) {
            (Resolution::TypeError, _) | (_, Resolution::TypeError) => Resolution::TypeError,
            (Resolution::Unknown, _) | (_, Resolution::Unknown) => Resolution::Unknown,
            (Resolution::Atom(left_kind), Resolution::Atom(right_kind)) => {
                if subtype(left_kind, right_kind) == TypeInclusion::Included {
                    Resolution::Atom(right_kind)
                } else if subtype(right_kind, left_kind) == TypeInclusion::Included {
                    Resolution::Atom(left_kind)
                } else {
                    Resolution::Union(vec![left_kind, right_kind])
                }
            }
            (Resolution::Atom(left_kind), Resolution::Union(mut right_types)) => {
                if !right_types
                    .iter()
                    .any(|candidate| subtype(left_kind, *candidate) == TypeInclusion::Included)
                {
                    right_types.push(left_kind);
                }
                Resolution::Union(right_types)
            }
            (Resolution::Union(mut left_types), Resolution::Atom(right_kind)) => {
                if !left_types
                    .iter()
                    .any(|candidate| subtype(right_kind, *candidate) == TypeInclusion::Included)
                {
                    left_types.push(right_kind);
                }
                Resolution::Union(left_types)
            }
            (Resolution::Union(mut left_types), Resolution::Union(right_types)) => {
                for candidate in right_types {
                    if !left_types
                        .iter()
                        .any(|known| subtype(candidate, *known) == TypeInclusion::Included)
                    {
                        left_types.push(candidate);
                    }
                }
                Resolution::Union(left_types)
            }
        }
    }

    fn binary(&self, op: Node, left: &Resolution, right: &Resolution) -> Resolution {
        if op == Node::Mod {
            match left {
                Resolution::Atom(BasicType::String) => return Resolution::Atom(BasicType::String),
                Resolution::Atom(BasicType::Bytes) => return Resolution::Atom(BasicType::Bytes),
                Resolution::Atom(_)
                | Resolution::Union(_)
                | Resolution::Unknown
                | Resolution::TypeError => {}
            }
        }
        let (Resolution::Atom(left_kind), Resolution::Atom(right_kind)) = (left, right) else {
            return Resolution::Unknown;
        };
        let numeric_a = matches!(
            *left_kind,
            BasicType::Boolean | BasicType::Integer | BasicType::Float | BasicType::Complex
        );
        let numeric_b = matches!(
            *right_kind,
            BasicType::Boolean | BasicType::Integer | BasicType::Float | BasicType::Complex
        );
        let coerced = if *left_kind == BasicType::Complex || *right_kind == BasicType::Complex {
            BasicType::Complex
        } else if *left_kind == BasicType::Float || *right_kind == BasicType::Float {
            BasicType::Float
        } else {
            BasicType::Integer
        };
        if op == Node::Add {
            return match (*left_kind, *right_kind) {
                (BasicType::String, BasicType::String) => Resolution::Atom(BasicType::String),
                (BasicType::Bytes, BasicType::Bytes) => Resolution::Atom(BasicType::Bytes),
                (BasicType::List, BasicType::List) => Resolution::Atom(BasicType::List),
                (BasicType::Tuple, BasicType::Tuple) => Resolution::Atom(BasicType::Tuple),
                _ if numeric_a && numeric_b => Resolution::Atom(coerced),
                _ => Resolution::TypeError,
            };
        }
        if op == Node::Sub {
            return match (*left_kind, *right_kind) {
                (BasicType::Set, BasicType::Set) => Resolution::Atom(BasicType::Set),
                _ if numeric_a && numeric_b => Resolution::Atom(coerced),
                _ => Resolution::TypeError,
            };
        }
        if op == Node::Mod {
            return if numeric_a && numeric_b {
                Resolution::Atom(coerced)
            } else {
                Resolution::Unknown
            };
        }
        if op == Node::Mult {
            return match (*left_kind, *right_kind) {
                (BasicType::String, BasicType::Integer)
                | (BasicType::Integer, BasicType::String) => Resolution::Atom(BasicType::String),
                _ if numeric_a && numeric_b => Resolution::Atom(coerced),
                _ => Resolution::TypeError,
            };
        }
        if op == Node::FloorDiv || op == Node::Pow {
            return if numeric_a && numeric_b {
                Resolution::Atom(coerced)
            } else {
                Resolution::TypeError
            };
        }
        if op == Node::Div {
            return if numeric_a && numeric_b {
                Resolution::Atom(if coerced == BasicType::Integer {
                    BasicType::Float
                } else {
                    coerced
                })
            } else {
                Resolution::TypeError
            };
        }
        if matches!(
            op,
            Node::BitAnd | Node::BitOr | Node::BitXor | Node::LShift | Node::RShift
        ) {
            return if numeric_a && numeric_b && coerced == BasicType::Integer {
                Resolution::Atom(BasicType::Integer)
            } else {
                Resolution::TypeError
            };
        }
        Resolution::Unknown
    }
}
