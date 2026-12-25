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
    ArrayExpressionElement, JSXAttributeValue, JSXElementName, JSXMemberExpressionObject,
    ObjectPropertyKind, PropertyKey,
};
use oxc_parser::ParserReturn;
use oxc_span::{GetSpan as _, Span};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{FieldCode, Flag, Offset};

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

/// Reusable scratch buffers shared across `push_node_tokens` calls on one parsed file.
#[derive(Default)]
pub(in super::super) struct TokenScratch<'ast> {
    /// Direct child nodes populated by the single authoritative `children::push_children`.
    child_nodes: Vec<OxcNode<'ast>>,
    /// Sorted non-empty `(start, end)` child byte ranges derived from `child_nodes`.
    child_spans: Vec<(u32, u32)>,
    /// Reusable contextual refinement buffer.
    contexts: Vec<ContextRange>,
    /// Reusable comment/hashbang trivia buffer.
    trivia: Vec<(Span, Kind)>,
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
                    scratch.child_spans.push((sp.start, sp.end));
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
            scratch.child_spans.push((lo, hi));
        }
    }
    if scratch.child_spans.len() > 1 {
        scratch.child_spans.sort_unstable_by_key(|&(lo, _)| lo);
    }
}

/// Collect hashbang and comment trivia inside `start..end` into `out`.
fn slice_trivia(parsed: &ParserReturn<'_>, start: u32, end: u32, out: &mut Vec<(Span, Kind)>) {
    out.clear();
    let cmt_lo = parsed
        .program
        .comments
        .partition_point(|comment| comment.span.start < start);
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
}

/// Compute byte window where a direct operator token may appear for `node`, if any.
fn operator_window_for(
    node: Node,
    start: u32,
    end: u32,
    child_spans: &[(u32, u32)],
) -> Option<(u32, u32)> {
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
    let pair = if matches!(
        kind,
        AstKind::IdentifierReference(_) | AstKind::BindingIdentifier(_)
    ) {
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
    } else if matches!(kind, AstKind::StringLiteral(_)) {
        (node.context, Kind::Token(Token::String))
    } else if matches!(kind, AstKind::NumericLiteral(_) | AstKind::BigIntLiteral(_)) {
        (node.context, Kind::Token(Token::Numeric))
    } else if matches!(kind, AstKind::BooleanLiteral(_)) {
        (node.context, Kind::Token(Token::Boolean))
    } else if matches!(kind, AstKind::NullLiteral(_)) {
        (node.context, Kind::Token(Token::Null))
    } else if matches!(kind, AstKind::RegExpLiteral(_)) {
        (node.context, Kind::Token(Token::RegularExpression))
    } else if matches!(kind, AstKind::PrivateIdentifier(_)) {
        (node.context, Kind::Token(Token::PrivateIdentifier))
    } else if matches!(kind, AstKind::ThisExpression(_) | AstKind::Super(_)) {
        (node.context, Kind::Token(Token::Keyword))
    } else if matches!(kind, AstKind::TemplateElement(_)) {
        (node.context, Kind::Token(Token::Template))
    } else if matches!(kind, AstKind::JSXText(_)) {
        (node.context, Kind::Token(Token::JsxText))
    } else {
        return SingleTokenLeaf::General;
    };
    SingleTokenLeaf::Exact(schemas::lexical_kind(pair.0, pair.1))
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
    let TokenSelection::Only(mask) = selection else {
        return Flag::Raised;
    };
    for kind in TRIVIA {
        if mask.contains(syntax_types::kind_bits(kind)) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Whether `selection` requests only template/regex token kinds that `node` cannot own.
fn skip_by_template_or_regex_owner(node: OxcNode<'_>, selection: TokenSelection) -> Flag {
    let TokenSelection::Only(mask) = selection else {
        return Flag::Lowered;
    };
    let mut allowed = KindMask::empty();
    allowed.insert(syntax_types::kind_bits(Kind::Token(
        Token::RegularExpression,
    )));
    allowed.insert(syntax_types::kind_bits(Kind::Token(Token::Template)));
    if mask.is_subset_of(&allowed) == Flag::Lowered {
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
fn selection_accepts(selection: TokenSelection, bits: ryo_language::KindBits) -> Flag {
    match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::Only(mask) => mask.contains(bits),
    }
}

/// Classify an ECMAScript/TypeScript word token identically to `schemas::token_kind`.
fn classify_word(word: &str) -> Kind {
    match word {
        "true" | "false" => Kind::Token(Token::Boolean),
        "null" => Kind::Token(Token::Null),
        "break" | "case" | "catch" | "class" | "const" | "continue" | "debugger" | "default"
        | "delete" | "do" | "else" | "enum" | "export" | "extends" | "finally" | "for"
        | "function" | "if" | "import" | "in" | "instanceof" | "new" | "return" | "super"
        | "switch" | "this" | "throw" | "try" | "typeof" | "var" | "void" | "while" | "with"
        | "implements" | "interface" | "let" | "package" | "private" | "protected" | "public"
        | "static" | "yield" => Kind::Token(Token::Keyword),
        _ => Kind::Token(Token::Identifier),
    }
}

/// Whether `ch` is ECMAScript whitespace.
const fn is_gap_ws(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{feff}' | '\u{200b}')
}

/// Whether `ch` can continue an ECMAScript identifier.
const fn is_ident_cont(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$' | '\\') || !ch.is_ascii()
}

/// Scan the next single lexical token or whitespace run inside `source[cursor..limit]`.
fn next_gap_token(source: &str, cursor: u32, limit: u32, single_angle: bool) -> (Span, Kind) {
    let lo = usize::try_from(cursor).unwrap_or(source.len());
    let hi = usize::try_from(limit).unwrap_or(source.len()).min(source.len());
    let rest = source.get(lo..hi).unwrap_or("");
    let bytes = rest.as_bytes();
    let Some(&b0) = bytes.first() else {
        return (Span::new(cursor, limit), Kind::Extra(Extra::Whitespace));
    };
    if b0.is_ascii_whitespace() || b0 == 0x0b {
        let mut i = 1_usize;
        while let Some(&b) = bytes.get(i) {
            if b.is_ascii_whitespace() || b == 0x0b {
                i += 1;
            } else {
                break;
            }
        }
        if bytes.get(i).is_some_and(|&b| !b.is_ascii()) {
            let extra = rest[i..]
                .find(|ch| !is_gap_ws(ch))
                .unwrap_or(rest.len() - i);
            i += extra;
        }
        let end = cursor + u32::try_from(i).unwrap_or(0);
        return (Span::new(cursor, end), Kind::Extra(Extra::Whitespace));
    }
    if !b0.is_ascii()
        && let Some(ch) = rest.chars().next()
        && is_gap_ws(ch)
    {
        let len = rest.find(|c| !is_gap_ws(c)).unwrap_or(rest.len());
        let end = cursor + u32::try_from(len).unwrap_or(0);
        return (Span::new(cursor, end), Kind::Extra(Extra::Whitespace));
    }
    if b0 == b'"' || b0 == b'\'' {
        let mut i = 1_usize;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                i = (i + 2).min(bytes.len());
            } else if bytes[i] == b0 {
                i += 1;
                break;
            } else {
                i += 1;
            }
        }
        let end = cursor + u32::try_from(i).unwrap_or(0);
        return (Span::new(cursor, end), Kind::Token(Token::String));
    }
    if b0 == b'`' {
        let mut i = 1_usize;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                i = (i + 2).min(bytes.len());
            } else if bytes[i] == b'`' {
                i += 1;
                break;
            } else if bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'{') {
                i += 2;
                break;
            } else {
                i += 1;
            }
        }
        let end = cursor + u32::try_from(i).unwrap_or(0);
        return (Span::new(cursor, end), Kind::Token(Token::Template));
    }
    if b0 == b'#'
        && bytes.get(1).is_some_and(|&b| {
            b.is_ascii_alphabetic() || b == b'_' || b == b'$' || b == b'\\' || !b.is_ascii()
        })
    {
        let tail = rest.get(1..).unwrap_or("");
        let tail_len = tail
            .find(|c| !is_ident_cont(c) || is_gap_ws(c))
            .unwrap_or(tail.len());
        let end = cursor + u32::try_from(1 + tail_len).unwrap_or(1);
        return (
            Span::new(cursor, end),
            Kind::Token(Token::PrivateIdentifier),
        );
    }
    if b0.is_ascii_alphabetic() || matches!(b0, b'_' | b'$' | b'\\') || !b0.is_ascii() {
        let len = rest
            .find(|c| !is_ident_cont(c) || is_gap_ws(c))
            .unwrap_or(rest.len());
        let word = rest.get(..len).unwrap_or("");
        let end = cursor + u32::try_from(len).unwrap_or(0);
        return (Span::new(cursor, end), classify_word(word));
    }
    if b0.is_ascii_digit() || (b0 == b'.' && bytes.get(1).is_some_and(u8::is_ascii_digit)) {
        let mut i = 1_usize;
        while let Some(&b) = bytes.get(i) {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'.' {
                if matches!(b, b'e' | b'E') && matches!(bytes.get(i + 1), Some(b'+' | b'-')) {
                    i += 2;
                } else {
                    i += 1;
                }
            } else {
                break;
            }
        }
        let end = cursor + u32::try_from(i).unwrap_or(0);
        return (Span::new(cursor, end), Kind::Token(Token::Numeric));
    }
    let punct_len = match b0 {
        b'(' | b')' | b'[' | b']' | b'{' | b'}' | b',' | b';' | b':' | b'~' | b'@' => 1,
        b'.' => {
            if bytes.starts_with(b"...") {
                3
            } else {
                1
            }
        }
        b'?' => {
            if bytes.starts_with(b"??=") {
                3
            } else if bytes.starts_with(b"??")
                || (bytes.starts_with(b"?.") && !bytes.get(2).is_some_and(u8::is_ascii_digit))
            {
                2
            } else {
                1
            }
        }
        b'=' => {
            if bytes.starts_with(b"===") {
                3
            } else if bytes.starts_with(b"==") || bytes.starts_with(b"=>") {
                2
            } else {
                1
            }
        }
        b'!' => {
            if bytes.starts_with(b"!==") {
                3
            } else if bytes.starts_with(b"!=") {
                2
            } else {
                1
            }
        }
        b'<' => {
            if single_angle {
                1
            } else if bytes.starts_with(b"<<=") {
                3
            } else if bytes.starts_with(b"<=") || bytes.starts_with(b"<<") {
                2
            } else {
                1
            }
        }
        b'>' => {
            if single_angle {
                1
            } else if bytes.starts_with(b">>>=") {
                4
            } else if bytes.starts_with(b">>>") || bytes.starts_with(b">>=") {
                3
            } else if bytes.starts_with(b">=") || bytes.starts_with(b">>") {
                2
            } else {
                1
            }
        }
        b'+' => {
            if bytes.starts_with(b"++") || bytes.starts_with(b"+=") {
                2
            } else {
                1
            }
        }
        b'-' => {
            if bytes.starts_with(b"--") || bytes.starts_with(b"-=") {
                2
            } else {
                1
            }
        }
        b'*' => {
            if bytes.starts_with(b"**=") {
                3
            } else if bytes.starts_with(b"**") || bytes.starts_with(b"*=") {
                2
            } else {
                1
            }
        }
        b'/' => {
            if bytes.starts_with(b"/=") {
                2
            } else {
                1
            }
        }
        b'%' => {
            if bytes.starts_with(b"%=") {
                2
            } else {
                1
            }
        }
        b'&' => {
            if bytes.starts_with(b"&&=") {
                3
            } else if bytes.starts_with(b"&&") || bytes.starts_with(b"&=") {
                2
            } else {
                1
            }
        }
        b'|' => {
            if bytes.starts_with(b"||=") {
                3
            } else if bytes.starts_with(b"||") || bytes.starts_with(b"|=") {
                2
            } else {
                1
            }
        }
        b'^' => {
            if bytes.starts_with(b"^=") {
                2
            } else {
                1
            }
        }
        _ => 0,
    };
    if punct_len > 0 {
        let end = cursor + u32::try_from(punct_len).unwrap_or(1);
        return (Span::new(cursor, end), Kind::Token(Token::Punctuator));
    }
    let ch_len = rest.chars().next().map_or(1, char::len_utf8);
    let end = cursor + u32::try_from(ch_len).unwrap_or(1);
    (Span::new(cursor, end), Kind::Extra(Extra::Error))
}

/// Append direct lexical tokens, comments, and gaps owned by `node` (zero child-subtree tokens).
pub(in super::super) fn push_node_tokens<'ast>(
    parsed: &ParserReturn<'ast>,
    source: &str,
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

    if skip_by_template_or_regex_owner(node, selection) == Flag::Raised {
        return;
    }
    fill_direct_child_spans(node, source_len, scratch);
    push_general_tokens(
        parsed,
        source,
        scratch,
        node,
        Span::new(start, end),
        selection,
        out,
    );
}

/// Authoritative child-excluding direct token + trivia merger for general AST productions.
fn push_general_tokens(
    parsed: &ParserReturn<'_>,
    source: &str,
    scratch: &mut TokenScratch<'_>,
    node: OxcNode<'_>,
    bounds: Span,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let (start, end) = (bounds.start, bounds.end);
    let wants_trivia = selection_wants_trivia(selection);
    if has_direct_context(node) == Flag::Raised {
        collect_direct_contexts(node, &mut scratch.contexts);
    } else {
        scratch.contexts.clear();
    }
    let child_spans = &scratch.child_spans;
    let ranges = &scratch.contexts;
    let operator_window = operator_window_for(node.node, start, end, child_spans);
    let mut operator_emitted = false;
    let single_angle = matches!(
        node.kind,
        OxcKind::Native(
            AstKind::TSTypeParameterInstantiation(_)
                | AstKind::TSTypeParameterDeclaration(_)
                | AstKind::JSXOpeningElement(_)
                | AstKind::JSXClosingElement(_)
                | AstKind::JSXOpeningFragment(_)
                | AstKind::JSXClosingFragment(_)
        )
    );
    let mut child_idx = 0_usize;
    if parsed.program.comments.is_empty() && parsed.program.hashbang.is_none() {
        scratch.trivia.clear();
    } else {
        slice_trivia(parsed, start, end, &mut scratch.trivia);
    }
    let trivia_vec = &scratch.trivia;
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
            triv_idx += trivia_vec
                .get(triv_idx..)
                .unwrap_or_default()
                .partition_point(|entry| entry.0.start < cursor);
            continue;
        }
        let child_limit = child_spans
            .get(child_idx)
            .map_or(end, |&(child_start, _)| child_start.min(end));
        while let Some(&(tspan, _)) = trivia_vec.get(triv_idx) {
            if tspan.end <= cursor {
                triv_idx += 1;
            } else {
                break;
            }
        }
        if let Some(&(tspan, tkind)) = trivia_vec.get(triv_idx)
            && tspan.start <= cursor
            && tspan.end <= end
        {
            triv_idx += 1;
            cursor = cursor.max(tspan.end);
            if wants_trivia == Flag::Raised {
                let bits = syntax_types::kind_bits(tkind);
                if selection_accepts(selection, bits) == Flag::Raised {
                    out.push(SyntaxToken {
                        kind: bits,
                        field: FieldCode::NO_FIELD,
                        span: schemas::byte_span(tspan),
                        significance: TokenSignificance::Trivia,
                    });
                }
            }
            continue;
        }
        let triv_limit = trivia_vec
            .get(triv_idx)
            .map_or(child_limit, |entry| entry.0.start.min(child_limit));
        let (span, raw_kind) = next_gap_token(source, cursor, triv_limit, single_angle);
        cursor = cursor.max(span.end);
        let is_trivia = matches!(raw_kind, Kind::Extra(_) | Kind::Token(Token::Line | Token::Block));
        if is_trivia && wants_trivia == Flag::Lowered {
            continue;
        }
        let kind = if is_trivia {
            raw_kind
        } else {
            let ctx = context_for(&ranges, &mut ctx_idx, span);
            schemas::lexical_kind(ctx, raw_kind)
        };
        let significance = if is_trivia {
            TokenSignificance::Trivia
        } else {
            TokenSignificance::Significant
        };
        let field = token_field(source, span, kind, operator_window, &mut operator_emitted);
        let bits = syntax_types::kind_bits(kind);
        if selection_accepts(selection, bits) == Flag::Raised {
            out.push(SyntaxToken {
                kind: bits,
                field,
                span: schemas::byte_span(span),
                significance,
            });
        }
    }
}
