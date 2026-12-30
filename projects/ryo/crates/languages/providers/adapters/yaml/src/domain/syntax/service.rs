//! YAML grammar vocabulary publication and static leaf production closures.

use super::constants::YAML_FIXED_NAMES;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::schema::{
    BuiltGrammarClosure, LeafClosureSpec,
};
use ryo_language::connection::concepts::vocabulary::types::{KindRange, WalkVocabulary};
use ryo_language::{GrammarClosure, Instruments, KindBits, NameText, PointName};

ryo_language::kinds!(@names pub, types);

/// Publishes the YAML 1.2 grammar vocabulary and static leaf production closures.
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
                roots: vec![<&str>::from(Node::Stream).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: self.fields.names(),
                fixed: FixedNames(
                    YAML_FIXED_NAMES
                        .iter()
                        .copied()
                        .map(NameText::from)
                        .collect(),
                ),
            })
    }
}

/// Static production closure bounds for pure leaf productions in the YAML grammar.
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
    let leaf_nodes = [
        Node::BlockScalar,
        Node::BooleanScalar,
        Node::FloatScalar,
        Node::IntegerScalar,
        Node::NullScalar,
        Node::StringScalar,
        Node::TimestampScalar,
        Node::EscapeSequence,
        Node::AliasName,
        Node::AnchorName,
        Node::Tag,
        Node::YamlVersion,
        Node::TagHandle,
        Node::TagPrefix,
        Node::DirectiveName,
        Node::DirectiveParameter,
    ];
    let mut rows = Vec::with_capacity(leaf_nodes.len());
    for node in leaf_nodes {
        rows.push(leaf_closure_row(
            types::kind_bits(Kind::Node(node)),
            lexical,
        ));
    }
    rows
}

/// Build one leaf grammar closure row over the shared lexical range.
fn leaf_closure_row(root: KindBits, lexical: KindRange) -> GrammarClosure {
    BuiltGrammarClosure::from(LeafClosureSpec { root, lexical }).0
}
