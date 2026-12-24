//! Lazy contextual token merging over a live Oxc `ParserReturn`.

use super::super::schemas;
use super::super::types::{ContextRange, LexicalContext};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use oxc_ast::ast::{
    IdentifierName, JSXAttribute, JSXAttributeValue, JSXElementName, JSXIdentifier,
    JSXMemberExpressionObject, LabelIdentifier, WithClause,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::ParserReturn;
use oxc_span::Span;
use ryo_language::Offset;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};

/// Collects sorted non-overlapping contextual token refinement spans lazily when `tokens()` is called.
#[derive(Default)]
struct ContextCollector {
    /// Collected contextual spans in source order.
    ranges: Vec<ContextRange>,
}

impl ContextCollector {
    /// Record one contextual refinement span.
    #[inline]
    fn record(&mut self, span: Span, context: LexicalContext) {
        self.ranges.push(ContextRange { span, context });
    }
}

impl<'ast> Visit<'ast> for ContextCollector {
    fn visit_jsx_identifier(&mut self, it: &JSXIdentifier<'ast>) {
        self.record(it.span, LexicalContext::JsxName);
    }

    fn visit_jsx_element_name(&mut self, it: &JSXElementName<'ast>) {
        if let JSXElementName::IdentifierReference(ident) = it {
            self.record(ident.span, LexicalContext::JsxName);
        }
        walk::walk_jsx_element_name(self, it);
    }

    fn visit_jsx_member_expression_object(&mut self, it: &JSXMemberExpressionObject<'ast>) {
        if let JSXMemberExpressionObject::IdentifierReference(ident) = it {
            self.record(ident.span, LexicalContext::JsxName);
        }
        walk::walk_jsx_member_expression_object(self, it);
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'ast>) {
        if let Some(JSXAttributeValue::StringLiteral(lit)) = &it.value {
            self.record(lit.span, LexicalContext::JsxString);
        }
        walk::walk_jsx_attribute(self, it);
    }

    fn visit_with_clause(&mut self, it: &WithClause<'ast>) {
        let kw_len = u32::try_from(it.keyword.as_str().len()).unwrap_or(0);
        self.record(
            Span::new(it.span.start, it.span.start + kw_len),
            LexicalContext::ImportOptions,
        );
        walk::walk_with_clause(self, it);
    }

    fn visit_identifier_name(&mut self, it: &IdentifierName<'ast>) {
        self.record(it.span, LexicalContext::Identifier);
    }

    fn visit_label_identifier(&mut self, it: &LabelIdentifier<'ast>) {
        self.record(it.span, LexicalContext::Identifier);
    }
}

/// Resolve the active contextual refinement for a token span in O(log n) / amortized O(1).
fn context_for(ranges: &[ContextRange], cursor: &mut usize, span: Span) -> LexicalContext {
    while let Some(entry) = ranges.get(*cursor) {
        if entry.span.end <= span.start {
            *cursor += 1;
        } else {
            break;
        }
    }
    if let Some(entry) = ranges.get(*cursor)
        && entry.span.start <= span.start
        && span.end <= entry.span.end
    {
        return entry.context;
    }
    LexicalContext::Normal
}

/// Lazily merge parser tokens, hashbang, comments, and gaps into one sorted contextual vector.
pub(in super::super) fn build_tokens(
    parsed: &ParserReturn<'_>,
    source: &str,
    source_len: Offset,
) -> Vec<SyntaxToken> {
    let mut collector = ContextCollector::default();
    collector.visit_program(&parsed.program);
    collector
        .ranges
        .sort_unstable_by_key(|entry| (entry.span.start, entry.span.end));

    let limit = u32::from(source_len);
    let mut out = Vec::with_capacity(parsed.tokens.len() + parsed.program.comments.len());
    let mut tokens = parsed
        .tokens
        .iter()
        .filter(|tok| tok.start() < tok.end())
        .peekable();
    let mut trivia = parsed
        .program
        .hashbang
        .iter()
        .map(|hashbang| (hashbang.span, Kind::Extra(Extra::Hashbang)))
        .chain(parsed.program.comments.iter().map(|comment| {
            (
                comment.span,
                Kind::Token(if comment.is_line() {
                    Token::Line
                } else {
                    Token::Block
                }),
            )
        }))
        .peekable();
    let mut ctx_idx = 0_usize;
    let mut cursor = 0_u32;
    while cursor < limit {
        let next_tok = tokens.peek().map_or(limit, |tok| tok.start());
        let next_triv = trivia.peek().map_or(limit, |entry| entry.0.start);
        let (span, kind) = if cursor < next_tok.min(next_triv) {
            let (gap_span, extra) =
                schemas::gap(source, Span::new(cursor, next_tok.min(next_triv)));
            (gap_span, Kind::Extra(extra))
        } else if next_triv <= next_tok && trivia.peek().is_some() {
            let Some(entry) = trivia.next() else { break };
            entry
        } else if let Some(tok) = tokens.next() {
            let Ok(base) = schemas::token_kind(tok.kind()) else {
                continue;
            };
            let ctx = context_for(&collector.ranges, &mut ctx_idx, tok.span());
            let mapped = schemas::lexical_kind(ctx, base);
            (tok.span(), mapped)
        } else {
            break;
        };
        cursor = cursor.max(span.end);
        let significance = match kind {
            Kind::Extra(_) | Kind::Token(Token::Line | Token::Block) => TokenSignificance::Trivia,
            Kind::Node(_) | Kind::Token(_) | Kind::Pattern(_) => TokenSignificance::Significant,
        };
        out.push(SyntaxToken {
            kind: syntax_types::kind_bits(kind),
            span: schemas::byte_span(span),
            significance,
        });
    }
    out
}
