//! Node-scoped lazy contextual token merging over a live Oxc `ParserReturn`.

use super::super::schemas;
use super::super::types::{ContextRange, LexicalContext, OxcKind, OxcNode};
use super::children;
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    JSXAttributeValue, JSXElementName, JSXMemberExpressionObject, ObjectPropertyKind, PropertyKey,
};
use oxc_parser::ParserReturn;
use oxc_span::Span;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{FieldCode, Offset};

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

/// Collect contextual refinement spans directly contributed by `root` (zero subtree DFS).
fn collect_direct_contexts(root: OxcNode<'_>) -> Vec<ContextRange> {
    let mut ranges = Vec::new();
    if root.context != LexicalContext::Normal {
        ranges.push(ContextRange {
            span: Span::new(u32::from(root.span.start), u32::from(root.span.end)),
            context: root.context,
        });
    }
    if let OxcKind::Native(kind) = root.kind {
        record_node_context(kind, &mut ranges);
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

/// Collect sorted non-empty byte ranges of `node`'s direct AST children.
fn direct_child_spans(node: OxcNode<'_>, source_len: Offset) -> Vec<(u32, u32)> {
    let mut child_nodes = Vec::new();
    children::push_children(node, source_len, &mut child_nodes);
    let mut spans: Vec<(u32, u32)> = child_nodes
        .into_iter()
        .map(|child| (u32::from(child.span.start), u32::from(child.span.end)))
        .filter(|(lo, hi)| lo < hi)
        .collect();
    spans.sort_unstable_by_key(|&(lo, _)| lo);
    spans
}

/// Collect hashbang and comment trivia inside `start..end`.
fn slice_trivia(parsed: &ParserReturn<'_>, start: u32, end: u32) -> Vec<(Span, Kind)> {
    let cmt_lo = parsed
        .program
        .comments
        .partition_point(|comment| comment.span.start < start);
    let mut out = Vec::new();
    if let Some(hb) = &parsed.program.hashbang
        && hb.span.start >= start
        && hb.span.end <= end
    {
        out.push((hb.span, Kind::Extra(Extra::Hashbang)));
    }
    for comment in parsed
        .program
        .comments
        .get(cmt_lo..)
        .unwrap_or_default()
        .iter()
        .take_while(|comment| comment.span.start < end)
    {
        if comment.span.end <= end {
            let kind = Kind::Token(if comment.is_line() {
                Token::Line
            } else {
                Token::Block
            });
            out.push((comment.span, kind));
        }
    }
    out
}

/// Compute byte window where a direct operator token may appear for `node`, if any.
fn operator_window_for(node: Node, start: u32, end: u32, child_spans: &[(u32, u32)]) -> Option<(u32, u32)> {
    if matches!(node, Node::UnaryExpression | Node::UpdateExpression) {
        Some((start, end))
    } else if matches!(
        node,
        Node::BinaryExpression | Node::LogicalExpression | Node::AssignmentExpression
    ) {
        if let (Some(&(_, lhs_end)), Some(&(rhs_start, _))) =
            (child_spans.first(), child_spans.get(1))
        {
            Some((lhs_end, rhs_start))
        } else {
            None
        }
    } else {
        None
    }
}

/// Resolve the incoming `FieldCode` for one emitted direct token.
fn token_field(
    source: &str,
    span: Span,
    kind: Kind,
    operator_window: Option<(u32, u32)>,
    operator_emitted: &mut bool,
) -> FieldCode {
    if *operator_emitted || !matches!(kind, Kind::Token(Token::Keyword | Token::Punctuator)) {
        return FieldCode::NO_FIELD;
    }
    let is_paren = matches!(
        source.get(
            usize::try_from(span.start).unwrap_or(usize::MAX)
                ..usize::try_from(span.end).unwrap_or(usize::MAX),
        ),
        Some("(" | ")")
    );
    if !is_paren
        && operator_window.is_some_and(|(op_lo, op_hi)| span.start >= op_lo && span.end <= op_hi)
    {
        *operator_emitted = true;
        FieldCode::from(Field::Operator)
    } else {
        FieldCode::NO_FIELD
    }
}

/// Returns `true` when `node` is an atomic leaf production that never owns AST child nodes.
const fn is_atomic_leaf(node: OxcNode<'_>) -> bool {
    !matches!(node.kind, OxcKind::AnnotatedBinding { .. })
        && matches!(
            node.node,
            Node::Identifier
                | Node::Literal
                | Node::PrivateIdentifier
                | Node::ThisExpression
                | Node::Super
                | Node::DebuggerStatement
                | Node::TemplateElement
                | Node::JSXText
                | Node::JSXIdentifier
        )
}

/// Returns `true` when `node` can contribute direct contextual lexical overrides.
const fn has_direct_context(node: OxcNode<'_>) -> bool {
    if !matches!(node.context, LexicalContext::Normal) {
        return true;
    }
    matches!(
        node.kind,
        OxcKind::Native(
            AstKind::JSXIdentifier(_)
                | AstKind::JSXOpeningElement(_)
                | AstKind::JSXClosingElement(_)
                | AstKind::JSXMemberExpression(_)
                | AstKind::JSXAttribute(_)
                | AstKind::WithClause(_)
                | AstKind::TSImportType(_)
                | AstKind::IdentifierName(_)
                | AstKind::LabelIdentifier(_)
        )
    )
}

/// Zero-allocation fast path for atomic leaf nodes (e.g. `Identifier`, `Literal`).
fn push_leaf_tokens(
    parsed: &ParserReturn<'_>,
    node: OxcNode<'_>,
    start: u32,
    end: u32,
    out: &mut Vec<SyntaxToken>,
) {
    let tok_lo = parsed.tokens.partition_point(|tok| tok.start() < start);
    let tok_slice = parsed.tokens.get(tok_lo..).unwrap_or_default();
    let direct_ctx = if node.context != LexicalContext::Normal {
        node.context
    } else if matches!(node.kind, OxcKind::Native(AstKind::JSXIdentifier(_))) {
        LexicalContext::JsxName
    } else if matches!(
        node.kind,
        OxcKind::Native(AstKind::IdentifierName(_) | AstKind::LabelIdentifier(_))
    ) {
        LexicalContext::Identifier
    } else {
        LexicalContext::Normal
    };
    for tok in tok_slice {
        if tok.start() >= end {
            break;
        }
        if tok.start() >= tok.end() || tok.end() > end {
            continue;
        }
        let Ok(base) = schemas::token_kind(tok.kind()) else {
            continue;
        };
        let mapped = schemas::lexical_kind(direct_ctx, base);
        let significance = match mapped {
            Kind::Extra(_) | Kind::Token(Token::Line | Token::Block) => TokenSignificance::Trivia,
            Kind::Node(_) | Kind::Token(_) | Kind::Pattern(_) => TokenSignificance::Significant,
        };
        out.push(SyntaxToken {
            kind: syntax_types::kind_bits(mapped),
            field: FieldCode::NO_FIELD,
            span: schemas::byte_span(tok.span()),
            significance,
        });
    }
}

/// Advance `tok_idx` to the next non-empty token fully within `..end`.
fn advance_valid_token(tok_slice: &[oxc_parser::Token], tok_idx: &mut usize, end: u32) {
    while let Some(tok) = tok_slice.get(*tok_idx) {
        if tok.start() >= end {
            *tok_idx = tok_slice.len();
            break;
        }
        if tok.start() < tok.end() && tok.end() <= end {
            break;
        }
        *tok_idx += 1;
    }
}

/// Append direct lexical tokens, comments, and gaps owned by `node` (zero child-subtree tokens).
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

    if is_atomic_leaf(node) {
        push_leaf_tokens(parsed, node, start, end, out);
        return;
    }

    let ranges = if has_direct_context(node) {
        collect_direct_contexts(node)
    } else {
        Vec::new()
    };
    let child_spans = direct_child_spans(node, source_len);
    let operator_window = operator_window_for(node.node, start, end, &child_spans);
    let mut operator_emitted = false;
    let mut child_idx = 0_usize;

    let tok_lo = parsed.tokens.partition_point(|tok| tok.start() < start);
    let tok_slice = parsed.tokens.get(tok_lo..).unwrap_or_default();
    let mut tok_idx = 0_usize;
    let trivia_vec = if parsed.program.comments.is_empty() && parsed.program.hashbang.is_none() {
        Vec::new()
    } else {
        slice_trivia(parsed, start, end)
    };
    let mut triv_idx = 0_usize;

    let mut ctx_idx = 0_usize;
    let mut cursor = start;
    while cursor < end {
        while let Some(&(_, child_end)) = child_spans.get(child_idx) {
            if child_end <= cursor {
                child_idx += 1;
            } else {
                break;
            }
        }
        if let Some(&(child_start, child_end)) = child_spans.get(child_idx)
            && cursor >= child_start
            && cursor < child_end
        {
            cursor = child_end;
            tok_idx += tok_slice
                .get(tok_idx..)
                .unwrap_or_default()
                .partition_point(|tok| tok.start() < cursor);
            triv_idx += trivia_vec
                .get(triv_idx..)
                .unwrap_or_default()
                .partition_point(|entry| entry.0.start < cursor);
            continue;
        }
        advance_valid_token(tok_slice, &mut tok_idx, end);
        let limit = child_spans
            .get(child_idx)
            .map_or(end, |&(child_start, _)| child_start.min(end));
        let next_tok = tok_slice
            .get(tok_idx)
            .map_or(limit, |tok| tok.start().min(limit));
        let next_triv = trivia_vec
            .get(triv_idx)
            .map_or(limit, |entry| entry.0.start.min(limit));
        let (span, kind) = if cursor < next_tok.min(next_triv) {
            let (gap_span, extra) =
                schemas::gap(source, Span::new(cursor, next_tok.min(next_triv)));
            (gap_span, Kind::Extra(extra))
        } else if next_triv <= next_tok
            && let Some(&entry) = trivia_vec.get(triv_idx)
            && entry.0.start < limit
        {
            triv_idx += 1;
            entry
        } else if let Some(tok) = tok_slice.get(tok_idx)
            && tok.start() < limit
        {
            tok_idx += 1;
            let Ok(base) = schemas::token_kind(tok.kind()) else {
                continue;
            };
            let ctx = context_for(&ranges, &mut ctx_idx, tok.span());
            let mapped = schemas::lexical_kind(ctx, base);
            (tok.span(), mapped)
        } else {
            cursor = limit;
            continue;
        };
        cursor = cursor.max(span.end);
        let significance = match kind {
            Kind::Extra(_) | Kind::Token(Token::Line | Token::Block) => TokenSignificance::Trivia,
            Kind::Node(_) | Kind::Token(_) | Kind::Pattern(_) => TokenSignificance::Significant,
        };
        let field = token_field(source, span, kind, operator_window, &mut operator_emitted);
        out.push(SyntaxToken {
            kind: syntax_types::kind_bits(kind),
            field,
            span: schemas::byte_span(span),
            significance,
        });
    }
}
