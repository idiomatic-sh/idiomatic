//! Implementation of `Shapes`: bottom-up expression-shape equivalence classes over `ShapeIndex`.

use super::interface::RustShapes;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_SUFFIX, NUMERIC_VALUE};
use crate::domain::syntax::interface::Syntax;
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::{
    Decoded, DecodedText, ElementReads, NO_FIELD, NameText, Position, PreparedShapes, ShapeClass,
    ShapeClasses, ShapeExtent, ShapeKey, ShapeStep, ShapeWord, Shapes, SymbolTable, Symbols, Tree,
};

/// Prepares structural classes for each requested file.
#[derive(Debug)]
pub(crate) struct RustShapesService<I, E, D, T, S, G> {
    /// Read the typed syntax elements.
    elements: E,
    /// Decode token properties.
    decoded: D,
    /// Intern derived words.
    symbols: T,
    /// Encode the structure of each node.
    worker: S,
    /// The same grammar that encoded the syntax tree.
    grammar: G,
    /// The measuring kit selected at link time.
    instruments: I,
}

impl<I: ryo_language::Instruments, E, D, T, S, G> RustShapesService<I, E, D, T, S, G> {
    /// Binds the provider's kit for all shape requests.
    #[must_use = "returns the shape reader"]
    pub(crate) const fn new(
        elements: E,
        decoded: D,
        symbols: T,
        worker: S,
        grammar: G,
        instruments: I,
    ) -> Self {
        Self {
            elements,
            decoded,
            symbols,
            worker,
            grammar,
            instruments,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    E: ElementReads,
    D: Decoded,
    T: SymbolTable,
    S: Shapes,
    G: Syntax,
> RustShapes for RustShapesService<I, E, D, T, S, G>
{
    fn shape_class_at(&self, classes: &ShapeClasses<'_>, at: Position) -> ShapeClass {
        self.worker.shape_class_at(classes, at)
    }

    fn prepare<'a>(
        &self,
        tree: &Tree<'_>,
        indexes: &'a ReadIndexes,
        symbols: &mut Symbols,
    ) -> Option<ShapeClasses<'a>> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RustShapesService.prepare)
            )));
        let classes = match self.worker.prepare_shapes(
            &indexes.shapes,
            tree.elements,
            ShapeExtent::OwnTree,
            |at, built| match self.parenthesized(tree, at) {
                Some(inner) => ShapeStep::SameAs(inner),
                None => match self.key(tree, at, symbols, built) {
                    Some(()) => ShapeStep::Built,
                    None => ShapeStep::Unbuilt,
                },
            },
        ) {
            PreparedShapes::Ready(classes) => Some(classes),
            PreparedShapes::IncompleteSyntax | PreparedShapes::Partial => None,
        };
        self.instruments.leave(mark, &[]);
        classes
    }
}

impl<
    I: ryo_language::Instruments,
    E: ElementReads,
    D: Decoded,
    T: SymbolTable,
    S: Shapes,
    G: Syntax,
> RustShapesService<I, E, D, T, S, G>
{
    /// The word a token adds to its node's key.
    fn token_word(
        &self,
        tree: &Tree<'_>,
        at: Position,
        symbols: &mut Symbols,
        numeric: Option<NameText<'_>>,
    ) -> Option<ShapeWord> {
        match self.grammar.kind(self.elements.kind_at(tree.elements, at)) {
            Kind::Token(Token::Whitespace | Token::Newline | Token::Comment)
            | Kind::Extra(_)
            | Kind::Node(_) => None,
            Kind::Token(Token::IntNumber | Token::FloatNumber) if numeric.is_some() => None,
            Kind::Token(_) => Some(ShapeWord::Token {
                kind: self.elements.kind_at(tree.elements, at),
                text: match self.decoded.decoded_at(tree.elements, at) {
                    DecodedText::Text(decoded) => {
                        self.symbols.intern_derived(symbols, tree.source, decoded)
                    }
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
            self.grammar.kind(self.elements.kind_at(tree.elements, at)),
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
        self.worker.push_shape_word(
            key,
            ShapeWord::Kind(self.elements.kind_at(tree.elements, at)),
        );
        for property in [NUMERIC_KIND, NUMERIC_VALUE, NUMERIC_SUFFIX] {
            if let DecodedText::Text(value) = self.decoded.property_at(tree.elements, at, property)
            {
                let interned = self.symbols.intern_derived(symbols, tree.source, value);
                self.worker.push_shape_word(
                    key,
                    ShapeWord::Property {
                        property,
                        text: interned,
                    },
                );
            }
        }
        let numeric = match self.decoded.property_at(tree.elements, at, NUMERIC_VALUE) {
            DecodedText::Text(text) => Some(text),
            DecodedText::Unrecorded | DecodedText::NotUtf8 => None,
        };
        for child in self.elements.children(tree.elements, at) {
            let word = match Leaf::from(self.elements.flags_at(tree.elements, child)) {
                Leaf::Node => match self.worker.child_class(key, child) {
                    ShapeClass::Class(class) => ShapeWord::Child {
                        field: NO_FIELD,
                        child: class,
                    },
                    ShapeClass::Unclassed => return None,
                },
                Leaf::Token => match self.token_word(tree, child, symbols, numeric) {
                    Some(word) => word,
                    None => continue,
                },
            };
            self.worker.push_shape_word(key, word);
        }
        Some(())
    }
}
