//! Implementation of `Patterns`: reads lazily parsed regular-expression pattern elements.

use super::constants::{BODY, MAX, MIN};
use super::interface::Patterns;
use super::types::PatternRole;
use crate::domain::file_view::types::{PatternElementFact, PatternParentKind, TypeScriptFile};
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{NameText, Symbol};

/// Stateless service implementing `Patterns`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PatternsService;

impl Patterns for PatternsService {
    fn text(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        element: &PatternElementFact,
    ) -> Symbol {
        SyntaxReadingService.derived(
            symbols,
            tree.source.row_text(element.span.start, element.span.end),
        )
    }

    fn role(&self, element: &PatternElementFact) -> PatternRole {
        if element.parent_kind == PatternParentKind::Range {
            if u32::from(element.ordinal) == 0_u32 {
                PatternRole::Min
            } else {
                PatternRole::Max
            }
        } else {
            PatternRole::Body
        }
    }

    fn field(&self, symbols: &mut WordSink<'_>, element: &PatternElementFact) -> Symbol {
        let name = match self.role(element) {
            PatternRole::Body => BODY,
            PatternRole::Min => MIN,
            PatternRole::Max => MAX,
        };
        SyntaxReadingService.derived(symbols, NameText::from(name))
    }
}
