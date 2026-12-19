//! Implementation of `Shapes`: bottom-up expression-shape equivalence classes over `ShapeIndex`.
use super::interface::StructuralKeysServicePort;

use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NUMERIC_KIND;
use crate::domain::syntax::constants::NUMERIC_SUFFIX;
use crate::domain::syntax::constants::NUMERIC_VALUE;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Leaf;
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;

use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::DecodedText;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::keys::types::ShapeWord;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort;

use ryo_language::author::concepts::shapes::types::ShapeClass;

use ryo_language::author::concepts::shapes::types::ShapeKey;
use ryo_language::author::concepts::shapes::types::ShapeStep;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;

/// Prepares structural classes for each requested file.
#[derive(Debug)]
pub(super) struct StructuralKeysService<I, E, D, T, S> {
    /// Read the typed syntax elements.
    elements: E,
    /// Decode token properties.
    decoded: D,
    /// Intern derived words.
    intern: T,
    /// Encode the structure of each node.
    shapes: S,
    /// The measuring kit selected at link time.
    instruments: I,
}

impl<I: Instruments, E, D, T, S> StructuralKeysService<I, E, D, T, S> {
    /// Binds the provider's kit for all shape requests.
    #[must_use = "returns the shape reader"]
    pub(super) const fn new(elements: E, decoded: D, intern: T, shapes: S, instruments: I) -> Self {
        Self {
            elements,
            decoded,
            intern,
            shapes,
            instruments,
        }
    }
}

impl<
    I: Instruments,
    E: ElementReads,
    D: Decoded,
    T: Fn(&mut Symbols, ByteSlice<'_>, NameText<'_>) -> Symbol,
    S: ShapesServicePort,
> StructuralKeysServicePort for StructuralKeysService<I, E, D, T, S>
{
    fn build(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        at: Position,
        key: &mut ShapeKey<'_>,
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
                None => match self.key(tree, at, symbols, key) {
                    Some(()) => ShapeStep::Built,
                    None => ShapeStep::Unbuilt,
                },
            },
        )
    }
}
impl<
    I: Instruments,
    E: ElementReads,
    D: Decoded,
    T: Fn(&mut Symbols, ByteSlice<'_>, NameText<'_>) -> Symbol,
    S: ShapesServicePort,
> StructuralKeysService<I, E, D, T, S>
{
    /// The word a token adds to its node's key.
    fn token_word(
        &self,
        tree: &Tree<'_>,
        at: Position,
        symbols: &mut Symbols,
        numeric: Option<NameText<'_>>,
    ) -> Option<ShapeWord> {
        let bits = self.elements.kind_at(tree.elements, at);
        match syntax_types::kind_of(bits) {
            Kind::Token(Token::Whitespace | Token::Newline | Token::Comment)
            | Kind::Extra(_)
            | Kind::Node(_) => None,
            Kind::Token(Token::IntNumber | Token::FloatNumber) if numeric.is_some() => None,
            Kind::Token(_) => Some(ShapeWord::Token {
                kind: bits,
                text: match self.decoded.decoded_at(tree.elements, at) {
                    DecodedText::Text(decoded) => (self.intern)(symbols, tree.source, decoded),
                    DecodedText::Unrecorded | DecodedText::NotUtf8 => {
                        self.elements.text_at(tree.elements, at)
                    }
                },
            }),
        }
    }

    /// The one node a parenthesized expression, pattern, or type holds.
    fn parenthesized(&self, tree: &Tree<'_>, at: Position) -> Option<Position> {
        if !matches!(
            syntax_types::kind_of(self.elements.kind_at(tree.elements, at)),
            Kind::Node(Node::ParenExpr | Node::ParenPat | Node::ParenType)
        ) {
            return None;
        }
        let mut held = self.elements.children(tree.elements, at).filter(|child| {
            Leaf::from(self.elements.flags_at(tree.elements, *child)) == Leaf::Node
        });
        match (held.next(), held.next()) {
            (Some(only), None) => Some(only),
            (Some(_), Some(_)) | (None, _) => None,
        }
    }

    /// Builds the structural key of the node at `at` from its children's classes.
    fn key(
        &self,
        tree: &Tree<'_>,
        at: Position,
        symbols: &mut Symbols,
        key: &mut ShapeKey<'_>,
    ) -> Option<()> {
        let bits = self.elements.kind_at(tree.elements, at);
        self.shapes.push_shape_word(key, ShapeWord::Kind(bits));
        let mut numeric = None;
        if syntax_types::kind_of(bits) == Kind::Node(Node::Literal) {
            for property in [NUMERIC_KIND, NUMERIC_VALUE, NUMERIC_SUFFIX] {
                if let DecodedText::Text(value) =
                    self.decoded.property_at(tree.elements, at, property)
                {
                    if property == NUMERIC_VALUE {
                        numeric = Some(value);
                    }
                    let interned = (self.intern)(symbols, tree.source, value);
                    self.shapes.push_shape_word(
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
            let word = match Leaf::from(self.elements.flags_at(tree.elements, child)) {
                Leaf::Node => match self.shapes.child_class(key, child) {
                    ShapeClass::Class(class) => ShapeWord::Child {
                        field: FieldCode::NO_FIELD,
                        child: class,
                    },
                    ShapeClass::Unclassed => return None,
                },
                Leaf::Token => match self.token_word(tree, child, symbols, numeric) {
                    Some(word) => word,
                    None => continue,
                },
            };
            self.shapes.push_shape_word(key, word);
        }
        Some(())
    }
}
