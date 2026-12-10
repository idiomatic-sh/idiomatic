//! Implementation of `Shapes`: bottom-up expression-shape equivalence classes over `ShapeIndex`.

use super::interface::RustShapes;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::numeric_literals::constants::{NUMERIC_KIND, NUMERIC_SUFFIX, NUMERIC_VALUE};
use crate::domain::syntax::service::{is_token, kind};
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::{
    Decoded as _, DecodedService, DecodedText, ElementReads as _, ElementReadsService, NO_FIELD,
    NameText, Position, PreparedShapes, ShapeClass, ShapeClasses, ShapeExtent, ShapeKey, ShapeStep,
    ShapeWord, Shapes as _, ShapesService as LanguageShapesService, SymbolTable as _,
    SymbolTableService, Symbols, Tree,
};

/// Stateless service implementing `Shapes`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RustShapesService;

impl RustShapes for RustShapesService {
    fn prepare<'a>(
        &self,
        tree: &Tree<'_>,
        indexes: &'a ReadIndexes,
        symbols: &mut Symbols,
    ) -> Option<ShapeClasses<'a>> {
        match LanguageShapesService.prepare_shapes(
            &indexes.shapes,
            tree.elements,
            ShapeExtent::OwnTree,
            |at, built| match parenthesized(tree, at) {
                Some(inner) => ShapeStep::SameAs(inner),
                None => match key(tree, at, symbols, built) {
                    Some(()) => ShapeStep::Built,
                    None => ShapeStep::Unbuilt,
                },
            },
        ) {
            PreparedShapes::Ready(classes) => Some(classes),
            PreparedShapes::IncompleteSyntax | PreparedShapes::Partial => None,
        }
    }
}

/// The word a token adds to its node's key.
fn token_word(
    tree: &Tree<'_>,
    at: Position,
    symbols: &mut Symbols,
    numeric: Option<NameText<'_>>,
) -> Option<ShapeWord> {
    match kind(tree, at) {
        Kind::Token(Token::Whitespace | Token::Newline | Token::Comment)
        | Kind::Extra(_)
        | Kind::Node(_) => None,
        Kind::Token(Token::IntNumber | Token::FloatNumber) if numeric.is_some() => None,
        Kind::Token(_) => Some(ShapeWord::Token {
            kind: ElementReadsService.kind_at(tree.elements, at),
            text: match DecodedService.decoded_at(tree.elements, at) {
                DecodedText::Text(decoded) => {
                    SymbolTableService.intern_derived(symbols, tree.source, decoded)
                }
                DecodedText::Unrecorded | DecodedText::NotUtf8 => {
                    ElementReadsService.text_at(tree.elements, at)
                }
            },
        }),
    }
}

/// The one node a parenthesized expression, pattern, or type holds.
fn parenthesized(tree: &Tree<'_>, at: Position) -> Option<Position> {
    if !matches!(
        kind(tree, at),
        Kind::Node(Node::ParenExpr | Node::ParenPat | Node::ParenType)
    ) {
        return None;
    }
    let mut held = ElementReadsService
        .children(tree.elements, at)
        .filter(|child| is_token(tree, *child) == Leaf::Node);
    match (held.next(), held.next()) {
        (Some(only), None) => Some(only),
        (Some(_), Some(_)) | (None, _) => None,
    }
}

/// Builds the structural key of the node at `at` from its children's classes.
fn key(tree: &Tree<'_>, at: Position, symbols: &mut Symbols, key: &mut ShapeKey<'_>) -> Option<()> {
    LanguageShapesService.push_shape_word(
        key,
        ShapeWord::Kind(ElementReadsService.kind_at(tree.elements, at)),
    );
    for property in [NUMERIC_KIND, NUMERIC_VALUE, NUMERIC_SUFFIX] {
        if let DecodedText::Text(value) = DecodedService.property_at(tree.elements, at, property) {
            let interned = SymbolTableService.intern_derived(symbols, tree.source, value);
            LanguageShapesService.push_shape_word(
                key,
                ShapeWord::Property {
                    property,
                    text: interned,
                },
            );
        }
    }
    let numeric = match DecodedService.property_at(tree.elements, at, NUMERIC_VALUE) {
        DecodedText::Text(text) => Some(text),
        DecodedText::Unrecorded | DecodedText::NotUtf8 => None,
    };
    for child in ElementReadsService.children(tree.elements, at) {
        let word = match is_token(tree, child) {
            Leaf::Node => match LanguageShapesService.child_class(key, child) {
                ShapeClass::Class(class) => ShapeWord::Child {
                    field: NO_FIELD,
                    child: class,
                },
                ShapeClass::Unclassed => return None,
            },
            Leaf::Token => match token_word(tree, child, symbols, numeric) {
                Some(word) => word,
                None => continue,
            },
        };
        LanguageShapesService.push_shape_word(key, word);
    }
    Some(())
}
