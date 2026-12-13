//! The `type_facts` service: a pass over the parser's own expressions. The basic type of an expression is read from its
//! own syntax and the types of its operands: a literal's from its payload, a display's and a comprehension's from what it
//! builds, an operation's from Python's numeric tower, a conditional's and a boolean operation's as the union of its branches.
//! The type algebra (inclusion, union, binary operations) is the `expression_types` concept's.

use super::interface::TypeFacts;
use crate::domain::expression_types::constants::literal_type;

use crate::domain::expression_types::types::{BasicType, Resolution};

use crate::domain::node_projection::types::SyntaxFile;
use crate::domain::nodes::types::Node;
use ruff_python_ast::{AnyNodeRef, Expr, Operator, UnaryOp};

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
pub(crate) struct TypeFactsService<I, N, V, E> {
    /// Syntax positions and projections.
    nodes: N,
    /// Parser payload decoder.
    values: V,
    /// Basic type algebra.
    expressions: E,

    /// Kit selected by the provider.
    instruments: I,
}

impl<I: ryo_language::Instruments, N, V, E> TypeFactsService<I, N, V, E> {
    /// Bind one file pass at provider construction.
    #[must_use = "returns the bound expression pass"]
    pub(crate) const fn new(nodes: N, values: V, expressions: E, instruments: I) -> Self {
        Self {
            nodes,
            values,
            expressions,
            instruments,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::IndexNodes
        + crate::domain::node_projection::interface::NodePositions,
    V: crate::domain::literal_facts::interface::PrimitiveProperties,
    E: crate::domain::expression_types::interface::ExpressionTypes,
> TypeFacts for TypeFactsService<I, N, V, E>
{
    fn resolution(&self, node: AnyNodeRef<'_>, known: &[Resolution]) -> Resolution {
        let of = |operand: &Expr| {
            self.nodes
                .id_of(operand)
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
            self.expressions
                .union(of(&conditional.body), of(&conditional.orelse))
        } else if let AnyNodeRef::ExprBoolOp(operation) = node {
            let mut values = operation.values.iter().map(of);
            values.next().map_or(Resolution::Unknown, |first| {
                values.fold(first, |left, right| self.expressions.union(left, right))
            })
        } else if let AnyNodeRef::ExprUnaryOp(operation) = node {
            unary(operation.op, &of(&operation.operand))
        } else if let AnyNodeRef::ExprBinOp(operation) = node {
            self.expressions.binary(
                operator(operation.op),
                &of(&operation.left),
                &of(&operation.right),
            )
        } else {
            self.values
                .properties(node)
                .map_or(Resolution::Unknown, |literal| {
                    Resolution::Atom(literal_type(literal.kind))
                })
        }
    }

    fn resolutions(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        types: &mut Vec<Resolution>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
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
