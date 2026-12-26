//! Node-scoped lexical token and trivia projection for `ruff_tree`.

use super::super::schemas;
use super::super::types::{ChildFilter, ManifestDiagnostic, PyNode, SourceText, StringAnnotations};
use super::children;
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeFacts, OperatorTag, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Root `NodeFacts` for a lexical-only syntax-rejected file (no AST kind).
pub(in super::super) const fn lexical_root_facts(source_len: Offset) -> NodeFacts {
    NodeFacts {
        kind: KindBits(u16::MAX),
        field: FieldCode::NO_FIELD,
        tag: OperatorTag::Absent,
        span: ByteSpan {
            start: Offset(0),
            end: source_len,
        },
    }
}

/// Emit one manifest validation error token when selected.
pub(in super::super) fn push_manifest_error_token(
    span: ByteSpan,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let kind = syntax_types::kind_bits(Kind::Token(Token::Errortoken));
    let wanted = match selection {
        TokenSelection::All | TokenSelection::SignificantOnly => Flag::Raised,
        TokenSelection::Only(mask) => mask[kind],
    };
    if wanted == Flag::Raised {
        out.push(SyntaxToken {
            kind,
            field: FieldCode::NO_FIELD,
            significance: TokenSignificance::Significant,
            span,
        });
    }
}

/// Append all raw lexed tokens matching `selection` for a lexical-only rejected file.
pub(in super::super) fn push_raw_tokens(
    tokens: &[RuffToken],
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    for tok in tokens {
        emit_token_if_selected(
            tok.kind(),
            Offset::from(tok.start().to_u32()),
            Offset::from(tok.end().to_u32()),
            selection,
            out,
        );
    }
}

/// Emit a trivia whitespace gap `cursor..limit` when `cursor < limit`.
fn push_whitespace_gap(cursor: Offset, limit: Offset, out: &mut Vec<SyntaxToken>) {
    if u32::from(cursor) < u32::from(limit) {
        out.push(SyntaxToken {
            kind: syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
            field: FieldCode::NO_FIELD,
            span: ByteSpan {
                start: cursor,
                end: limit,
            },
            significance: TokenSignificance::Trivia,
        });
    }
}

/// Populate `child_spans` with sorted non-empty direct child spans of `parent`.
fn collect_child_spans<'ast>(
    parent: PyNode<'ast>,
    kids: &mut Vec<PyNode<'ast>>,
    child_spans: &mut Vec<ByteSpan>,
) {
    child_spans.clear();
    if schemas::is_leaf(parent.ast) == Flag::Raised {
        return;
    }
    kids.clear();
    children::push_children_direct(parent, ChildFilter::All, kids);
    for child in kids.iter() {
        let lo = child.ast.start().to_u32();
        let hi = child.ast.end().to_u32();
        if lo < hi {
            child_spans.push(ByteSpan {
                start: Offset::from(lo),
                end: Offset::from(hi),
            });
        }
    }
    if child_spans.len() > 1 {
        child_spans.sort_unstable_by_key(|child_span| u32::from(child_span.start));
    }
}

/// Emit one lexical token if accepted by `selection`.
fn emit_token_if_selected(
    tok_kind: TokenKind,
    tok_start: Offset,
    tok_end: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let is_trivia = matches!(
        tok_kind,
        TokenKind::Comment | TokenKind::NonLogicalNewline
    );
    let bits = syntax_types::kind_bits(schemas::token_kind(tok_kind));
    let keep = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => {
            if is_trivia {
                Flag::Lowered
            } else {
                Flag::Raised
            }
        }
        TokenSelection::Only(mask) => mask[bits],
    };
    if keep == Flag::Raised {
        let significance = if is_trivia {
            TokenSignificance::Trivia
        } else {
            TokenSignificance::Significant
        };
        out.push(SyntaxToken {
            kind: bits,
            field: FieldCode::NO_FIELD,
            span: ByteSpan {
                start: tok_start,
                end: tok_end,
            },
            significance,
        });
    }
}

/// Append direct lexical tokens and trivia owned by `parent` matching `selection` (zero per-call allocs).
pub(in super::super) fn push_node_tokens<'ast>(
    parent: PyNode<'ast>,
    tokens: &[RuffToken],
    span: ByteSpan,
    selection: TokenSelection,
    kids: &mut Vec<PyNode<'ast>>,
    child_spans: &mut Vec<ByteSpan>,
    out: &mut Vec<SyntaxToken>,
) {
    collect_child_spans(parent, kids, child_spans);
    let start = u32::from(span.start);
    let end = u32::from(span.end);
    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let wants_ws = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => Flag::Lowered,
        TokenSelection::Only(mask) => mask[ws_bits],
    };

    let lo = tokens.partition_point(|tok| tok.start().to_u32() < start);
    let tok_slice = tokens.get(lo..).unwrap_or_default();
    let mut child_idx = 0_usize;
    let mut tok_idx = 0_usize;
    let mut cursor = start;

    while let Some(tok) = tok_slice.get(tok_idx) {
        let tok_start = tok.start().to_u32();
        let tok_end = tok.end().to_u32();
        if tok_start > end || (tok_start == end && tok_end > end) {
            break;
        }
        if tok_end > end {
            tok_idx += 1;
            continue;
        }
        while let Some(&child_span) = child_spans.get(child_idx) {
            let child_start = u32::from(child_span.start);
            let child_end = u32::from(child_span.end);
            if child_end <= tok_start {
                if wants_ws == Flag::Raised {
                    push_whitespace_gap(Offset::from(cursor), Offset::from(child_start), out);
                }
                cursor = cursor.max(child_end);
                child_idx += 1;
            } else {
                break;
            }
        }
        if let Some(&child_span) = child_spans.get(child_idx) {
            let child_start = u32::from(child_span.start);
            let child_end = u32::from(child_span.end);
            if tok_start >= child_start && tok_end <= child_end {
                if wants_ws == Flag::Raised {
                    push_whitespace_gap(Offset::from(cursor), Offset::from(child_start), out);
                }
                cursor = cursor.max(child_end);
                tok_idx += tok_slice
                    .get(tok_idx..)
                    .unwrap_or_default()
                    .partition_point(|next| next.start().to_u32() < cursor);
                continue;
            }
        }
        tok_idx += 1;
        if wants_ws == Flag::Raised {
            push_whitespace_gap(Offset::from(cursor), Offset::from(tok_start), out);
        }
        emit_token_if_selected(
            tok.kind(),
            Offset::from(tok_start),
            Offset::from(tok_end),
            selection,
            out,
        );
        cursor = cursor.max(tok_end);
    }
    if wants_ws == Flag::Raised {
        while let Some(&child_span) = child_spans.get(child_idx) {
            let child_start = u32::from(child_span.start);
            let child_end = u32::from(child_span.end);
            if child_start >= end {
                break;
            }
            push_whitespace_gap(Offset::from(cursor), Offset::from(child_start), out);
            cursor = cursor.max(child_end.min(end));
            child_idx += 1;
        }
        push_whitespace_gap(Offset::from(cursor), Offset::from(end), out);
    }
}

/// Resolve the physical end offset of the Python logical line containing `offset`
/// by following multiline string/f-string/t-string tokens and explicit `\` line continuations.
pub(in super::super) fn logical_line_end(
    tokens: &[RuffToken],
    source: SourceText<'_>,
    offset: Offset,
) -> Offset {
    let bytes = source.0.as_bytes();
    let len = bytes.len();
    let mut pos = usize::try_from(u32::from(offset)).unwrap_or(len).min(len);
    let mut tok_idx = tokens.partition_point(|tok| tok.end().to_usize() <= pos);
    loop {
        let mut line_end = pos;
        while bytes
            .get(line_end)
            .is_some_and(|&byte| byte != b'\n' && byte != b'\r')
        {
            line_end += 1;
        }
        // Advance across any multiline string/f-string/t-string token that starts on or spans this line.
        let mut extended = line_end;
        let mut fdepth = 0_usize;
        let mut tdepth = 0_usize;
        let mut scan = tok_idx;
        while let Some(tok) = tokens.get(scan) {
            let ts = tok.start().to_usize();
            let te = tok.end().to_usize();
            if ts > extended && fdepth == 0 && tdepth == 0 {
                break;
            }
            let kind = tok.kind();
            if kind == TokenKind::String {
                if te > extended {
                    extended = te;
                }
            } else if kind == TokenKind::FStringStart {
                fdepth += 1;
            } else if kind == TokenKind::FStringEnd {
                fdepth = fdepth.saturating_sub(1);
                if te > extended {
                    extended = te;
                }
            } else if kind == TokenKind::TStringStart {
                tdepth += 1;
            } else if kind == TokenKind::TStringEnd {
                tdepth = tdepth.saturating_sub(1);
                if te > extended {
                    extended = te;
                }
            } else if (fdepth > 0 || tdepth > 0) && te > extended {
                extended = te;
            } else {
                // Ordinary single-line tokens do not extend the logical line.
            }
            scan += 1;
        }
        if extended > line_end {
            pos = extended;
            tok_idx = scan;
            continue;
        }
        // Check for an explicit backslash line continuation at the end of this physical line.
        let mut trim = line_end;
        while trim > pos
            && bytes
                .get(trim - 1)
                .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\x0c'))
        {
            trim -= 1;
        }
        if trim > pos && bytes.get(trim - 1) == Some(&b'\\') && line_end < len {
            let next = if bytes.get(line_end) == Some(&b'\r')
                && bytes.get(line_end + 1) == Some(&b'\n')
            {
                line_end + 2
            } else {
                line_end + 1
            };
            if next > pos && next <= len {
                pos = next;
                while tokens
                    .get(tok_idx)
                    .is_some_and(|tok| tok.end().to_usize() <= pos)
                {
                    tok_idx += 1;
                }
                continue;
            }
        }
        return Offset::from(u32::try_from(line_end).unwrap_or(u32::MAX));
    }
}

/// Build the exact bitset of lexical token kinds present in one parsed file and its string annotations.
pub(in super::super) fn build_token_kind_mask(
    manifest_error: ManifestDiagnostic,
    source: SourceText<'_>,
    parsed_tokens: &[RuffToken],
    annotations: &StringAnnotations,
) -> KindMask {
    let mut set = KindMask::default();
    if matches!(manifest_error, ManifestDiagnostic::Invalid(_)) {
        set.extend([syntax_types::kind_bits(Kind::Token(Token::Errortoken))]);
    }
    if !source.0.is_empty() {
        set.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
    }
    for tok in parsed_tokens {
        set.extend([syntax_types::kind_bits(schemas::token_kind(tok.kind()))]);
    }
    for ann in &annotations.entries {
        for tok in ann.parsed.tokens() {
            if tok.kind() != TokenKind::Comment {
                set.extend([syntax_types::kind_bits(schemas::token_kind(tok.kind()))]);
            }
        }
    }
    set
}
