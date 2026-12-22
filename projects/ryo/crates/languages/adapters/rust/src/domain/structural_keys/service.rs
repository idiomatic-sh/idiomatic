//! Build structural keys from canonical children and spellings.
use super::interface::StructuralKeysServicePort;
use crate::domain::model::types::RustShapeClass;
use crate::domain::syntax::types::{DecodedLiteral, LiteralBuffer};

use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NUMERIC_KIND;
use crate::domain::syntax::constants::NUMERIC_SUFFIX;
use crate::domain::syntax::constants::NUMERIC_VALUE;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Leaf;
use crate::domain::tokens::types::Token;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::author::concepts::keys::interface::KeysServicePort;
use ryo_language::author::concepts::shapes::types::ShapeStep;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::{Element, FieldCode, PropertyText};

use crate::domain::file_view::types::RustTree;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use ryo_language::Position;

use ryo_language::author::concepts::keys::types::{RetainedKeyIndex, ShapeWord};
use ryo_language::author::concepts::symbol_table::types::Symbols;

/// Prepares structural classes for each requested file.
#[derive(Debug)]
pub(super) struct StructuralKeysService<I, E, T, S> {
    /// Read the typed syntax elements.
    elements: E,
    /// Intern derived words.
    intern: T,
    /// Encode the structure of each node.
    shapes: S,
    /// The measuring kit selected at link time.
    instruments: I,
}

impl<I: Instruments, E, T, S> StructuralKeysService<I, E, T, S> {
    /// Binds the provider's kit for all shape requests.
    #[must_use = "returns the shape reader"]
    pub(super) const fn new(elements: E, intern: T, shapes: S, instruments: I) -> Self {
        Self {
            elements,
            intern,
            shapes,
            instruments,
        }
    }
}

impl<I: Instruments, E: Columns, T: SymbolTableServicePort, S: KeysServicePort>
    StructuralKeysServicePort for StructuralKeysService<I, E, T, S>
{
    fn build(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut Symbols,
        at: Position,
        key: &mut RetainedKeyIndex<Position, ShapeWord>,
        classes: &[RustShapeClass],
        buffer: &mut LiteralBuffer,
    ) -> ShapeStep {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(StructuralKeysService.build)
            )
            .into(),
            || match self.parenthesized(tree, at) {
                Some(inner) => ShapeStep::SameAs(inner),
                None => match self.key(tree, at, symbols, key, classes, buffer) {
                    Some(()) => ShapeStep::Built,
                    None => ShapeStep::Unbuilt,
                },
            },
        )
    }
}
impl<I: Instruments, E: Columns, T: SymbolTableServicePort, S: KeysServicePort>
    StructuralKeysService<I, E, T, S>
{
    /// The word a token adds to its node's key.
    fn token_word(
        &self,
        tree: &RustTree<'_>,
        at: Position,
        symbols: &mut Symbols,
        numeric: Option<NameText<'_>>,
        buffer: &mut LiteralBuffer,
    ) -> Option<ShapeWord> {
        match syntax_types::kind_of(self.elements.kind_at(tree.elements, at)) {
            Kind::Token(Token::Whitespace | Token::Newline | Token::Comment)
            | Kind::Extra(_)
            | Kind::Node(_) => None,
            Kind::Token(Token::IntNumber | Token::FloatNumber) if numeric.is_some() => None,
            Kind::Token(_) => Some(ShapeWord::Token {
                kind: self.elements.kind_at(tree.elements, at),
                text: if self.elements.kind_at(tree.elements, at)
                    == syntax_types::kind_bits(Kind::Token(Token::String))
                    && let DecodedLiteral::Value(decoded) =
                        self.elements
                            .decoded(tree.elements, tree.source, at, buffer)
                {
                    self.intern.intern_derived(
                        symbols,
                        tree.source,
                        NameText::from(decoded.0.as_ref()),
                    )
                } else {
                    let span = Element::from((tree.elements, at)).span;
                    self.intern
                        .intern_source(symbols, tree.source, span.start, span.end)
                },
            }),
        }
    }

    /// The one node a parenthesized expression, pattern, or type holds.
    fn parenthesized(&self, tree: &RustTree<'_>, at: Position) -> Option<Position> {
        if !matches!(
            syntax_types::kind_of(self.elements.kind_at(tree.elements, at)),
            Kind::Node(Node::ParenExpr | Node::ParenPat | Node::ParenType)
        ) {
            return None;
        }
        let mut held = self
            .elements
            .children(tree.elements, at)
            .filter(|child| Leaf::from(self.elements.form(tree.elements, *child)) == Leaf::Node);
        match (held.next(), held.next()) {
            (Some(only), None) => Some(only),
            (Some(_), Some(_)) | (None, _) => None,
        }
    }

    /// Builds the structural key of the node at `at` from its children's classes.
    fn key(
        &self,
        tree: &RustTree<'_>,
        at: Position,
        symbols: &mut Symbols,
        key: &mut RetainedKeyIndex<Position, ShapeWord>,
        classes: &[RustShapeClass],
        buffer: &mut LiteralBuffer,
    ) -> Option<()> {
        let _growth = self.shapes.push_key_word(
            key,
            ShapeWord::Kind(self.elements.kind_at(tree.elements, at)),
        );
        let mut numeric = None;
        if syntax_types::kind_of(self.elements.kind_at(tree.elements, at))
            == Kind::Node(Node::Literal)
        {
            for property in [NUMERIC_KIND, NUMERIC_VALUE, NUMERIC_SUFFIX] {
                if let PropertyText::Recorded(value) =
                    self.elements.property(tree.elements, at, property)
                {
                    if property == NUMERIC_VALUE {
                        numeric = Some(value);
                    }
                    let interned = self.intern.intern_derived(symbols, tree.source, value);
                    let _property = self.shapes.push_key_word(
                        key,
                        ShapeWord::Property {
                            property,
                            text: interned,
                        },
                    );
                }
            }
        }
        for child in self.elements.children(tree.elements, at) {
            let word = match Leaf::from(self.elements.form(tree.elements, child)) {
                Leaf::Node => ShapeWord::Child {
                    field: FieldCode::NO_FIELD,
                    child: {
                        let Ok(index) = usize::try_from(u32::from(child)) else {
                            return None;
                        };
                        match classes.get(index).copied() {
                            Some(RustShapeClass::Representative(rep)) => rep,
                            Some(RustShapeClass::Unclassified) | None => return None,
                        }
                    },
                },
                Leaf::Token => match self.token_word(tree, child, symbols, numeric, buffer) {
                    Some(word) => word,
                    None => continue,
                },
            };
            let _child = self.shapes.push_key_word(key, word);
        }
        Some(())
    }
}
