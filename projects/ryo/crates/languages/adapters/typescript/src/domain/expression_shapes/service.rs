//! Implementation of `ExpressionShapes`: emits TypeScript structural shape words into a `ShapeKeyBuffer`.

use super::interface::ExpressionShapes;
use super::types::{KeyCompleteness, ShapeKeyBuffer};
use crate::domain::fields::constants::PARENTHESES;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::{KeyWordPush, Keys as _, KeysService, NO_FIELD, NameText, Position, ShapeWord};

/// Stateless service implementing `ExpressionShapes`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ExpressionShapesService;

/// Appends one shape word into `key`, marking partial completeness if index capacity is reached.
fn push_word(key: &mut ShapeKeyBuffer<'_>, word: ShapeWord) {
    if KeysService.push_key_word(key.index, word) == KeyWordPush::IndexPartial {
        key.completeness = KeyCompleteness::Partial;
    }
}

/// Looks up the equivalence class already assigned to `child`.
fn class_of(key: &ShapeKeyBuffer<'_>, child: Position) -> Option<Position> {
    let Ok(slot) = usize::try_from(u32::from(child)) else {
        return None;
    };
    match key.classes.get(slot)? {
        ryo_language::StructuralKeySlot::Class(pos) => Some(*pos),
        ryo_language::StructuralKeySlot::Skipped => None,
    }
}

/// Shape word contributed by a token, or `None` for comments, gaps, parentheses, or redundant numeric digits.
fn token_word(
    tree: &TypeScriptFile<'_>,
    at: Position,
    symbols: &mut WordSink<'_>,
    numeric: Option<NameText<'_>>,
) -> Option<ShapeWord> {
    match SyntaxReadingService.kind(tree, at) {
        Kind::Token(Token::Line | Token::Block)
        | Kind::Extra(_)
        | Kind::Node(_)
        | Kind::Pattern(_) => None,
        Kind::Token(Token::Numeric) if numeric.is_some() => None,
        Kind::Token(Token::Punctuator)
            if PARENTHESES
                .iter()
                .any(|marker| marker.0 == NameFactsService.text(tree, at).0) =>
        {
            None
        }
        Kind::Token(_) => Some(ShapeWord::Token {
            kind: SyntaxReadingService.kind_bits(tree, at),
            text: match SyntaxReadingService.decoded_of(tree, at) {
                Some(decoded) => SyntaxReadingService.derived(symbols, decoded),
                None => SyntaxReadingService.spelling(tree, symbols, at),
            },
        }),
    }
}

impl ExpressionShapes for ExpressionShapesService {
    fn words(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
        symbols: &mut WordSink<'_>,
        key: &mut ShapeKeyBuffer<'_>,
    ) -> Option<()> {
        push_word(
            key,
            ShapeWord::Kind(SyntaxReadingService.kind_bits(tree, at)),
        );
        let numeric = SyntaxReadingService.property_of(tree, at, NUMERIC_VALUE);
        for property in [NUMERIC_KIND, NUMERIC_VALUE] {
            if let Some(raw) = SyntaxReadingService.property_of(tree, at, property) {
                let text = SyntaxReadingService.derived(symbols, raw);
                push_word(key, ShapeWord::Property { property, text });
            }
        }
        for child in SyntaxReadingService.children(tree, at) {
            let word = match SyntaxReadingService.is_token(tree, child) {
                Leaf::Node => ShapeWord::Child {
                    field: NO_FIELD,
                    child: class_of(key, child)?,
                },
                Leaf::Token => match token_word(tree, child, symbols, numeric) {
                    Some(word) => word,
                    None => continue,
                },
            };
            push_word(key, word);
        }
        Some(())
    }
}
