//! The `type_facts` service: free functions over the parser's own expressions. The basic type of an expression is read from its
//! own syntax and the types of its operands: a literal's from its payload, a display's and a comprehension's from what it
//! builds, an operation's from Python's numeric tower, a conditional's and a boolean operation's as the union of its branches.
use super::interface::TypeFactsServicePort;
use crate::domain::expression_types::constants as expression_types_constants;
use crate::domain::expression_types::types::{
    BasicType, Resolution, TypeInclusion, TypeResolutions,
};
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Node;
use ruff_python_ast::{AnyNodeRef, Expr, Operator, UnaryOp};
use ryo_language::Instruments;
use ryo_language::PointName;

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

/// The operator of a binary operation, as the standard names it.
const fn operator(written: Operator) -> Node {
    match written {
        Operator::Add => Node::Add,
        Operator::Sub => Node::Sub,
        Operator::Mult => Node::Mult,
        Operator::MatMult => Node::MatMult,
        Operator::Div => Node::Div,
        Operator::Mod => Node::Mod,
        Operator::Pow => Node::Pow,
        Operator::LShift => Node::LShift,
        Operator::RShift => Node::RShift,
        Operator::BitOr => Node::BitOr,
        Operator::BitXor => Node::BitXor,
        Operator::BitAnd => Node::BitAnd,
        Operator::FloorDiv => Node::FloorDiv,
    }
}

/// The type a unary operation gives its operand's type.
fn unary(written: UnaryOp, operand: &Resolution) -> Resolution {
    match (written, operand) {
        (UnaryOp::Not, _) => Resolution::Atom(BasicType::Boolean),
        (UnaryOp::Invert, Resolution::Atom(BasicType::Boolean | BasicType::Integer))
        | (UnaryOp::UAdd | UnaryOp::USub, Resolution::Atom(BasicType::Boolean)) => {
            Resolution::Atom(BasicType::Integer)
        }
        (
            UnaryOp::UAdd | UnaryOp::USub,
            Resolution::Atom(
                numeric @ (BasicType::Integer | BasicType::Float | BasicType::Complex),
            ),
        ) => Resolution::Atom(*numeric),
        (UnaryOp::Invert | UnaryOp::UAdd | UnaryOp::USub, Resolution::Atom(_)) => {
            Resolution::TypeError
        }
        (
            UnaryOp::Invert | UnaryOp::UAdd | UnaryOp::USub,
            Resolution::Union(_) | Resolution::Unknown | Resolution::TypeError,
        ) => Resolution::Unknown,
    }
}

/// The `type_facts` concept's implementation.
#[derive(Debug)]
pub(super) struct TypeFactsService<I, G, Lit> {
    /// Syntax node access selected by the provider.
    nodes: G,
    /// Selected literal classification.
    literals: Lit,
    /// Kit selected by the provider.
    instruments: I,
}
impl<I: Instruments, G: NodeServicePort, Lit: LiteralFactsServicePort> TypeFactsService<I, G, Lit> {
    /// Bind one file pass at provider construction.
    #[must_use = "returns the bound expression pass"]
    pub(super) const fn new(nodes: G, literals: Lit, instruments: I) -> Self {
        Self {
            nodes,
            literals,
            instruments,
        }
    }
}

impl<I: Instruments, G: NodeServicePort, Lit: LiteralFactsServicePort> TypeFactsServicePort
    for TypeFactsService<I, G, Lit>
{
    /// Combine branch results while preserving known subtype relationships.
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

    /// Infer a result for the supported binary operations.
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

    fn resolution(&self, node: AnyNodeRef<'_>, known: &[Resolution]) -> Resolution {
        let of = |operand: &Expr| {
            Option::from(self.nodes.id_of(operand))
                .and_then(|id| known.get(usize::from(self.nodes.index_of(id))))
                .cloned()
                .unwrap_or(Resolution::Unknown)
        };
        if matches!(node, AnyNodeRef::ExprDict(_) | AnyNodeRef::ExprDictComp(_)) {
            Resolution::Atom(BasicType::Dict)
        } else if matches!(node, AnyNodeRef::ExprSet(_) | AnyNodeRef::ExprSetComp(_)) {
            Resolution::Atom(BasicType::Set)
        } else if matches!(node, AnyNodeRef::ExprList(_) | AnyNodeRef::ExprListComp(_)) {
            Resolution::Atom(BasicType::List)
        } else if matches!(node, AnyNodeRef::ExprTuple(_)) {
            Resolution::Atom(BasicType::Tuple)
        } else if matches!(node, AnyNodeRef::ExprGenerator(_)) {
            Resolution::Atom(BasicType::Generator)
        } else if matches!(
            node,
            AnyNodeRef::ExprFString(_) | AnyNodeRef::InterpolatedStringFormatSpec(_)
        ) {
            Resolution::Atom(BasicType::String)
        } else if let AnyNodeRef::ExprNamed(named) = node {
            of(&named.value)
        } else if let AnyNodeRef::ExprIf(conditional) = node {
            self.union(of(&conditional.body), of(&conditional.orelse))
        } else if let AnyNodeRef::ExprBoolOp(operation) = node {
            let mut values = operation.values.iter().map(of);
            values.next().map_or(Resolution::Unknown, |first| {
                values.fold(first, |left, right| self.union(left, right))
            })
        } else if let AnyNodeRef::ExprUnaryOp(operation) = node {
            unary(operation.op, &of(&operation.operand))
        } else if let AnyNodeRef::ExprBinOp(operation) = node {
            self.binary(
                operator(operation.op),
                &of(&operation.left),
                &of(&operation.right),
            )
        } else {
            match self.literals.properties(node) {
                crate::domain::literal_facts::types::LiteralPropertiesMatch::Properties(
                    literal,
                ) => Resolution::Atom(expression_types_constants::literal_type(literal.kind)),
                crate::domain::literal_facts::types::LiteralPropertiesMatch::NotPrimitiveLiteral => {
                    Resolution::Unknown
                }
            }
        }
    }

    fn resolutions(&self, file: &SyntaxFile<'_>, types: &mut TypeResolutions) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(TypeFactsService.resolutions)
        )));
        // By place: the file's own nodes, whose place is their id, then the nodes of each embedded segment (the expression of a
        // string read as a type), as today's reading types them.
        let nodes = file.tree.nodes;
        types.clear();
        types.resize(nodes.len(), Resolution::Unknown);
        for (id, node) in nodes.iter().enumerate().rev() {
            let found = self.resolution(*node, types);
            if let Some(slot) = types.get_mut(id) {
                *slot = found;
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
