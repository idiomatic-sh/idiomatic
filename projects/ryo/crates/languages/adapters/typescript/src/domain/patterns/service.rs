//! Implementation of `Patterns`: reads embedded regular-expression pattern nodes from the file tree.

use super::constants::{BODY, MAX, MIN};
use super::interface::Patterns;
use super::types::PatternRole;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax::constants::PATTERN_VALUE;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Flag, Integer, NameText, Position, Symbol};

/// Stateless service implementing `Patterns`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PatternsService;

impl Patterns for PatternsService {
    fn carrier(&self, tree: &TypeScriptFile<'_>, at: Position) -> Position {
        let mut current = at;
        loop {
            let above = SyntaxReadingService.parent(tree, current);
            if above == current
                || !matches!(SyntaxReadingService.kind(tree, above), Kind::Pattern(_))
            {
                return above;
            }
            current = above;
        }
    }

    fn value(&self, tree: &TypeScriptFile<'_>, at: Position) -> Integer {
        let Some(text) = SyntaxReadingService.property_of(tree, at, PATTERN_VALUE) else {
            return Integer::from(0_i64);
        };
        let Ok(number) = <&str>::from(text).parse::<i64>() else {
            return Integer::from(0_i64);
        };
        Integer::from(number)
    }

    fn text(&self, tree: &TypeScriptFile<'_>, symbols: &mut WordSink<'_>, at: Position) -> Symbol {
        let text = SyntaxReadingService.written(tree, at);
        SyntaxReadingService.derived(symbols, text)
    }

    fn nested(&self, tree: &TypeScriptFile<'_>, at: Position) -> Flag {
        let above = SyntaxReadingService.parent(tree, at);
        if above != at && matches!(SyntaxReadingService.kind(tree, above), Kind::Pattern(_)) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn role(&self, tree: &TypeScriptFile<'_>, at: Position) -> PatternRole {
        if SyntaxReadingService.kind(tree, SyntaxReadingService.parent(tree, at))
            == Kind::Pattern(PatternNode::CharacterClassRange)
        {
            if u32::from(SyntaxReadingService.ordinal_of(tree, at)) == 0 {
                PatternRole::Min
            } else {
                PatternRole::Max
            }
        } else {
            PatternRole::Body
        }
    }

    fn field(&self, tree: &TypeScriptFile<'_>, symbols: &mut WordSink<'_>, at: Position) -> Symbol {
        let name = match self.role(tree, at) {
            PatternRole::Body => BODY,
            PatternRole::Min => MIN,
            PatternRole::Max => MAX,
        };
        SyntaxReadingService.derived(symbols, NameText::from(name))
    }
}
