//! Exact per-file token presence, consecutive adjacency, and keyword-gated AST absence masks.

use super::super::schemas;
use super::super::types::{
    AnnotationIdx, ManifestDiagnostic, SourceText, StringAnnotations, TokenKindMasks,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_text_size::Ranged as _;
use ryo_language::KindBits;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;

/// Bit flag for the `yield` keyword token.
const KW_YIELD: u64 = 1 << 0;
/// Bit flag for the `global` keyword token.
const KW_GLOBAL: u64 = 1 << 1;
/// Bit flag for the `nonlocal` keyword token.
const KW_NONLOCAL: u64 = 1 << 2;
/// Bit flag for the `pass` keyword token.
const KW_PASS: u64 = 1 << 3;
/// Bit flag for the `del` keyword token.
const KW_DEL: u64 = 1 << 4;
/// Bit flag for the `await` keyword token.
const KW_AWAIT: u64 = 1 << 5;
/// Bit flag for the `async` keyword token.
const KW_ASYNC: u64 = 1 << 6;
/// Bit flag for the `def` keyword token.
const KW_DEF: u64 = 1 << 7;
/// Bit flag for the `class` keyword token.
const KW_CLASS: u64 = 1 << 8;
/// Bit flag for the `lambda` keyword token.
const KW_LAMBDA: u64 = 1 << 9;
/// Bit flag for the `try` keyword token.
const KW_TRY: u64 = 1 << 10;
/// Bit flag for the `assert` keyword token.
const KW_ASSERT: u64 = 1 << 11;
/// Bit flag for the `raise` keyword token.
const KW_RAISE: u64 = 1 << 12;
/// Bit flag for the `while` keyword token.
const KW_WHILE: u64 = 1 << 13;
/// Bit flag for the `with` keyword token.
const KW_WITH: u64 = 1 << 14;
/// Bit flag for the `match` keyword token.
const KW_MATCH: u64 = 1 << 15;
/// Bit flag for the `type` keyword token.
const KW_TYPE: u64 = 1 << 16;
/// Bit flag for the `import` keyword token.
const KW_IMPORT: u64 = 1 << 17;
/// Bit flag for the `from` keyword token.
const KW_FROM: u64 = 1 << 18;
/// Bit flag for the `@` decorator/matmul punctuator token.
const KW_AT: u64 = 1 << 19;
/// Bit flag for the `:=` walrus operator token.
const KW_COLONEQUAL: u64 = 1 << 20;
/// Bit flag for an f-string start token.
const KW_FSTRING: u64 = 1 << 21;
/// Bit flag for a t-string start token.
const KW_TSTRING: u64 = 1 << 22;
/// Bit flag for the `{` delimiter token.
const KW_LBRACE: u64 = 1 << 23;
/// Bit flag for the `[` delimiter token.
const KW_LSQB: u64 = 1 << 24;
/// Bit flag for the `for` keyword token.
const KW_FOR: u64 = 1 << 25;
/// Bit flag for the `if` keyword token.
const KW_IF: u64 = 1 << 26;
/// Bit flag for the `break` keyword token.
const KW_BREAK: u64 = 1 << 27;
/// Bit flag for the `continue` keyword token.
const KW_CONTINUE: u64 = 1 << 28;
/// Bit flag for the `return` keyword token.
const KW_RETURN: u64 = 1 << 29;
/// Bit flag for the `*` operator token.
const KW_STAR: u64 = 1 << 30;

/// Static table mapping each gating keyword/delimiter bit to the AST kinds that require it.
const ABSENT_KIND_RULES: &[(u64, &[Kind])] = &[
    (
        KW_YIELD,
        &[Kind::Node(Node::Yield), Kind::Node(Node::YieldFrom)],
    ),
    (KW_GLOBAL, &[Kind::Node(Node::Global)]),
    (KW_NONLOCAL, &[Kind::Node(Node::Nonlocal)]),
    (KW_PASS, &[Kind::Node(Node::Pass)]),
    (KW_DEL, &[Kind::Node(Node::Delete)]),
    (KW_AWAIT, &[Kind::Node(Node::Await)]),
    (
        KW_ASYNC,
        &[
            Kind::Node(Node::AsyncFunctionDef),
            Kind::Node(Node::AsyncFor),
            Kind::Node(Node::AsyncWith),
        ],
    ),
    (
        KW_DEF,
        &[
            Kind::Node(Node::FunctionDef),
            Kind::Node(Node::AsyncFunctionDef),
        ],
    ),
    (KW_CLASS, &[Kind::Node(Node::ClassDef)]),
    (KW_LAMBDA, &[Kind::Node(Node::Lambda)]),
    (
        KW_TRY,
        &[Kind::Node(Node::Try), Kind::Node(Node::ExceptHandler)],
    ),
    (KW_ASSERT, &[Kind::Node(Node::Assert)]),
    (KW_RAISE, &[Kind::Node(Node::Raise)]),
    (KW_WHILE, &[Kind::Node(Node::While)]),
    (
        KW_WITH,
        &[
            Kind::Node(Node::With),
            Kind::Node(Node::AsyncWith),
            Kind::Node(Node::Withitem),
        ],
    ),
    (
        KW_MATCH,
        &[
            Kind::Node(Node::Match),
            Kind::Node(Node::MatchCase),
            Kind::Node(Node::MatchValue),
            Kind::Node(Node::MatchSingleton),
            Kind::Node(Node::MatchSequence),
            Kind::Node(Node::MatchMapping),
            Kind::Node(Node::MatchClass),
            Kind::Node(Node::MatchStar),
            Kind::Node(Node::MatchAs),
            Kind::Node(Node::MatchOr),
            Kind::Extra(Extra::PatternArguments),
            Kind::Extra(Extra::PatternKeyword),
        ],
    ),
    (KW_TYPE, &[Kind::Node(Node::TypeAlias)]),
    (
        KW_IMPORT,
        &[
            Kind::Node(Node::Import),
            Kind::Node(Node::ImportFrom),
            Kind::Node(Node::Alias),
        ],
    ),
    (
        KW_FROM,
        &[Kind::Node(Node::ImportFrom), Kind::Node(Node::YieldFrom)],
    ),
    (KW_AT, &[Kind::Extra(Extra::Decorator)]),
    (KW_COLONEQUAL, &[Kind::Node(Node::NamedExpr)]),
    (
        KW_FSTRING,
        &[
            Kind::Extra(Extra::FStringPart),
            Kind::Node(Node::FormattedValue),
        ],
    ),
    (KW_FSTRING | KW_TSTRING, &[Kind::Node(Node::JoinedStr)]),
    (
        KW_TSTRING,
        &[
            Kind::Node(Node::TemplateStr),
            Kind::Extra(Extra::TStringPart),
            Kind::Node(Node::Interpolation),
        ],
    ),
    (
        KW_LBRACE,
        &[
            Kind::Node(Node::Dict),
            Kind::Node(Node::Set),
            Kind::Node(Node::DictComp),
            Kind::Node(Node::SetComp),
        ],
    ),
    (
        KW_LSQB,
        &[
            Kind::Node(Node::List),
            Kind::Node(Node::ListComp),
            Kind::Node(Node::Subscript),
            Kind::Node(Node::Slice),
            Kind::Extra(Extra::TypeParams),
            Kind::Node(Node::TypeVar),
            Kind::Node(Node::TypeVarTuple),
            Kind::Node(Node::ParamSpec),
        ],
    ),
    (
        KW_FOR,
        &[
            Kind::Node(Node::For),
            Kind::Node(Node::AsyncFor),
            Kind::Node(Node::Comprehension),
            Kind::Node(Node::ListComp),
            Kind::Node(Node::SetComp),
            Kind::Node(Node::DictComp),
            Kind::Node(Node::GeneratorExp),
        ],
    ),
    (
        KW_IF,
        &[
            Kind::Node(Node::If),
            Kind::Node(Node::IfExp),
            Kind::Extra(Extra::ElifElseClause),
        ],
    ),
    (KW_BREAK, &[Kind::Node(Node::Break)]),
    (KW_CONTINUE, &[Kind::Node(Node::Continue)]),
    (KW_RETURN, &[Kind::Node(Node::Return)]),
    (KW_STAR, &[Kind::Node(Node::Starred)]),
];

/// Map declaration and statement-gating `TokenKind`s to their bit (or `0`).
#[inline]
fn kw_bit_stmt(kind: TokenKind) -> u64 {
    if kind == TokenKind::Yield {
        KW_YIELD
    } else if kind == TokenKind::Global {
        KW_GLOBAL
    } else if kind == TokenKind::Nonlocal {
        KW_NONLOCAL
    } else if kind == TokenKind::Pass {
        KW_PASS
    } else if kind == TokenKind::Del {
        KW_DEL
    } else if kind == TokenKind::Await {
        KW_AWAIT
    } else if kind == TokenKind::Async {
        KW_ASYNC
    } else if kind == TokenKind::Def {
        KW_DEF
    } else if kind == TokenKind::Class {
        KW_CLASS
    } else if kind == TokenKind::Lambda {
        KW_LAMBDA
    } else if kind == TokenKind::Try {
        KW_TRY
    } else if kind == TokenKind::Assert {
        KW_ASSERT
    } else if kind == TokenKind::Raise {
        KW_RAISE
    } else if kind == TokenKind::While {
        KW_WHILE
    } else if kind == TokenKind::With {
        KW_WITH
    } else if kind == TokenKind::Match {
        KW_MATCH
    } else {
        0
    }
}

/// Map control-flow, import, and expression-gating `TokenKind`s to their bit (or `0`).
#[inline]
fn kw_bit_expr(kind: TokenKind) -> u64 {
    if kind == TokenKind::Type {
        KW_TYPE
    } else if kind == TokenKind::Import {
        KW_IMPORT
    } else if kind == TokenKind::From {
        KW_FROM
    } else if kind == TokenKind::At {
        KW_AT
    } else if kind == TokenKind::ColonEqual {
        KW_COLONEQUAL
    } else if kind == TokenKind::FStringStart {
        KW_FSTRING
    } else if kind == TokenKind::TStringStart {
        KW_TSTRING
    } else if kind == TokenKind::Lbrace {
        KW_LBRACE
    } else if kind == TokenKind::Lsqb {
        KW_LSQB
    } else if kind == TokenKind::For {
        KW_FOR
    } else if kind == TokenKind::If {
        KW_IF
    } else if kind == TokenKind::Break {
        KW_BREAK
    } else if kind == TokenKind::Continue {
        KW_CONTINUE
    } else if kind == TokenKind::Return {
        KW_RETURN
    } else if kind == TokenKind::Star {
        KW_STAR
    } else {
        0
    }
}

/// Map a Ruff `TokenKind` to its gating keyword/delimiter bit (or `0` if ungated).
#[inline]
fn kw_bit(kind: TokenKind) -> u64 {
    let stmt_bit = kw_bit_stmt(kind);
    if stmt_bit != 0 {
        stmt_bit
    } else {
        kw_bit_expr(kind)
    }
}

/// Compute the mask of AST kinds guaranteed absent from the file given the observed keyword bitset.
fn mark_absent_nodes(seen: u64) -> KindMask {
    let mut absent = KindMask::EMPTY;
    for &(required_bits, kinds) in ABSENT_KIND_RULES {
        if (seen & required_bits) == 0 {
            absent.extend(kinds.iter().map(|&kind| syntax_types::kind_bits(kind)));
        }
    }
    absent
}

/// Previously observed lexical token kind for exact consecutive-token adjacency detection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PrevTokenKind {
    /// No preceding token has been observed in this stream yet.
    Absent,
    /// Immediately preceding token had this vocabulary kind.
    Kind(KindBits),
}

/// Exact single-pass accumulator mirroring canonical token emission order (`push_file_tokens`).
struct MaskAccumulator {
    /// Exact set of lexical token kinds (including `Extra::Whitespace`) emitted in this file.
    present: KindMask,
    /// Exact set of lexical token kinds appearing in two consecutive emitted or significant slots.
    adjacent: KindMask,
    /// Observed AST-gating keyword/delimiter bits.
    seen_kw: u64,
    /// Immediately preceding significant (non-trivia) token kind for `Navigation::Prior`.
    prev_sig: PrevTokenKind,
    /// Immediately preceding emitted token kind (including trivia/whitespace) for `Navigation::Prev`.
    prev_any: PrevTokenKind,
    /// Precomputed vocabulary kind bits for `Extra::Whitespace`.
    ws_bits: KindBits,
}

impl MaskAccumulator {
    /// Record one emitted `Extra::Whitespace` gap token.
    #[inline]
    fn record_ws(&mut self) {
        self.present.extend([self.ws_bits]);
        if self.prev_any == PrevTokenKind::Kind(self.ws_bits) {
            self.adjacent.extend([self.ws_bits]);
        }
        self.prev_any = PrevTokenKind::Kind(self.ws_bits);
    }

    /// Record one emitted `RuffToken` (updating both exact `prev_any` and significant `prev_sig`).
    #[inline]
    fn record_token(&mut self, kind: TokenKind) {
        self.seen_kw |= kw_bit(kind);
        let bits = schemas::token_kind_bits(kind);
        self.present.extend([bits]);
        if self.prev_any == PrevTokenKind::Kind(bits) {
            self.adjacent.extend([bits]);
        }
        self.prev_any = PrevTokenKind::Kind(bits);
        if !matches!(kind, TokenKind::Comment | TokenKind::NonLogicalNewline) {
            if self.prev_sig == PrevTokenKind::Kind(bits) {
                self.adjacent.extend([bits]);
            }
            self.prev_sig = PrevTokenKind::Kind(bits);
        }
    }
}

/// Active frame for iterative nested PEP 484 annotation token-mask scanning.
struct AnnScanFrame<'a> {
    /// Tokens of the active parsed annotation sub-AST.
    tokens: &'a [RuffToken],
    /// Next token index to inspect in `tokens`.
    tok_pos: usize,
    /// Start byte offset of the annotation expression.
    expr_start: u32,
    /// End byte offset of the annotation expression.
    expr_end: u32,
    /// Current byte cursor inside `expr_start..expr_end`.
    cur: u32,
    /// Nested child annotations owned by this sub-AST.
    child_anns: &'a [AnnotationIdx],
    /// Next child annotation index to flush.
    ann_pos: usize,
}

/// Closed outcome of building an [`AnnScanFrame`] (zero bare `Option`).
enum ScanFrameBuild<'a> {
    /// Annotation index was absent.
    Absent,
    /// Ready iterative frame for this annotation subtree.
    Frame(AnnScanFrame<'a>),
}

/// Construct one [`AnnScanFrame`] for `idx`, if present in `annotations`.
fn make_scan_frame(idx: AnnotationIdx, annotations: &StringAnnotations) -> ScanFrameBuild<'_> {
    let Some(entry) = annotations.entries.get(idx.0) else {
        return ScanFrameBuild::Absent;
    };
    let expr_range = entry.parsed.expr().range();
    let expr_start = expr_range.start().to_u32();
    let expr_end = expr_range.end().to_u32();
    let child_anns = annotations
        .sub_children
        .get(idx.0)
        .map_or(&[][..], Vec::as_slice);
    ScanFrameBuild::Frame(AnnScanFrame {
        tokens: entry.parsed.tokens(),
        tok_pos: 0_usize,
        expr_start,
        expr_end,
        cur: expr_start,
        child_anns,
        ann_pos: 0_usize,
    })
}

/// Iteratively scan one parsed PEP 484 stringized annotation subtree in exact canonical emission order.
fn scan_annotation_subtree(
    root_idx: AnnotationIdx,
    annotations: &StringAnnotations,
    acc: &mut MaskAccumulator,
) {
    let ScanFrameBuild::Frame(first) = make_scan_frame(root_idx, annotations) else {
        return;
    };
    let mut stack = vec![first];
    while let Some(frame) = stack.last_mut() {
        let Some(tok) = frame.tokens.get(frame.tok_pos) else {
            if let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos) {
                frame.ann_pos += 1;
                if let Some(entry) = annotations.entries.get(ann_idx.0) {
                    let p_lo = u32::from(entry.parent_span.start);
                    let p_hi = u32::from(entry.parent_span.end);
                    if p_lo >= frame.expr_start
                        && p_hi <= frame.expr_end
                        && let ScanFrameBuild::Frame(child) = make_scan_frame(ann_idx, annotations)
                    {
                        stack.push(child);
                    }
                }
                continue;
            }
            if frame.cur < frame.expr_end {
                acc.record_ws();
            }
            let popped = stack.pop();
            debug_assert!(popped.is_some(), "active annotation scan frame popped");
            continue;
        };
        let kind = tok.kind();
        let ts = tok.start().to_u32();
        let te = tok.end().to_u32();
        if kind == TokenKind::Comment || ts < frame.expr_start || te > frame.expr_end {
            frame.tok_pos += 1;
            continue;
        }
        if let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos)
            && let Some(entry) = annotations.entries.get(ann_idx.0)
            && u32::from(entry.parent_span.end) <= ts
        {
            frame.ann_pos += 1;
            let p_lo = u32::from(entry.parent_span.start);
            let p_hi = u32::from(entry.parent_span.end);
            if p_lo >= frame.expr_start
                && p_hi <= frame.expr_end
                && let ScanFrameBuild::Frame(child) = make_scan_frame(ann_idx, annotations)
            {
                stack.push(child);
            }
            continue;
        }
        frame.tok_pos += 1;
        if frame.cur < ts {
            acc.record_ws();
        }
        acc.record_token(kind);
        frame.cur = frame.cur.max(te);
    }
}

/// Flush annotations ending at or before `next_start` inside `[span_lo, span_hi]`.
fn flush_annotations_before(
    anns: &[AnnotationIdx],
    ann_pos: &mut usize,
    next_start: u32,
    span_lo: u32,
    span_hi: u32,
    annotations: &StringAnnotations,
    acc: &mut MaskAccumulator,
) {
    while let Some(&ann_idx) = anns.get(*ann_pos) {
        let Some(entry) = annotations.entries.get(ann_idx.0) else {
            *ann_pos += 1;
            continue;
        };
        let p_lo = u32::from(entry.parent_span.start);
        let p_hi = u32::from(entry.parent_span.end);
        if p_hi > next_start {
            break;
        }
        *ann_pos += 1;
        if p_lo >= span_lo && p_hi <= span_hi {
            scan_annotation_subtree(ann_idx, annotations, acc);
        }
    }
}

/// Flush all remaining annotations contained within `[span_lo, span_hi]`.
fn flush_annotations_remaining(
    anns: &[AnnotationIdx],
    ann_pos: &mut usize,
    span_lo: u32,
    span_hi: u32,
    annotations: &StringAnnotations,
    acc: &mut MaskAccumulator,
) {
    while let Some(&ann_idx) = anns.get(*ann_pos) {
        *ann_pos += 1;
        let Some(entry) = annotations.entries.get(ann_idx.0) else {
            continue;
        };
        let p_lo = u32::from(entry.parent_span.start);
        let p_hi = u32::from(entry.parent_span.end);
        if p_lo >= span_lo && p_hi <= span_hi {
            scan_annotation_subtree(ann_idx, annotations, acc);
        }
    }
}

/// Build exact per-file bitsets of present tokens, consecutive adjacent tokens, and absent AST kinds.
pub(in super::super) fn build_token_kind_masks(
    manifest_error: ManifestDiagnostic,
    source: SourceText<'_>,
    parsed_tokens: &[RuffToken],
    annotations: &StringAnnotations,
) -> TokenKindMasks {
    if matches!(manifest_error, ManifestDiagnostic::Invalid(_)) {
        let err_bits = syntax_types::kind_bits(Kind::Token(Token::Errortoken));
        let mut present = KindMask::EMPTY;
        present.extend([err_bits]);
        return TokenKindMasks {
            present,
            adjacent: KindMask::EMPTY,
            absent_nodes: mark_absent_nodes(0),
        };
    }
    let mut acc = MaskAccumulator {
        present: KindMask::EMPTY,
        adjacent: KindMask::EMPTY,
        seen_kw: 0_u64,
        prev_sig: PrevTokenKind::Absent,
        prev_any: PrevTokenKind::Absent,
        ws_bits: syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
    };
    let source_len = u32::try_from(source.0.len()).unwrap_or(u32::MAX);
    let main_anns = annotations.main_roots.as_slice();
    let mut ann_pos = 0_usize;
    let mut cursor = 0_u32;
    for tok in parsed_tokens {
        let ts = tok.start().to_u32();
        let te = tok.end().to_u32();
        if !main_anns.is_empty() {
            flush_annotations_before(
                main_anns,
                &mut ann_pos,
                ts,
                0,
                source_len,
                annotations,
                &mut acc,
            );
        }
        if cursor < ts {
            acc.record_ws();
        }
        acc.record_token(tok.kind());
        cursor = cursor.max(te);
    }
    if !main_anns.is_empty() {
        flush_annotations_remaining(
            main_anns,
            &mut ann_pos,
            0,
            source_len,
            annotations,
            &mut acc,
        );
    }
    if cursor < source_len {
        acc.record_ws();
    }
    TokenKindMasks {
        present: acc.present,
        adjacent: acc.adjacent,
        absent_nodes: mark_absent_nodes(acc.seen_kw),
    }
}
