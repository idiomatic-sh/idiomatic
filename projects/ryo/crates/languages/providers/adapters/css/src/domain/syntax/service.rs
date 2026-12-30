//! CSS grammar vocabulary and exact static production closures.

use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::schema::{BuiltGrammarClosure, ClosureRowSpec};
use ryo_language::connection::concepts::vocabulary::types::{KindRange, WalkVocabulary};
use ryo_language::{GrammarClosure, Instruments, KindBits, PointName};

ryo_language::kinds!(@names pub(super), types);

/// Builds the CSS grammar vocabulary under the worker's instruments.
#[derive(Clone, Debug)]
pub(super) struct SyntaxService<I, F> {
    /// Worker recorder.
    instruments: I,
    /// Ordered CSS field vocabulary service.
    fields: F,
}

impl<I, F> SyntaxService<I, F>
where
    I: Instruments,
    F: FieldsServicePort,
{
    /// Bind worker instruments and field vocabulary once.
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
                roots: vec![<&str>::from(Node::Stylesheet).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: self.fields.names(),
                fixed: FixedNames(Vec::new()),
            })
    }
}

/// Contiguous kind-code range covering every CSS lexical token and extra kind.
const LEXICAL_KINDS: KindRange = KindRange {
    start: KindBits(ryo_language::kinds!(@count Node)),
    end: KindBits(
        ryo_language::kinds!(@count Node)
            + ryo_language::kinds!(@count Token)
            + ryo_language::kinds!(@count Extra),
    ),
};

/// Map one CSS `Node` to its dense vocabulary `KindBits`.
#[inline]
const fn node_bits(node: Node) -> KindBits {
    types::kind_bits(Kind::Node(node))
}

/// Exact static production closures derived from CSS Syntax Level 3 (§5.2).
fn grammar() -> Vec<GrammarClosure> {
    let all_rule_descendants = [
        Node::QualifiedRule,
        Node::AtRule,
        Node::Prelude,
        Node::Block,
        Node::Declaration,
        Node::Function,
        Node::SimpleBlock,
    ];
    let component_children = [Node::Function, Node::SimpleBlock];
    let block_children = [
        Node::Declaration,
        Node::QualifiedRule,
        Node::AtRule,
        Node::Function,
        Node::SimpleBlock,
    ];
    let rule_children = [Node::Prelude, Node::Block];
    let row = |root, children: &[Node], descendants: &[Node]| {
        closure_row(node_bits(root), children, descendants, LEXICAL_KINDS)
    };

    vec![
        row(
            Node::Stylesheet,
            &[Node::QualifiedRule, Node::AtRule],
            &all_rule_descendants,
        ),
        row(Node::QualifiedRule, &rule_children, &all_rule_descendants),
        row(Node::AtRule, &rule_children, &all_rule_descendants),
        row(Node::Block, &block_children, &all_rule_descendants),
        row(Node::Prelude, &component_children, &component_children),
        row(Node::Declaration, &component_children, &component_children),
        row(Node::Function, &component_children, &component_children),
        row(Node::SimpleBlock, &component_children, &component_children),
    ]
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
