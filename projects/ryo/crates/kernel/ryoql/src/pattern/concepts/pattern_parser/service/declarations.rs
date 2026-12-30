//! Parser for `pattern`, `step`, and `const` declaration bodies.

use super::super::types::{ParseStream, ParsedDeclarationBody};
use crate::pattern::schema::{DeclarationKind, Punctuation};
use crate::pattern::types::{ConstDefinition, PatternDefinition, StepDefinition};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, WordText};

impl<T> ParseStream<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Parse the `= <body...>` tail of one `pattern`, `step`, or `const` declaration.
    pub(super) fn parse_declaration_body(
        &mut self,
        decl_kind: DeclarationKind,
        name: WordText,
    ) -> Result<ParsedDeclarationBody, ByteOffset> {
        self.consume_mark(Punctuation('='))?;
        match decl_kind {
            DeclarationKind::Pattern => {
                let first = self.parse_pattern_tree()?;
                let alternatives = if self.consume_mark(Punctuation('|')).is_ok() {
                    let mut items = Vec::with_capacity(2);
                    items.push(self.parse_pattern_tree()?);
                    while self.consume_mark(Punctuation('|')).is_ok() {
                        items.push(self.parse_pattern_tree()?);
                    }
                    items
                } else {
                    Vec::new()
                };
                Ok(ParsedDeclarationBody::Pattern(PatternDefinition {
                    name,
                    body: first,
                    alternatives,
                }))
            }
            DeclarationKind::Step => {
                let first_branch = self.parse_step_branch()?;
                let alternatives = if self.consume_mark(Punctuation('|')).is_ok() {
                    let mut items = Vec::with_capacity(2);
                    items.push(self.parse_step_branch()?);
                    while self.consume_mark(Punctuation('|')).is_ok() {
                        items.push(self.parse_step_branch()?);
                    }
                    items
                } else {
                    Vec::new()
                };
                Ok(ParsedDeclarationBody::Step(StepDefinition {
                    name,
                    first_branch,
                    alternatives,
                }))
            }
            DeclarationKind::Const => {
                let value = self.parse_const_value()?;
                Ok(ParsedDeclarationBody::Const(ConstDefinition {
                    name,
                    value,
                }))
            }
        }
    }
}
