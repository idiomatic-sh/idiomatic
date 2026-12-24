//! Node-scoped lazy contextual token merging over a live Oxc `ParserReturn`.

use super::super::schemas;
use super::super::types::{ContextRange, LexicalContext, OxcKind, OxcNode};
use super::children;
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    JSXAttributeValue, JSXElementName, JSXMemberExpressionObject, ObjectPropertyKind, PropertyKey,
};
use oxc_parser::ParserReturn;
use oxc_span::Span;
use ryo_language::Offset;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};

/// Keyword key marking TypeScript `import("...", { with: ... })` options.
const IMPORT_OPTIONS_KEY: &str = "with";

/// Priority rank so `ImportOptions` overrides generic `Identifier` on the same byte span.
const fn context_rank(context: LexicalContext) -> u8 {
    match context {
        LexicalContext::ImportOptions => 0,
        LexicalContext::JsxName => 1,
        LexicalContext::JsxString => 2,
        LexicalContext::Identifier => 3,
        LexicalContext::Normal => 4,
    }
}

/// Collect contextual refinement spans ONLY inside `root`'s subtree (never the whole file).
fn collect_subtree_contexts(root: OxcNode<'_>, source_len: Offset) -> Vec<ContextRange> {
    let mut ranges = Vec::new();
    let mut stack = vec![root];
    let mut scratch = Vec::new();

    while let Some(current) = stack.pop() {
        if let OxcKind::Native(kind) = current.kind {
            record_node_context(kind, &mut ranges);
        }
        scratch.clear();
        children::push_children(current, source_len, &mut scratch);
        for child in scratch.iter().rev().copied() {
            stack.push(child);
        }
    }
    ranges.sort_unstable_by_key(|entry| {
        (
            entry.span.start,
            entry.span.end,
            context_rank(entry.context),
        )
    });
    ranges
}

/// Record any contextual lexical overrides contributed directly by `kind`.
fn record_node_context(kind: AstKind<'_>, ranges: &mut Vec<ContextRange>) {
    if let AstKind::JSXIdentifier(it) = kind {
        ranges.push(ContextRange {
            span: it.span,
            context: LexicalContext::JsxName,
        });
    } else if let AstKind::JSXOpeningElement(it) = kind {
        if let JSXElementName::IdentifierReference(ident) = &it.name {
            ranges.push(ContextRange {
                span: ident.span,
                context: LexicalContext::JsxName,
            });
        }
    } else if let AstKind::JSXClosingElement(it) = kind {
        if let JSXElementName::IdentifierReference(ident) = &it.name {
            ranges.push(ContextRange {
                span: ident.span,
                context: LexicalContext::JsxName,
            });
        }
    } else if let AstKind::JSXMemberExpression(it) = kind {
        if let JSXMemberExpressionObject::IdentifierReference(ident) = &it.object {
            ranges.push(ContextRange {
                span: ident.span,
                context: LexicalContext::JsxName,
            });
        }
    } else if let AstKind::JSXAttribute(it) = kind {
        if let Some(JSXAttributeValue::StringLiteral(lit)) = &it.value {
            ranges.push(ContextRange {
                span: lit.span,
                context: LexicalContext::JsxString,
            });
        }
    } else if let AstKind::WithClause(it) = kind {
        let kw_len = u32::try_from(it.keyword.as_str().len()).unwrap_or(0);
        ranges.push(ContextRange {
            span: Span::new(it.span.start, it.span.start + kw_len),
            context: LexicalContext::ImportOptions,
        });
    } else if let AstKind::TSImportType(it) = kind {
        if let Some(opts) = &it.options {
            for prop in &opts.properties {
                if let ObjectPropertyKind::ObjectProperty(entry) = prop
                    && let PropertyKey::StaticIdentifier(ident) = &entry.key
                    && ident.name == IMPORT_OPTIONS_KEY
                {
                    ranges.push(ContextRange {
                        span: ident.span,
                        context: LexicalContext::ImportOptions,
                    });
                }
            }
        }
    } else if let AstKind::IdentifierName(it) = kind {
        ranges.push(ContextRange {
            span: it.span,
            context: LexicalContext::Identifier,
        });
    } else if let AstKind::LabelIdentifier(it) = kind {
        ranges.push(ContextRange {
            span: it.span,
            context: LexicalContext::Identifier,
        });
    } else {
        // Other AST kinds do not override base lexical token classification.
    }
}

/// Resolve the active contextual refinement for a token span.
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

/// Append contextual tokens, comments, and gaps inside `node`'s span ONLY into `out`.
pub(in super::super) fn push_node_tokens(
    parsed: &ParserReturn<'_>,
    source: &str,
    source_len: Offset,
    node: OxcNode<'_>,
    out: &mut Vec<SyntaxToken>,
) {
    let start = u32::from(node.span.start);
    let end = u32::from(node.span.end).min(u32::from(source_len));
    if start >= end {
        return;
    }

    let ranges = collect_subtree_contexts(node, source_len);

    let tok_lo = parsed.tokens.partition_point(|tok| tok.start() < start);
    let mut tokens = parsed
        .tokens
        .get(tok_lo..)
        .unwrap_or_default()
        .iter()
        .take_while(|tok| tok.start() < end)
        .filter(|tok| tok.start() < tok.end() && tok.end() <= end)
        .peekable();

    let cmt_lo = parsed
        .program
        .comments
        .partition_point(|comment| comment.span.start < start);
    let hashbang = parsed
        .program
        .hashbang
        .iter()
        .filter(|hb| hb.span.start >= start && hb.span.end <= end)
        .map(|hb| (hb.span, Kind::Extra(Extra::Hashbang)));
    let comments = parsed
        .program
        .comments
        .get(cmt_lo..)
        .unwrap_or_default()
        .iter()
        .take_while(|comment| comment.span.start < end)
        .filter(|comment| comment.span.end <= end)
        .map(|comment| {
            (
                comment.span,
                Kind::Token(if comment.is_line() {
                    Token::Line
                } else {
                    Token::Block
                }),
            )
        });
    let mut trivia = hashbang.chain(comments).peekable();

    let mut ctx_idx = 0_usize;
    let mut cursor = start;
    while cursor < end {
        let next_tok = tokens.peek().map_or(end, |tok| tok.start());
        let next_triv = trivia.peek().map_or(end, |entry| entry.0.start);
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
            let ctx = context_for(&ranges, &mut ctx_idx, tok.span());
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
}
