//! Node-scoped lazy contextual token merging over a live Oxc `ParserReturn`.

use super::super::constants::{IMPORT_OPTIONS_KEY, PAREN_CLOSE, PAREN_OPEN};
use super::super::schemas;
use super::super::types::{
    AngleMode, BytePos, ContextRange, ContextRank, GapToken, LexicalContext, OperatorEmitted,
    OperatorWindow, OxcKind, OxcNode, OxcSpanBounds, SourceText, TokenScratch, TriviaEntry,
};
use super::{children, tokens_scan};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrayExpressionElement, BindingPattern, JSXAttributeValue, JSXElementName,
    JSXMemberExpressionObject, ObjectPropertyKind, PropertyKey,
};
use oxc_parser::ParserReturn;
use oxc_span::{GetSpan as _, Span};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{Count, FieldCode, Flag, KindBits, Offset};

/// Priority rank so `ImportOptions` overrides generic `Identifier` on the same byte span.
const fn context_rank(context: LexicalContext) -> ContextRank {
    ContextRank(match context {
        LexicalContext::ImportOptions => 0,
        LexicalContext::JsxName => 1,
        LexicalContext::JsxString => 2,
        LexicalContext::Identifier => 3,
        LexicalContext::Normal => 4,
    })
}

/// Collect contextual refinement spans directly contributed by `root` into `ranges` (zero subtree DFS).
fn collect_direct_contexts(root: OxcNode<'_>, ranges: &mut Vec<ContextRange>) {
    ranges.clear();
    if root.context != LexicalContext::Normal {
        ranges.push(ContextRange {
            span: Span::new(u32::from(root.span.start), u32::from(root.span.end)),
            context: root.context,
        });
    }
    if let OxcKind::Native(kind) = root.kind {
        record_node_context(kind, ranges);
    }
    if ranges.len() > 1 {
        ranges.sort_unstable_by_key(|entry| {
            (
                entry.span.start,
                entry.span.end,
                context_rank(entry.context),
            )
        });
    }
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
fn context_for(ranges: &[ContextRange], cursor: &mut Count, span: Span) -> LexicalContext {
    while let Some(entry) = ranges.get(cursor.0) {
        if entry.span.end <= span.start {
            cursor.0 += 1;
        } else {
            break;
        }
    }
    if let Some(entry) = ranges.get(cursor.0)
        && entry.span.start <= span.start
        && span.end <= entry.span.end
    {
        return entry.context;
    }
    LexicalContext::Normal
}

/// Populate `scratch.child_spans` with sorted non-empty byte ranges of `node`'s direct AST children.
fn fill_direct_child_spans<'ast>(
    node: OxcNode<'ast>,
    source_len: Offset,
    scratch: &mut TokenScratch<'ast>,
) {
    scratch.child_spans.clear();
    if let OxcKind::Native(AstKind::ArrayExpression(arr)) = node.kind {
        for elem in &arr.elements {
            if !matches!(elem, ArrayExpressionElement::Elision(_)) {
                let sp = elem.span();
                if sp.start < sp.end {
                    scratch.child_spans.push(OxcSpanBounds {
                        start: BytePos(sp.start),
                        end: BytePos(sp.end),
                    });
                }
            }
        }
        return;
    }
    scratch.child_nodes.clear();
    children::push_children(node, source_len, &mut scratch.child_nodes);
    for child in &scratch.child_nodes {
        let lo = u32::from(child.span.start);
        let hi = u32::from(child.span.end);
        if lo < hi {
            scratch.child_spans.push(OxcSpanBounds {
                start: BytePos(lo),
                end: BytePos(hi),
            });
        }
    }
    if scratch.child_spans.len() > 1 {
        scratch.child_spans.sort_unstable_by_key(|entry| entry.start);
    }
}

/// Collect hashbang and comment trivia inside `bounds` into `out`.
fn slice_trivia(parsed: &ParserReturn<'_>, bounds: OxcSpanBounds, out: &mut Vec<TriviaEntry>) {
    out.clear();
    let start = bounds.start.0;
    let end = bounds.end.0;
    let cmt_lo = parsed
        .program
        .comments
        .partition_point(|comment| comment.span.start < start);
    if let Some(hb) = &parsed.program.hashbang
        && hb.span.start >= start
        && hb.span.end <= end
    {
        out.push(TriviaEntry {
            span: hb.span,
            kind: Kind::Extra(Extra::Hashbang),
        });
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
            out.push(TriviaEntry {
                span: comment.span,
                kind,
            });
        }
    }
}

/// Compute byte window where a direct operator token may appear for `node`, if any.
fn operator_window_for(
    node: Node,
    bounds: OxcSpanBounds,
    child_spans: &[OxcSpanBounds],
) -> OperatorWindow {
    if matches!(node, Node::UnaryExpression | Node::UpdateExpression) {
        OperatorWindow::Bounded(bounds)
    } else if matches!(
        node,
        Node::BinaryExpression | Node::LogicalExpression | Node::AssignmentExpression
    ) {
        if let (Some(lhs), Some(rhs)) = (child_spans.first(), child_spans.get(1)) {
            OperatorWindow::Bounded(OxcSpanBounds {
                start: lhs.end,
                end: rhs.start,
            })
        } else {
            OperatorWindow::Absent
        }
    } else {
        OperatorWindow::Absent
    }
}

/// Resolve the incoming `FieldCode` for one emitted direct token.
fn token_field(
    source: SourceText<'_>,
    span: Span,
    kind: Kind,
    operator_window: OperatorWindow,
    operator_emitted: &mut OperatorEmitted,
) -> FieldCode {
    if *operator_emitted == OperatorEmitted::Emitted
        || !matches!(kind, Kind::Token(Token::Keyword | Token::Punctuator))
    {
        return FieldCode::NO_FIELD;
    }
    let is_paren = matches!(
        source.0.get(
            usize::try_from(span.start).unwrap_or(usize::MAX)
                ..usize::try_from(span.end).unwrap_or(usize::MAX),
        ),
        Some(PAREN_OPEN | PAREN_CLOSE)
    );
    if !is_paren
        && let OperatorWindow::Bounded(win) = operator_window
        && span.start >= win.start.0
        && span.end <= win.end.0
    {
        *operator_emitted = OperatorEmitted::Emitted;
        FieldCode::from(Field::Operator)
    } else {
        FieldCode::NO_FIELD
    }
}

/// Fast-path direct single identifier token for annotated binding wrappers when `selection`
/// requests only `Token::Identifier` (no trivia, punctuators, or keywords outside the binding).
fn annotated_binding_ident_only(
    node: OxcNode<'_>,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) -> Flag {
    let TokenSelection::Only(mask) = selection else {
        return Flag::Lowered;
    };
    let ident_only: KindMask = [syntax_types::kind_bits(Kind::Token(Token::Identifier))]
        .into_iter()
        .collect();
    if !mask
        .as_ref()
        .iter()
        .zip(ident_only.as_ref())
        .all(|(&lhs, &rhs)| (lhs & !rhs) == 0)
    {
        return Flag::Lowered;
    }
    let pattern = match node.kind {
        OxcKind::AnnotatedParam(param) | OxcKind::AnnotatedParamBare(param) => &param.pattern,
        OxcKind::AnnotatedVarDecl(decl) => &decl.id,
        OxcKind::AnnotatedRest(rest) => &rest.rest.argument,
        OxcKind::AnnotatedCatch(catch) => &catch.pattern,
        OxcKind::Native(_)
        | OxcKind::ParameterProperty(_)
        | OxcKind::ParameterDefault(_)
        | OxcKind::AssignTargetDefault(_)
        | OxcKind::SyntheticIdentifier(_) => return Flag::Lowered,
    };
    let BindingPattern::BindingIdentifier(ident) = pattern else {
        return Flag::Lowered;
    };
    let mapped = schemas::lexical_kind(
        node.context,
        tokens_scan::classify_word(SourceText(ident.name.as_str())),
    );
    let bits = syntax_types::kind_bits(mapped);
    if mask[bits] == Flag::Raised {
        out.push(SyntaxToken {
            kind: bits,
            field: FieldCode::NO_FIELD,
            span: schemas::byte_span(ident.span),
            significance: TokenSignificance::Significant,
        });
    }
    Flag::Raised
}

/// Result of checking whether an Oxc node is an exact single-token lexical leaf.
enum SingleTokenLeaf {
    /// Node owns exactly one significant token with identical span and known kind.
    Exact(Kind),
    /// Node may own child productions, multiple tokens, or internal trivia.
    General,
}

/// Classify strict single-token AST leaves that never own child productions or internal trivia.
const fn single_token_leaf(node: OxcNode<'_>) -> SingleTokenLeaf {
    let OxcKind::Native(kind) = node.kind else {
        return SingleTokenLeaf::General;
    };
    if let SingleTokenLeaf::Exact(leaf) = single_ident_leaf(node, kind) {
        return SingleTokenLeaf::Exact(leaf);
    }
    single_literal_leaf(node.context, kind)
}

/// Classify identifier-shaped single-token AST leaves.
const fn single_ident_leaf(node: OxcNode<'_>, kind: AstKind<'_>) -> SingleTokenLeaf {
    let pair = if matches!(kind, AstKind::IdentifierReference(_))
        || matches!(
            kind,
            AstKind::BindingIdentifier(ident) if node.span.end.0 == ident.span.end
        )
    {
        (node.context, Kind::Token(Token::Identifier))
    } else if matches!(
        kind,
        AstKind::IdentifierName(_) | AstKind::LabelIdentifier(_)
    ) {
        let ctx = if matches!(node.context, LexicalContext::Normal) {
            LexicalContext::Identifier
        } else {
            node.context
        };
        (ctx, Kind::Token(Token::Identifier))
    } else if matches!(kind, AstKind::PrivateIdentifier(_)) {
        (node.context, Kind::Token(Token::PrivateIdentifier))
    } else {
        return SingleTokenLeaf::General;
    };
    SingleTokenLeaf::Exact(schemas::lexical_kind(pair.0, pair.1))
}

/// Classify literal and keyword single-token AST leaves.
const fn single_literal_leaf(ctx: LexicalContext, kind: AstKind<'_>) -> SingleTokenLeaf {
    let token = if matches!(kind, AstKind::StringLiteral(_)) {
        Token::String
    } else if matches!(kind, AstKind::NumericLiteral(_) | AstKind::BigIntLiteral(_)) {
        Token::Numeric
    } else if matches!(kind, AstKind::BooleanLiteral(_)) {
        Token::Boolean
    } else if matches!(kind, AstKind::NullLiteral(_)) {
        Token::Null
    } else if matches!(kind, AstKind::RegExpLiteral(_)) {
        Token::RegularExpression
    } else if matches!(kind, AstKind::ThisExpression(_) | AstKind::Super(_)) {
        Token::Keyword
    } else if matches!(kind, AstKind::TemplateElement(_)) {
        Token::Template
    } else if matches!(kind, AstKind::JSXText(_)) {
        Token::JsxText
    } else {
        return SingleTokenLeaf::General;
    };
    SingleTokenLeaf::Exact(schemas::lexical_kind(ctx, Kind::Token(token)))
}

/// Whether `node` can contribute direct contextual lexical overrides.
const fn has_direct_context(node: OxcNode<'_>) -> Flag {
    if !matches!(node.context, LexicalContext::Normal) {
        return Flag::Raised;
    }
    if matches!(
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
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `selection` requests any trivia or comment token kinds.
fn selection_wants_trivia(selection: TokenSelection) -> Flag {
    const TRIVIA: [Kind; 5] = [
        Kind::Token(Token::Line),
        Kind::Token(Token::Block),
        Kind::Extra(Extra::Whitespace),
        Kind::Extra(Extra::Hashbang),
        Kind::Extra(Extra::Error),
    ];
    match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => Flag::Lowered,
        TokenSelection::Only(mask) => {
            for kind in TRIVIA {
                if mask[syntax_types::kind_bits(kind)] == Flag::Raised {
                    return Flag::Raised;
                }
            }
            Flag::Lowered
        }
    }
}

/// Whether `selection` requests only template/regex token kinds that `node` cannot own.
fn skip_by_template_or_regex_owner(node: OxcNode<'_>, selection: TokenSelection) -> Flag {
    let TokenSelection::Only(mask) = selection else {
        return Flag::Lowered;
    };
    let allowed: KindMask = [
        syntax_types::kind_bits(Kind::Token(Token::RegularExpression)),
        syntax_types::kind_bits(Kind::Token(Token::Template)),
    ]
    .into_iter()
    .collect();
    if !mask
        .as_ref()
        .iter()
        .zip(allowed.as_ref())
        .all(|(&lhs, &rhs)| (lhs & !rhs) == 0)
    {
        return Flag::Lowered;
    }
    if matches!(
        node.kind,
        OxcKind::Native(
            AstKind::RegExpLiteral(_) | AstKind::TemplateElement(_) | AstKind::TemplateLiteral(_)
        )
    ) {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Whether `selection` accepts `bits`.
fn selection_accepts(selection: TokenSelection, bits: KindBits) -> Flag {
    match selection {
        TokenSelection::All | TokenSelection::SignificantOnly => Flag::Raised,
        TokenSelection::Only(mask) => mask[bits],
    }
}

/// Append direct lexical tokens, comments, and gaps owned by `node` (zero child-subtree tokens).
pub(in super::super) fn push_node_tokens<'ast>(
    parsed: &ParserReturn<'ast>,
    source: SourceText<'_>,
    source_len: Offset,
    node: OxcNode<'ast>,
    selection: TokenSelection,
    scratch: &mut TokenScratch<'ast>,
    out: &mut Vec<SyntaxToken>,
) {
    let start = u32::from(node.span.start);
    let end = u32::from(node.span.end).min(u32::from(source_len));
    if start >= end {
        return;
    }

    if let SingleTokenLeaf::Exact(mapped) = single_token_leaf(node) {
        let bits = syntax_types::kind_bits(mapped);
        if selection_accepts(selection, bits) == Flag::Raised {
            out.push(SyntaxToken {
                kind: bits,
                field: FieldCode::NO_FIELD,
                span: schemas::byte_span(Span::new(start, end)),
                significance: TokenSignificance::Significant,
            });
        }
        return;
    }

    if annotated_binding_ident_only(node, selection, out) == Flag::Raised {
        return;
    }

    if skip_by_template_or_regex_owner(node, selection) == Flag::Raised {
        return;
    }
    fill_direct_child_spans(node, source_len, scratch);
    push_general_tokens(
        parsed,
        source,
        scratch,
        node,
        OxcSpanBounds {
            start: BytePos(start),
            end: BytePos(end),
        },
        selection,
        out,
    );
}

/// Skip ASCII whitespace inside `source[cursor..limit]` when trivia is not requested.
fn skip_ascii_whitespace(source: SourceText<'_>, cursor: BytePos, limit: BytePos) -> BytePos {
    let bytes = source.0.as_bytes();
    let mut pos = usize::try_from(cursor.0).unwrap_or(bytes.len());
    let lim = usize::try_from(limit.0)
        .unwrap_or(bytes.len())
        .min(bytes.len());
    while pos < lim
        && let Some(&byte) = bytes.get(pos)
        && matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
    {
        pos += 1;
    }
    BytePos(u32::try_from(pos).unwrap_or(limit.0))
}

/// Mutable gap-token emission context for `push_general_tokens`.
struct GapEmitCtx<'a> {
    /// Full UTF-8 source text.
    source: SourceText<'a>,
    /// Direct contextual token override ranges.
    ranges: &'a [ContextRange],
    /// Monotone cursor into `ranges`.
    ctx_idx: Count,
    /// Byte window eligible to receive `Field::Operator`.
    operator_window: OperatorWindow,
    /// Whether `Field::Operator` has already been emitted for the current node.
    operator_emitted: OperatorEmitted,
    /// Caller's lexical token selection filter.
    selection: TokenSelection,
    /// Whether trivia tokens are requested by `selection`.
    wants_trivia: Flag,
}

/// Angle-bracket tokenization mode for `kind`.
const fn angle_mode_of(kind: OxcKind<'_>) -> AngleMode {
    if matches!(
        kind,
        OxcKind::Native(
            AstKind::TSTypeParameterInstantiation(_)
                | AstKind::TSTypeParameterDeclaration(_)
                | AstKind::JSXOpeningElement(_)
                | AstKind::JSXClosingElement(_)
                | AstKind::JSXOpeningFragment(_)
                | AstKind::JSXClosingFragment(_)
        )
    ) {
        AngleMode::Single
    } else {
        AngleMode::Multi
    }
}

/// Emit one scanned gap token when accepted by `ctx.selection`.
fn emit_gap_token(ctx: &mut GapEmitCtx<'_>, gap: GapToken, out: &mut Vec<SyntaxToken>) {
    let is_trivia = matches!(
        gap.kind,
        Kind::Extra(_) | Kind::Token(Token::Line | Token::Block)
    );
    if is_trivia && ctx.wants_trivia == Flag::Lowered {
        return;
    }
    let kind = if is_trivia {
        gap.kind
    } else {
        let lex_ctx = context_for(ctx.ranges, &mut ctx.ctx_idx, gap.span);
        schemas::lexical_kind(lex_ctx, gap.kind)
    };
    let significance = if is_trivia {
        TokenSignificance::Trivia
    } else {
        TokenSignificance::Significant
    };
    let field = token_field(
        ctx.source,
        gap.span,
        kind,
        ctx.operator_window,
        &mut ctx.operator_emitted,
    );
    let bits = syntax_types::kind_bits(kind);
    if selection_accepts(ctx.selection, bits) == Flag::Raised {
        out.push(SyntaxToken {
            kind: bits,
            field,
            span: schemas::byte_span(gap.span),
            significance,
        });
    }
}

/// Authoritative child-excluding direct token + trivia merger for general AST productions.
fn push_general_tokens(
    parsed: &ParserReturn<'_>,
    source: SourceText<'_>,
    scratch: &mut TokenScratch<'_>,
    node: OxcNode<'_>,
    bounds: OxcSpanBounds,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let start = bounds.start.0;
    let end = bounds.end.0;
    let wants_trivia = selection_wants_trivia(selection);
    if has_direct_context(node) == Flag::Raised {
        collect_direct_contexts(node, &mut scratch.contexts);
    } else {
        scratch.contexts.clear();
    }
    if parsed.program.comments.is_empty() && parsed.program.hashbang.is_none() {
        scratch.trivia.clear();
    } else {
        slice_trivia(parsed, bounds, &mut scratch.trivia);
    }
    let child_spans = &scratch.child_spans;
    let trivia_vec = &scratch.trivia;
    let angle_mode = angle_mode_of(node.kind);
    let mut emit_ctx = GapEmitCtx {
        source,
        ranges: &scratch.contexts,
        ctx_idx: Count(0),
        operator_window: operator_window_for(node.node, bounds, child_spans),
        operator_emitted: OperatorEmitted::Pending,
        selection,
        wants_trivia,
    };
    let mut child_idx = 0_usize;
    let mut triv_idx = 0_usize;
    let mut cursor = start;
    while cursor < end {
        while let Some(child_bounds) = child_spans.get(child_idx) {
            if child_bounds.end.0 <= cursor {
                child_idx += 1;
            } else {
                break;
            }
        }
        if let Some(child_bounds) = child_spans.get(child_idx)
            && cursor >= child_bounds.start.0
            && cursor < child_bounds.end.0
        {
            cursor = child_bounds.end.0;
            triv_idx += trivia_vec
                .get(triv_idx..)
                .unwrap_or_default()
                .partition_point(|entry| entry.span.start < cursor);
            continue;
        }
        let child_limit = child_spans
            .get(child_idx)
            .map_or(end, |child_bounds| child_bounds.start.0.min(end));
        while let Some(entry) = trivia_vec.get(triv_idx) {
            if entry.span.end <= cursor {
                triv_idx += 1;
            } else {
                break;
            }
        }
        if let Some(entry) = trivia_vec.get(triv_idx)
            && entry.span.start <= cursor
            && entry.span.end <= end
        {
            triv_idx += 1;
            cursor = cursor.max(entry.span.end);
            if wants_trivia == Flag::Raised {
                let bits = syntax_types::kind_bits(entry.kind);
                if selection_accepts(selection, bits) == Flag::Raised {
                    out.push(SyntaxToken {
                        kind: bits,
                        field: FieldCode::NO_FIELD,
                        span: schemas::byte_span(entry.span),
                        significance: TokenSignificance::Trivia,
                    });
                }
            }
            continue;
        }
        let triv_limit = trivia_vec
            .get(triv_idx)
            .map_or(child_limit, |entry| entry.span.start.min(child_limit));
        if wants_trivia == Flag::Lowered {
            cursor = skip_ascii_whitespace(source, BytePos(cursor), BytePos(triv_limit)).0;
            if cursor >= triv_limit {
                continue;
            }
        }
        let gap = tokens_scan::next_gap_token(
            source,
            BytePos(cursor),
            BytePos(triv_limit),
            angle_mode,
        );
        cursor = cursor.max(gap.span.end);
        emit_gap_token(&mut emit_ctx, gap, out);
    }
}
