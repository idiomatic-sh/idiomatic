//! Node-scoped lazy contextual token merging over a live Oxc `ParserReturn`.

use super::super::constants::{IMPORT_OPTIONS_KEY, PAREN_CLOSE, PAREN_OPEN};
use super::super::schemas;
use super::super::types::{
    ContextRange, ContextRank, GapToken, LeafTokenKind, LexicalContext, OperatorEmitted,
    OperatorWindow, OxcBytePos, OxcKind, OxcNode, OxcSpanBounds, SourceText, TokenScratch,
    TriviaEntry,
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
    JSXMemberExpressionObject, ObjectPropertyKind, PropertyKey, WithClause,
};
use oxc_parser::ParserReturn;
use oxc_span::{GetSpan as _, Span};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SyntaxToken, TokenProbe, TokenSelection, TokenSignificance,
};
use ryo_language::{Count, FieldCode, Flag, Offset};

/// Bounded retained capacity for reusable `TokenScratch` buffers across nodes.
const SCRATCH_RETAIN_CAP: usize = 256_usize;

/// Priority rank so `ImportOptions` overrides generic `Identifier` on the same byte span.
const fn context_rank(context: LexicalContext) -> ContextRank {
    ContextRank(match context {
        LexicalContext::ImportOptions => 0,
        LexicalContext::JsxName => 1,
        LexicalContext::JsxString => 2,
        LexicalContext::Identifier => 3,
        LexicalContext::Normal => 4,
        LexicalContext::Alias => 5,
    })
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

/// Classify strict single-token AST leaves using the shared canonical leaf classifier.
const fn single_token_leaf(node: OxcNode<'_>) -> LeafTokenKind {
    let OxcKind::Native(kind) = node.kind else {
        return LeafTokenKind::General;
    };
    if let AstKind::BindingIdentifier(ident) = kind
        && node.span.end.0 != ident.span.end
    {
        return LeafTokenKind::General;
    }
    schemas::classify_native_leaf(node.context, kind)
}

/// Whether `node` can contribute direct contextual lexical overrides.
const fn has_direct_context(node: OxcNode<'_>) -> Flag {
    if !matches!(node.context, LexicalContext::Normal | LexicalContext::Alias) {
        return Flag::Raised;
    }
    if matches!(
        node.kind,
        OxcKind::AnnotatedParam(_)
            | OxcKind::AnnotatedParamBare(_)
            | OxcKind::AnnotatedVarDecl(_)
            | OxcKind::AnnotatedCatch(_)
            | OxcKind::Native(
                AstKind::JSXIdentifier(_)
                    | AstKind::JSXOpeningElement(_)
                    | AstKind::JSXClosingElement(_)
                    | AstKind::JSXMemberExpression(_)
                    | AstKind::JSXAttribute(_)
                    | AstKind::ImportDeclaration(_)
                    | AstKind::ExportNamedDeclaration(_)
                    | AstKind::ExportAllDeclaration(_)
                    | AstKind::WithClause(_)
                    | AstKind::TSImportType(_)
                    | AstKind::IdentifierName(_)
                    | AstKind::LabelIdentifier(_)
                    | AstKind::BindingIdentifier(_)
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
    for kind in TRIVIA {
        if selection[TokenProbe {
            kind: syntax_types::kind_bits(kind),
            significance: TokenSignificance::Trivia,
        }] == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Whether `selection` requests only comment/hashbang trivia (`Line`, `Block`, `Hashbang`).
pub(in super::super) fn selection_wants_only_comments(selection: TokenSelection) -> Flag {
    let TokenSelection::Only(mask) = selection else {
        return Flag::Lowered;
    };
    let allowed: KindMask = [
        syntax_types::kind_bits(Kind::Token(Token::Line)),
        syntax_types::kind_bits(Kind::Token(Token::Block)),
        syntax_types::kind_bits(Kind::Extra(Extra::Hashbang)),
    ]
    .into_iter()
    .collect();
    if mask
        .as_ref()
        .iter()
        .zip(allowed.as_ref())
        .all(|(&lhs, &rhs)| (lhs & !rhs) == 0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Sink emitting selected comment/hashbang trivia directly into `out`.
struct CommentSink<'a> {
    /// Active token selection filter.
    selection: TokenSelection,
    /// Destination token buffer.
    out: &'a mut Vec<SyntaxToken>,
}

impl CommentSink<'_> {
    /// Append `entry` into `self.out` when accepted by `self.selection`.
    #[inline]
    fn push(&mut self, entry: TriviaEntry) {
        let bits = syntax_types::kind_bits(entry.kind);
        if self.selection[TokenProbe {
            kind: bits,
            significance: TokenSignificance::Trivia,
        }] == Flag::Raised
        {
            self.out.push(SyntaxToken {
                kind: bits,
                field: FieldCode::NO_FIELD,
                span: schemas::byte_span(entry.span),
                significance: TokenSignificance::Trivia,
            });
        }
    }
}

/// Emit all file-level comment/hashbang trivia matching `selection` directly without walking the AST.
pub(in super::super) fn emit_file_comment_tokens(
    parsed: &ParserReturn<'_>,
    source_len: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let end = u32::from(source_len);
    let mut sink = CommentSink { selection, out };
    if let Some(hb) = &parsed.program.hashbang
        && hb.span.end <= end
    {
        sink.push(TriviaEntry {
            span: hb.span,
            kind: Kind::Extra(Extra::Hashbang),
        });
    }
    for comment in &parsed.program.comments {
        if comment.span.end <= end {
            let kind = Kind::Token(if comment.is_line() {
                Token::Line
            } else {
                Token::Block
            });
            sink.push(TriviaEntry {
                span: comment.span,
                kind,
            });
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

/// Scan the next gap token for `kind`, using single-byte `<`/`>` inside type lists and JSX tags.
fn scan_gap_for_node(
    kind: OxcKind<'_>,
    source: SourceText<'_>,
    cursor: OxcBytePos,
    limit: OxcBytePos,
) -> GapToken {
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
        tokens_scan::next_gap_token_single_angle(source, cursor, limit)
    } else {
        tokens_scan::next_gap_token_multi_angle(source, cursor, limit)
    }
}

/// Mutable gap-token emission context for `TokenScratch::push_node_tokens`.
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

impl GapEmitCtx<'_> {
    /// Resolve the active contextual refinement for a token span without a `while` loop.
    fn context_for(&mut self, span: Span) -> LexicalContext {
        let tail = match self.ranges.get(self.ctx_idx.0..) {
            Some(slice) => slice,
            None => &[],
        };
        self.ctx_idx.0 += tail.partition_point(|entry| entry.span.end <= span.start);
        if let Some(entry) = self.ranges.get(self.ctx_idx.0)
            && entry.span.start <= span.start
            && span.end <= entry.span.end
        {
            return entry.context;
        }
        LexicalContext::Normal
    }

    /// Resolve the incoming `FieldCode` for one emitted direct token.
    fn token_field(&mut self, span: Span, kind: Kind) -> FieldCode {
        if self.operator_emitted == OperatorEmitted::Emitted
            || !matches!(kind, Kind::Token(Token::Keyword | Token::Punctuator))
        {
            return FieldCode::NO_FIELD;
        }
        let is_paren = matches!(
            self.source.0.get(
                usize::try_from(span.start).unwrap_or(usize::MAX)
                    ..usize::try_from(span.end).unwrap_or(usize::MAX),
            ),
            Some(PAREN_OPEN | PAREN_CLOSE)
        );
        if !is_paren
            && let OperatorWindow::Bounded(win) = self.operator_window
            && span.start >= win.start.0
            && span.end <= win.end.0
        {
            self.operator_emitted = OperatorEmitted::Emitted;
            FieldCode::from(Field::Operator)
        } else {
            FieldCode::NO_FIELD
        }
    }

    /// Emit one trivia token when requested and accepted by `self.selection`.
    fn emit_trivia(&self, entry: TriviaEntry, out: &mut Vec<SyntaxToken>) {
        if self.wants_trivia == Flag::Lowered {
            return;
        }
        let bits = syntax_types::kind_bits(entry.kind);
        if self.selection[TokenProbe {
            kind: bits,
            significance: TokenSignificance::Trivia,
        }] == Flag::Raised
        {
            out.push(SyntaxToken {
                kind: bits,
                field: FieldCode::NO_FIELD,
                span: schemas::byte_span(entry.span),
                significance: TokenSignificance::Trivia,
            });
        }
    }

    /// Emit one scanned gap token when accepted by `self.selection`.
    fn emit_gap_token(&mut self, gap: GapToken, out: &mut Vec<SyntaxToken>) {
        let is_trivia = matches!(
            gap.kind,
            Kind::Extra(_) | Kind::Token(Token::Line | Token::Block)
        );
        if is_trivia && self.wants_trivia == Flag::Lowered {
            return;
        }
        let kind = if is_trivia {
            gap.kind
        } else {
            let lex_ctx = self.context_for(gap.span);
            schemas::lexical_kind(lex_ctx, gap.kind)
        };
        let significance = if is_trivia {
            TokenSignificance::Trivia
        } else {
            TokenSignificance::Significant
        };
        let field = self.token_field(gap.span, kind);
        let bits = syntax_types::kind_bits(kind);
        if self.selection[TokenProbe {
            kind: bits,
            significance: significance,
        }] == Flag::Raised
        {
            out.push(SyntaxToken {
                kind: bits,
                field,
                span: schemas::byte_span(gap.span),
                significance,
            });
        }
    }
}

impl<'ast> TokenScratch<'ast> {
    /// Record any contextual lexical overrides contributed directly by `kind` into `self.contexts`.
    fn record_node_context(&mut self, kind: AstKind<'_>) {
        let mut push_with = |clause: &WithClause<'_>| {
            let kw_len = match u32::try_from(clause.keyword.as_str().len()) {
                Ok(v) => v,
                Err(_) => 0_u32,
            };
            self.contexts.push(ContextRange {
                span: Span::new(clause.span.start, clause.span.start + kw_len),
                context: LexicalContext::ImportOptions,
            });
        };
        if let AstKind::JSXIdentifier(it) = kind {
            self.contexts.push(ContextRange {
                span: it.span,
                context: LexicalContext::JsxName,
            });
        } else if let AstKind::JSXOpeningElement(it) = kind {
            if let JSXElementName::IdentifierReference(ident) = &it.name {
                self.contexts.push(ContextRange {
                    span: ident.span,
                    context: LexicalContext::JsxName,
                });
            }
        } else if let AstKind::JSXClosingElement(it) = kind {
            if let JSXElementName::IdentifierReference(ident) = &it.name {
                self.contexts.push(ContextRange {
                    span: ident.span,
                    context: LexicalContext::JsxName,
                });
            }
        } else if let AstKind::JSXMemberExpression(it) = kind {
            if let JSXMemberExpressionObject::IdentifierReference(ident) = &it.object {
                self.contexts.push(ContextRange {
                    span: ident.span,
                    context: LexicalContext::JsxName,
                });
            }
        } else if let AstKind::JSXAttribute(it) = kind {
            if let Some(JSXAttributeValue::StringLiteral(lit)) = &it.value {
                self.contexts.push(ContextRange {
                    span: lit.span,
                    context: LexicalContext::JsxString,
                });
            }
        } else if let AstKind::ImportDeclaration(it) = kind {
            if let Some(clause) = it.with_clause.as_deref() {
                push_with(clause);
            }
        } else if let AstKind::ExportNamedDeclaration(it) = kind {
            if let Some(clause) = it.with_clause.as_deref() {
                push_with(clause);
            }
        } else if let AstKind::ExportAllDeclaration(it) = kind {
            if let Some(clause) = it.with_clause.as_deref() {
                push_with(clause);
            }
        } else if let AstKind::WithClause(it) = kind {
            push_with(it);
        } else if let AstKind::TSImportType(it) = kind {
            if let Some(opts) = &it.options {
                for prop in &opts.properties {
                    if let ObjectPropertyKind::ObjectProperty(entry) = prop
                        && let PropertyKey::StaticIdentifier(ident) = &entry.key
                        && ident.name == IMPORT_OPTIONS_KEY
                    {
                        self.contexts.push(ContextRange {
                            span: ident.span,
                            context: LexicalContext::ImportOptions,
                        });
                    }
                }
            }
        } else if let AstKind::IdentifierName(it) = kind {
            self.contexts.push(ContextRange {
                span: it.span,
                context: LexicalContext::Identifier,
            });
        } else if let AstKind::LabelIdentifier(it) = kind {
            self.contexts.push(ContextRange {
                span: it.span,
                context: LexicalContext::Identifier,
            });
        } else if let AstKind::BindingIdentifier(it) = kind {
            self.contexts.push(ContextRange {
                span: it.span,
                context: LexicalContext::Identifier,
            });
        } else {
            // Other AST kinds do not override base lexical token classification.
        }
    }

    /// Collect contextual refinement spans directly contributed by `root` into `self.contexts`.
    fn collect_direct_contexts(&mut self, root: OxcNode<'_>) {
        self.contexts.clear();
        if self.contexts.capacity() > SCRATCH_RETAIN_CAP {
            self.contexts.shrink_to(SCRATCH_RETAIN_CAP);
        }
        if !matches!(root.context, LexicalContext::Normal | LexicalContext::Alias) {
            self.contexts.push(ContextRange {
                span: Span::new(u32::from(root.span.start), u32::from(root.span.end)),
                context: root.context,
            });
        }
        match root.kind {
            OxcKind::Native(kind) => self.record_node_context(kind),
            OxcKind::AnnotatedParam(param) | OxcKind::AnnotatedParamBare(param) => {
                if let BindingPattern::BindingIdentifier(ident) = &param.pattern {
                    self.contexts.push(ContextRange {
                        span: ident.span,
                        context: LexicalContext::Identifier,
                    });
                }
            }
            OxcKind::AnnotatedVarDecl(decl) => {
                if let BindingPattern::BindingIdentifier(ident) = &decl.id {
                    self.contexts.push(ContextRange {
                        span: ident.span,
                        context: LexicalContext::Identifier,
                    });
                }
            }
            OxcKind::AnnotatedCatch(catch) => {
                if let BindingPattern::BindingIdentifier(ident) = &catch.pattern {
                    self.contexts.push(ContextRange {
                        span: ident.span,
                        context: LexicalContext::Identifier,
                    });
                }
            }
            OxcKind::AnnotatedRest(_)
            | OxcKind::ParameterProperty(_)
            | OxcKind::ParameterDefault(_)
            | OxcKind::AssignTargetDefault(_)
            | OxcKind::SyntheticIdentifier(_) => {}
        }
        if self.contexts.len() > 1 {
            self.contexts.sort_unstable_by_key(|entry| {
                (
                    entry.span.start,
                    entry.span.end,
                    context_rank(entry.context),
                )
            });
        }
    }

    /// Populate `self.child_spans` with sorted non-empty byte ranges of `node`'s direct AST children.
    fn fill_direct_child_spans(&mut self, node: OxcNode<'ast>, source_len: Offset) {
        self.child_spans.clear();
        if self.child_spans.capacity() > SCRATCH_RETAIN_CAP {
            self.child_spans.shrink_to(SCRATCH_RETAIN_CAP);
        }
        if let OxcKind::Native(AstKind::ArrayExpression(arr)) = node.kind {
            for elem in &arr.elements {
                if !matches!(elem, ArrayExpressionElement::Elision(_)) {
                    let sp = elem.span();
                    if sp.start < sp.end {
                        self.child_spans.push(OxcSpanBounds {
                            start: OxcBytePos(sp.start),
                            end: OxcBytePos(sp.end),
                        });
                    }
                }
            }
            return;
        }
        self.child_nodes.clear();
        if self.child_nodes.capacity() > SCRATCH_RETAIN_CAP {
            self.child_nodes.shrink_to(SCRATCH_RETAIN_CAP);
        }
        children::push_children(node, source_len, &mut self.child_nodes);
        for child in &self.child_nodes {
            let lo = u32::from(child.span.start);
            let hi = u32::from(child.span.end);
            if lo < hi {
                self.child_spans.push(OxcSpanBounds {
                    start: OxcBytePos(lo),
                    end: OxcBytePos(hi),
                });
            }
        }
        if self.child_spans.len() > 1 {
            self.child_spans.sort_unstable_by_key(|entry| entry.start);
        }
    }

    /// Collect hashbang and comment trivia inside `bounds` into `self.trivia`.
    fn slice_trivia(&mut self, parsed: &ParserReturn<'_>, bounds: OxcSpanBounds) {
        self.trivia.clear();
        if self.trivia.capacity() > SCRATCH_RETAIN_CAP {
            self.trivia.shrink_to(SCRATCH_RETAIN_CAP);
        }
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
            self.trivia.push(TriviaEntry {
                span: hb.span,
                kind: Kind::Extra(Extra::Hashbang),
            });
        }
        let comments_tail = match parsed.program.comments.get(cmt_lo..) {
            Some(slice) => slice,
            None => &[],
        };
        for comment in comments_tail
            .iter()
            .take_while(|comment| comment.span.start < end)
        {
            if comment.span.end <= end {
                let kind = Kind::Token(if comment.is_line() {
                    Token::Line
                } else {
                    Token::Block
                });
                self.trivia.push(TriviaEntry {
                    span: comment.span,
                    kind,
                });
            }
        }
    }

    /// Clear contextual override scratch while bounding retained allocation capacity.
    fn clear_contexts(&mut self) {
        self.contexts.clear();
        if self.contexts.capacity() > SCRATCH_RETAIN_CAP {
            self.contexts.shrink_to(SCRATCH_RETAIN_CAP);
        }
    }

    /// Clear trivia scratch while bounding retained allocation capacity.
    fn clear_trivia(&mut self) {
        self.trivia.clear();
        if self.trivia.capacity() > SCRATCH_RETAIN_CAP {
            self.trivia.shrink_to(SCRATCH_RETAIN_CAP);
        }
    }

    /// Append direct lexical tokens, comments, and gaps owned by `node` (zero child-subtree tokens).
    pub(in super::super) fn push_node_tokens(
        &mut self,
        parsed: &ParserReturn<'ast>,
        source: SourceText<'_>,
        source_len: Offset,
        node: OxcNode<'ast>,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        if node.context == LexicalContext::Alias {
            return;
        }
        let start = u32::from(node.span.start);
        let end = u32::from(node.span.end).min(u32::from(source_len));
        if start >= end {
            return;
        }

        if let LeafTokenKind::Exact(mapped) = single_token_leaf(node) {
            let bits = syntax_types::kind_bits(mapped);
            if selection[TokenProbe {
                kind: bits,
                significance: TokenSignificance::Significant,
            }] == Flag::Raised
            {
                out.push(SyntaxToken {
                    kind: bits,
                    field: FieldCode::NO_FIELD,
                    span: schemas::byte_span(Span::new(start, end)),
                    significance: TokenSignificance::Significant,
                });
            }
            return;
        }

        if skip_by_template_or_regex_owner(node, selection) == Flag::Raised {
            return;
        }
        let bounds = OxcSpanBounds {
            start: OxcBytePos(start),
            end: OxcBytePos(end),
        };
        if selection_wants_only_comments(selection) == Flag::Raised {
            if parsed.program.comments.is_empty() && parsed.program.hashbang.is_none() {
                return;
            }
            self.slice_trivia(parsed, bounds);
            if self.trivia.is_empty() {
                return;
            }
            self.fill_direct_child_spans(node, source_len);
            let mut sink = CommentSink { selection, out };
            let mut child_idx = 0_usize;
            let mut triv_idx = 0_usize;
            while let Some(&entry) = self.trivia.get(triv_idx) {
                if let Some(child_bounds) = self.child_spans.get(child_idx) {
                    if child_bounds.end.0 <= entry.span.start {
                        child_idx += 1;
                        continue;
                    }
                    if entry.span.start >= child_bounds.start.0
                        && entry.span.start < child_bounds.end.0
                    {
                        triv_idx += 1;
                        continue;
                    }
                }
                sink.push(entry);
                triv_idx += 1;
            }
            return;
        }
        self.fill_direct_child_spans(node, source_len);
        let wants_trivia = selection_wants_trivia(selection);
        if has_direct_context(node) == Flag::Raised {
            self.collect_direct_contexts(node);
        } else {
            self.clear_contexts();
        }
        if parsed.program.comments.is_empty() && parsed.program.hashbang.is_none() {
            self.clear_trivia();
        } else {
            self.slice_trivia(parsed, bounds);
        }
        let child_spans = &self.child_spans;
        let trivia_vec = &self.trivia;
        let bytes = source.0.as_bytes();
        let mut emit_ctx = GapEmitCtx {
            source,
            ranges: self.contexts,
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
            if let Some(child_bounds) = child_spans.get(child_idx) {
                if child_bounds.end.0 <= cursor {
                    child_idx += 1;
                    continue;
                }
                if cursor >= child_bounds.start.0 && cursor < child_bounds.end.0 {
                    cursor = child_bounds.end.0;
                    let triv_tail = match trivia_vec.get(triv_idx..) {
                        Some(slice) => slice,
                        None => &[],
                    };
                    triv_idx += triv_tail.partition_point(|entry| entry.span.start < cursor);
                    continue;
                }
            }
            let child_limit = if let Some(child_bounds) = child_spans.get(child_idx) {
                child_bounds.start.0.min(end)
            } else {
                end
            };
            if let Some(entry) = trivia_vec.get(triv_idx) {
                if entry.span.end <= cursor {
                    triv_idx += 1;
                    continue;
                }
                if entry.span.start <= cursor && entry.span.end <= end {
                    triv_idx += 1;
                    cursor = cursor.max(entry.span.end);
                    emit_ctx.emit_trivia(*entry, out);
                    continue;
                }
            }
            let triv_limit = if let Some(entry) = trivia_vec.get(triv_idx) {
                entry.span.start.min(child_limit)
            } else {
                child_limit
            };
            if wants_trivia == Flag::Lowered
                && let Ok(pos) = usize::try_from(cursor)
                && let Some(&byte) = bytes.get(pos)
                && matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
            {
                cursor = cursor.saturating_add(1);
                continue;
            }
            let gap = scan_gap_for_node(
                node.kind,
                source,
                OxcBytePos(cursor),
                OxcBytePos(triv_limit),
            );
            cursor = cursor.max(gap.span.end);
            emit_ctx.emit_gap_token(gap, out);
        }
    }
}
