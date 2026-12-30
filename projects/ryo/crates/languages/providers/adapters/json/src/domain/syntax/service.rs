//! JSON grammar vocabulary publication and exact static child-kind closures.

use super::constants::JSON_FIXED_NAMES;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::schema::{
    BuiltGrammarClosure, ClosureRowSpec, LeafClosureSpec,
};
use ryo_language::connection::concepts::vocabulary::types::{KindRange, WalkVocabulary};
use ryo_language::{GrammarClosure, Instruments, KindBits, NameText, PointName};

ryo_language::kinds!(@names pub, types);

/// Publishes the JSON grammar vocabulary and exact static production closures.
#[derive(Clone, Debug)]
pub(super) struct SyntaxService<I, F> {
    /// Worker measurement instruments.
    instruments: I,
    /// Ordered field-name vocabulary service.
    fields: F,
}

impl<I: Instruments, F: FieldsServicePort> SyntaxService<I, F> {
    /// Bind worker instruments and field-name service once.
    pub(super) const fn new(instruments: I, fields: F) -> Self {
        Self {
            instruments,
            fields,
        }
    }
}

impl<I, F> SyntaxServicePort for SyntaxService<I, F>
where
    I: Instruments,
    F: FieldsServicePort,
{
    fn vocabulary(&self) -> WalkVocabulary {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || WalkVocabulary {
                grammar: grammar(),
                roots: vec![<&str>::from(Node::JsonText).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: self.fields.names(),
                fixed: FixedNames(
                    JSON_FIXED_NAMES
                        .iter()
                        .copied()
                        .map(NameText::from)
                        .collect(),
                ),
            })
    }
}

/// Exact static child-kind and descendant-kind closures for every JSON AST production.
///
/// Includes all lexical tokens and extras so token queries are never pruned, while letting
/// the engine skip leaf scalar subtrees and prune unreachable container shapes.
fn grammar() -> Vec<GrammarClosure> {
    let nodes = ryo_language::kinds!(@count Node);
    let lexical = KindRange {
        start: KindBits(nodes),
        end: KindBits(
            nodes
                .saturating_add(ryo_language::kinds!(@count Token))
                .saturating_add(ryo_language::kinds!(@count Extra)),
        ),
    };
    let node_bits = |node| types::kind_bits(Kind::Node(node));
    let all_values = [
        Node::Object,
        Node::Array,
        Node::String,
        Node::Number,
        Node::Boolean,
        Node::Null,
    ];
    let all_descendants = [
        Node::Object,
        Node::Member,
        Node::Array,
        Node::String,
        Node::Number,
        Node::Boolean,
        Node::Null,
    ];

    let mut rows = Vec::with_capacity(8_usize);
    // Leaf scalar productions have zero AST children.
    for leaf in [Node::String, Node::Number, Node::Boolean, Node::Null] {
        rows.push(leaf_closure_row(node_bits(leaf), lexical));
    }
    // Object direct AST children are strictly Member nodes.
    rows.push(closure_row(
        node_bits(Node::Object),
        &[Node::Member],
        &all_descendants,
        lexical,
    ));
    // JsonText, Member, and Array direct AST children are JSON values (Member also has String name).
    for container in [Node::JsonText, Node::Member, Node::Array] {
        rows.push(closure_row(
            node_bits(container),
            &all_values,
            &all_descendants,
            lexical,
        ));
    }
    rows
}

/// Map a JSON AST node variant to its dense vocabulary `KindBits`.
const fn node_bits(node: Node) -> KindBits {
    types::kind_bits(Kind::Node(node))
}

/// Build one non-leaf grammar closure row from node slices and the shared lexical range.
fn closure_row(
    root: KindBits,
    children: &[Node],
    descendants: &[Node],
    lexical: KindRange,
) -> GrammarClosure {
    let child_bits: Vec<KindBits> = children.iter().copied().map(node_bits).collect();
    let desc_bits: Vec<KindBits> = descendants.iter().copied().map(node_bits).collect();
    BuiltGrammarClosure::from(ClosureRowSpec {
        root,
        children: &child_bits,
        descendants: &desc_bits,
        lexical,
    })
    .0
}

/// Build one leaf grammar closure row over the shared lexical range.
fn leaf_closure_row(root: KindBits, lexical: KindRange) -> GrammarClosure {
    BuiltGrammarClosure::from(LeafClosureSpec { root, lexical }).0
}
