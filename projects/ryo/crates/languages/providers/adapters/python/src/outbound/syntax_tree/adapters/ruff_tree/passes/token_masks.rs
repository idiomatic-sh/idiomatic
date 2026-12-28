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
use strum::EnumCount as _;

/// Compile-time guarantee that all Python vocabulary kind codes fit inside four 64-bit words.
const PYTHON_KIND_WORDS_FIT: () = assert!(
    Node::COUNT + Token::COUNT + Extra::COUNT <= 256_usize,
    "Python vocabulary kind codes must fit within 256 bits"
);

/// Precomputed vocabulary kind bits for `Extra::Whitespace`.
const WS_BITS: KindBits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
/// Precomputed vocabulary kind bits for `Token::Errortoken`.
const ERROR_BITS: KindBits = syntax_types::kind_bits(Kind::Token(Token::Errortoken));

/// Bit flag for the `yield` keyword token.
const KW_YIELD: u32 = 1_u32 << 0_u32;
/// Bit flag for the `global` keyword token.
const KW_GLOBAL: u32 = 1_u32 << 1_u32;
/// Bit flag for the `nonlocal` keyword token.
const KW_NONLOCAL: u32 = 1_u32 << 2_u32;
/// Bit flag for the `pass` keyword token.
const KW_PASS: u32 = 1_u32 << 3_u32;
/// Bit flag for the `del` keyword token.
const KW_DEL: u32 = 1_u32 << 4_u32;
/// Bit flag for the `await` keyword token.
const KW_AWAIT: u32 = 1_u32 << 5_u32;
/// Bit flag for the `async` keyword token.
const KW_ASYNC: u32 = 1_u32 << 6_u32;
/// Bit flag for the `def` keyword token.
const KW_DEF: u32 = 1_u32 << 7_u32;
/// Bit flag for the `class` keyword token.
const KW_CLASS: u32 = 1_u32 << 8_u32;
/// Bit flag for the `lambda` keyword token.
const KW_LAMBDA: u32 = 1_u32 << 9_u32;
/// Bit flag for the `try` keyword token.
const KW_TRY: u32 = 1_u32 << 10_u32;
/// Bit flag for the `assert` keyword token.
const KW_ASSERT: u32 = 1_u32 << 11_u32;
/// Bit flag for the `raise` keyword token.
const KW_RAISE: u32 = 1_u32 << 12_u32;
/// Bit flag for the `while` keyword token.
const KW_WHILE: u32 = 1_u32 << 13_u32;
/// Bit flag for the `with` keyword token.
const KW_WITH: u32 = 1_u32 << 14_u32;
/// Bit flag for the `match` keyword token.
const KW_MATCH: u32 = 1_u32 << 15_u32;
/// Bit flag for the `type` keyword token.
const KW_TYPE: u32 = 1_u32 << 16_u32;
/// Bit flag for the `import` keyword token.
const KW_IMPORT: u32 = 1_u32 << 17_u32;
/// Bit flag for the `from` keyword token.
const KW_FROM: u32 = 1_u32 << 18_u32;
/// Bit flag for the `@` decorator/matmul punctuator token.
const KW_AT: u32 = 1_u32 << 19_u32;
/// Bit flag for the `:=` walrus operator token.
const KW_COLONEQUAL: u32 = 1_u32 << 20_u32;
/// Bit flag for an f-string start token.
const KW_FSTRING: u32 = 1_u32 << 21_u32;
/// Bit flag for a t-string start token.
const KW_TSTRING: u32 = 1_u32 << 22_u32;
/// Bit flag for the `{` delimiter token.
const KW_LBRACE: u32 = 1_u32 << 23_u32;
/// Bit flag for the `[` delimiter token.
const KW_LSQB: u32 = 1_u32 << 24_u32;
/// Bit flag for the `for` keyword token.
const KW_FOR: u32 = 1_u32 << 25_u32;
/// Bit flag for the `if` keyword token.
const KW_IF: u32 = 1_u32 << 26_u32;
/// Bit flag for the `break` keyword token.
const KW_BREAK: u32 = 1_u32 << 27_u32;
/// Bit flag for the `continue` keyword token.
const KW_CONTINUE: u32 = 1_u32 << 28_u32;
/// Bit flag for the `return` keyword token.
const KW_RETURN: u32 = 1_u32 << 29_u32;
/// Bit flag for the `*` operator token.
const KW_STAR: u32 = 1_u32 << 30_u32;

/// Pack a static slice of vocabulary `Kind`s into a compile-time 256-bit word mask.
const fn pack_kind_words(kinds: &[Kind]) -> [u64; 4] {
    let mut w0 = 0_u64;
    let mut w1 = 0_u64;
    let mut w2 = 0_u64;
    let mut w3 = 0_u64;
    let mut idx = 0_usize;
    while let Some(&kind) = kinds.split_at(idx).1.first() {
        let code = syntax_types::kind_bits(kind).0;
        let bit = 1_u64 << (code & 63_u16);
        match code >> 6_u16 {
            0_u16 => w0 |= bit,
            1_u16 => w1 |= bit,
            2_u16 => w2 |= bit,
            _ => w3 |= bit,
        }
        idx += 1_usize;
    }
    [w0, w1, w2, w3]
}

/// Static table mapping each gating keyword/delimiter bit to its precomputed 256-bit AST kind mask.
const ABSENT_KIND_RULES: &[(u32, [u64; 4])] = &[
    (
        KW_YIELD,
        pack_kind_words(&[Kind::Node(Node::Yield), Kind::Node(Node::YieldFrom)]),
    ),
    (KW_GLOBAL, pack_kind_words(&[Kind::Node(Node::Global)])),
    (KW_NONLOCAL, pack_kind_words(&[Kind::Node(Node::Nonlocal)])),
    (KW_PASS, pack_kind_words(&[Kind::Node(Node::Pass)])),
    (KW_DEL, pack_kind_words(&[Kind::Node(Node::Delete)])),
    (KW_AWAIT, pack_kind_words(&[Kind::Node(Node::Await)])),
    (
        KW_ASYNC,
        pack_kind_words(&[
            Kind::Node(Node::AsyncFunctionDef),
            Kind::Node(Node::AsyncFor),
            Kind::Node(Node::AsyncWith),
        ]),
    ),
    (
        KW_DEF,
        pack_kind_words(&[
            Kind::Node(Node::FunctionDef),
            Kind::Node(Node::AsyncFunctionDef),
        ]),
    ),
    (KW_CLASS, pack_kind_words(&[Kind::Node(Node::ClassDef)])),
    (KW_LAMBDA, pack_kind_words(&[Kind::Node(Node::Lambda)])),
    (
        KW_TRY,
        pack_kind_words(&[Kind::Node(Node::Try), Kind::Node(Node::ExceptHandler)]),
    ),
    (KW_ASSERT, pack_kind_words(&[Kind::Node(Node::Assert)])),
    (KW_RAISE, pack_kind_words(&[Kind::Node(Node::Raise)])),
    (KW_WHILE, pack_kind_words(&[Kind::Node(Node::While)])),
    (
        KW_WITH,
        pack_kind_words(&[
            Kind::Node(Node::With),
            Kind::Node(Node::AsyncWith),
            Kind::Node(Node::Withitem),
        ]),
    ),
    (
        KW_MATCH,
        pack_kind_words(&[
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
        ]),
    ),
    (KW_TYPE, pack_kind_words(&[Kind::Node(Node::TypeAlias)])),
    (
        KW_IMPORT,
        pack_kind_words(&[
            Kind::Node(Node::Import),
            Kind::Node(Node::ImportFrom),
            Kind::Node(Node::Alias),
        ]),
    ),
    (
        KW_FROM,
        pack_kind_words(&[Kind::Node(Node::ImportFrom), Kind::Node(Node::YieldFrom)]),
    ),
    (KW_AT, pack_kind_words(&[Kind::Extra(Extra::Decorator)])),
    (
        KW_COLONEQUAL,
        pack_kind_words(&[Kind::Node(Node::NamedExpr)]),
    ),
    (
        KW_FSTRING,
        pack_kind_words(&[
            Kind::Extra(Extra::FStringPart),
            Kind::Node(Node::FormattedValue),
        ]),
    ),
    (
        KW_FSTRING | KW_TSTRING,
        pack_kind_words(&[Kind::Node(Node::JoinedStr)]),
    ),
    (
        KW_TSTRING,
        pack_kind_words(&[
            Kind::Node(Node::TemplateStr),
            Kind::Extra(Extra::TStringPart),
            Kind::Node(Node::Interpolation),
        ]),
    ),
    (
        KW_LBRACE,
        pack_kind_words(&[
            Kind::Node(Node::Dict),
            Kind::Node(Node::Set),
            Kind::Node(Node::DictComp),
            Kind::Node(Node::SetComp),
        ]),
    ),
    (
        KW_LSQB,
        pack_kind_words(&[
            Kind::Node(Node::List),
            Kind::Node(Node::ListComp),
            Kind::Node(Node::Subscript),
            Kind::Node(Node::Slice),
            Kind::Extra(Extra::TypeParams),
            Kind::Node(Node::TypeVar),
            Kind::Node(Node::TypeVarTuple),
            Kind::Node(Node::ParamSpec),
        ]),
    ),
    (
        KW_FOR,
        pack_kind_words(&[
            Kind::Node(Node::For),
            Kind::Node(Node::AsyncFor),
            Kind::Node(Node::Comprehension),
            Kind::Node(Node::ListComp),
            Kind::Node(Node::SetComp),
            Kind::Node(Node::DictComp),
            Kind::Node(Node::GeneratorExp),
        ]),
    ),
    (
        KW_IF,
        pack_kind_words(&[
            Kind::Node(Node::If),
            Kind::Node(Node::IfExp),
            Kind::Extra(Extra::ElifElseClause),
        ]),
    ),
    (KW_BREAK, pack_kind_words(&[Kind::Node(Node::Break)])),
    (KW_CONTINUE, pack_kind_words(&[Kind::Node(Node::Continue)])),
    (KW_RETURN, pack_kind_words(&[Kind::Node(Node::Return)])),
    (KW_STAR, pack_kind_words(&[Kind::Node(Node::Starred)])),
];

/// Expands an exhaustive single-table `kw_bit(TokenKind) -> u32` lookup without a catch-all arm.
macro_rules! kw_bit_map {
    (
        gated { $( $src:ident => $bit:ident, )* }
        ungated { $( $other:ident ),* $(,)? }
    ) => {
        /// Map a Ruff `TokenKind` directly to its gating keyword/delimiter bit (or `0`) via one dense table.
        #[inline]
        const fn kw_bit(kind: TokenKind) -> u32 {
            match kind {
                $( TokenKind::$src => $bit, )*
                $( TokenKind::$other )|* => 0_u32,
            }
        }
    };
}

kw_bit_map! {
    gated {
        Yield => KW_YIELD,
        Global => KW_GLOBAL,
        Nonlocal => KW_NONLOCAL,
        Pass => KW_PASS,
        Del => KW_DEL,
        Await => KW_AWAIT,
        Async => KW_ASYNC,
        Def => KW_DEF,
        Class => KW_CLASS,
        Lambda => KW_LAMBDA,
        Try => KW_TRY,
        Assert => KW_ASSERT,
        Raise => KW_RAISE,
        While => KW_WHILE,
        With => KW_WITH,
        Match => KW_MATCH,
        Type => KW_TYPE,
        Import => KW_IMPORT,
        From => KW_FROM,
        At => KW_AT,
        ColonEqual => KW_COLONEQUAL,
        FStringStart => KW_FSTRING,
        TStringStart => KW_TSTRING,
        Lbrace => KW_LBRACE,
        Lsqb => KW_LSQB,
        For => KW_FOR,
        If => KW_IF,
        Break => KW_BREAK,
        Continue => KW_CONTINUE,
        Return => KW_RETURN,
        Star => KW_STAR,
    }
    ungated {
        Identifier, Int, Float, Complex, String, FStringMiddle, FStringEnd, TStringMiddle,
        TStringEnd, IpyEscapeCommand, Comment, Newline, NonLogicalNewline, Indent, Dedent,
        EndOfFile, Question, Exclamation, Lpar, Rpar, Rsqb, Colon, Comma, Semi, Plus, Minus,
        Slash, Vbar, Amper, Less, Greater, Equal, Dot, Percent, Rbrace, EqEqual, NotEqual,
        LessEqual, GreaterEqual, Tilde, CircumFlex, LeftShift, RightShift, DoubleStar,
        DoubleStarEqual, PlusEqual, MinusEqual, StarEqual, SlashEqual, PercentEqual, AmperEqual,
        VbarEqual, CircumflexEqual, LeftShiftEqual, RightShiftEqual, DoubleSlash,
        DoubleSlashEqual, AtEqual, Rarrow, Ellipsis, And, As, Elif, Else, Except, False,
        Finally, In, Is, None, Not, Or, True, Case, Lazy, Unknown,
    }
}

/// Iterator yielding every raised `KindBits` from a 256-bit `[u64; 4]` bitset.
struct BitWordsIter {
    /// Remaining 64-bit bitset words.
    words: [u64; 4],
    /// Current word index in `0..4`.
    word_idx: usize,
}

impl Iterator for BitWordsIter {
    type Item = KindBits;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while let Some(word) = self.words.get_mut(self.word_idx) {
            if *word != 0_u64 {
                let bit = usize::try_from(word.trailing_zeros()).ok()?;
                *word &= *word - 1_u64;
                let code = u16::try_from((self.word_idx << 6_u32) | bit).ok()?;
                return Some(KindBits(code));
            }
            self.word_idx += 1_usize;
        }
        None
    }
}

/// Convert a 256-bit `[u64; 4]` bitset into a canonical `KindMask` in one pass over raised bits.
#[inline]
fn words_to_kind_mask(words: [u64; 4]) -> KindMask {
    KindMask::from_iter(BitWordsIter {
        words,
        word_idx: 0_usize,
    })
}

/// Raise the bit for `bits` directly inside a 256-bit word array.
#[inline]
fn set_bit(words: &mut [u64; 4], bits: KindBits) {
    let idx = usize::from(u16::from(bits));
    if let Some(word) = words.get_mut(idx >> 6_u32) {
        *word |= 1_u64 << (idx & 63_usize);
    }
}

/// Compute the mask of AST kinds guaranteed absent from the file given the observed keyword bitset.
fn mark_absent_nodes(seen: u32) -> KindMask {
    let mut words = [0_u64; 4];
    for &(required_bits, rule_words) in ABSENT_KIND_RULES {
        if (seen & required_bits) == 0_u32 {
            words[0] |= rule_words[0];
            words[1] |= rule_words[1];
            words[2] |= rule_words[2];
            words[3] |= rule_words[3];
        }
    }
    words_to_kind_mask(words)
}

/// Previously observed lexical token kind for exact consecutive-token adjacency detection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PrevTokenKind {
    /// No preceding token has been observed in this stream yet.
    Absent,
    /// Immediately preceding token had this vocabulary kind.
    Kind(KindBits),
}

/// Whether an [`AnnScanFrame`] scans the main file stream or a nested annotation sub-AST.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScanFrameOrigin {
    /// Top-level file token stream (includes comments).
    MainFile,
    /// Parsed PEP 484 stringized annotation sub-AST (skips comments and out-of-range tokens).
    Annotation,
}

/// Active frame for unified iterative file + nested PEP 484 annotation token-mask scanning.
struct AnnScanFrame<'a> {
    /// Whether this frame is the main file or a nested annotation sub-AST.
    origin: ScanFrameOrigin,
    /// Tokens of the active parsed stream.
    tokens: &'a [RuffToken],
    /// Next token index to inspect in `tokens`.
    tok_pos: usize,
    /// Start byte offset of the frame span.
    expr_start: u32,
    /// End byte offset of the frame span.
    expr_end: u32,
    /// Current byte cursor inside `expr_start..expr_end`.
    cur: u32,
    /// Nested child annotations owned by this stream.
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

impl AnnScanFrame<'_> {
    /// Construct one [`AnnScanFrame`] for `idx`, if present in `annotations`.
    fn from_annotation(idx: AnnotationIdx, annotations: &StringAnnotations) -> ScanFrameBuild<'_> {
        let Some(entry) = annotations.entries.get(idx.0) else {
            return ScanFrameBuild::Absent;
        };
        let expr_range = entry.parsed.expr().range();
        let expr_start = expr_range.start().to_u32();
        let expr_end = expr_range.end().to_u32();
        let child_anns = match annotations.sub_children.get(idx.0) {
            Some(children) => children.as_slice(),
            None => &[],
        };
        ScanFrameBuild::Frame(AnnScanFrame {
            origin: ScanFrameOrigin::Annotation,
            tokens: entry.parsed.tokens(),
            tok_pos: 0_usize,
            expr_start,
            expr_end,
            cur: expr_start,
            child_anns,
            ann_pos: 0_usize,
        })
    }
}

/// Exact single-pass accumulator mirroring canonical token emission order (`push_file_tokens`).
struct MaskAccumulator {
    /// Raw 256-bit word set of lexical token kinds (including `Extra::Whitespace`) emitted in this file.
    present: [u64; 4],
    /// Raw 256-bit word set of lexical token kinds appearing in two consecutive emitted or significant slots.
    adjacent: [u64; 4],
    /// Observed AST-gating keyword/delimiter bits.
    seen_kw: u32,
    /// Immediately preceding significant (non-trivia) token kind for `Navigation::Prior`.
    prev_sig: PrevTokenKind,
    /// Immediately preceding emitted token kind (including trivia/whitespace) for `Navigation::Prev`.
    prev_any: PrevTokenKind,
}

impl MaskAccumulator {
    /// Record one emitted `Extra::Whitespace` gap token directly into bitwords.
    #[inline]
    fn record_ws(&mut self) {
        set_bit(&mut self.present, WS_BITS);
        if self.prev_any == PrevTokenKind::Kind(WS_BITS) {
            set_bit(&mut self.adjacent, WS_BITS);
        }
        self.prev_any = PrevTokenKind::Kind(WS_BITS);
    }

    /// Record one emitted `RuffToken` directly into bitwords.
    #[inline]
    fn record_token(&mut self, kind: TokenKind) {
        self.seen_kw |= kw_bit(kind);
        let bits = schemas::token_kind_bits(kind);
        set_bit(&mut self.present, bits);
        if self.prev_any == PrevTokenKind::Kind(bits) {
            set_bit(&mut self.adjacent, bits);
        }
        self.prev_any = PrevTokenKind::Kind(bits);
        if !matches!(kind, TokenKind::Comment | TokenKind::NonLogicalNewline) {
            if self.prev_sig == PrevTokenKind::Kind(bits) {
                set_bit(&mut self.adjacent, bits);
            }
            self.prev_sig = PrevTokenKind::Kind(bits);
        }
    }
    /// Drain the remaining main-file tokens when no pending annotations remain.
    #[inline]
    fn drain_main_tail(&mut self, frame: &mut AnnScanFrame<'_>) {
        if frame.origin == ScanFrameOrigin::MainFile
            && frame.child_anns.get(frame.ann_pos).is_none()
            && let Some(rest) = frame.tokens.get(frame.tok_pos..)
        {
            for tok in rest {
                let ts = tok.start().to_u32();
                if frame.cur < ts {
                    self.record_ws();
                }
                self.record_token(tok.kind());
                frame.cur = frame.cur.max(tok.end().to_u32());
            }
            frame.tok_pos = frame.tokens.len();
        }
    }

    /// Try to enter the next pending child annotation if its parent span ends by `limit`.
    fn try_enter_annotation<'a>(
        frame: &mut AnnScanFrame<'a>,
        annotations: &'a StringAnnotations,
        limit: u32,
    ) -> ScanFrameBuild<'a> {
        while let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos) {
            let Some(entry) = annotations.entries.get(ann_idx.0) else {
                frame.ann_pos += 1_usize;
                continue;
            };
            let p_hi = u32::from(entry.parent_span.end);
            if p_hi > limit {
                return ScanFrameBuild::Absent;
            }
            frame.ann_pos += 1_usize;
            let p_lo = u32::from(entry.parent_span.start);
            if p_lo >= frame.expr_start
                && p_hi <= frame.expr_end
                && let ScanFrameBuild::Frame(child) =
                    AnnScanFrame::from_annotation(ann_idx, annotations)
            {
                return ScanFrameBuild::Frame(child);
            }
        }
        ScanFrameBuild::Absent
    }

    /// Scan `root` and all nested PEP 484 annotation frames iteratively into bitwords.
    fn scan_frames(&mut self, root: AnnScanFrame<'_>, annotations: &StringAnnotations) {
        let mut frame = root;
        let mut parent_stack: Vec<AnnScanFrame<'_>> = Vec::new();
        loop {
            self.drain_main_tail(&mut frame);
            let next_tok = frame.tokens.get(frame.tok_pos).copied();
            match next_tok {
                None => {
                    if let ScanFrameBuild::Frame(child) =
                        Self::try_enter_annotation(&mut frame, annotations, u32::MAX)
                    {
                        parent_stack.push(core::mem::replace(&mut frame, child));
                        continue;
                    }
                    if frame.cur < frame.expr_end {
                        self.record_ws();
                    }
                    match parent_stack.pop() {
                        Some(parent) => frame = parent,
                        None => break,
                    }
                }
                Some(tok) => {
                    let kind = tok.kind();
                    let ts = tok.start().to_u32();
                    let te = tok.end().to_u32();
                    if frame.origin == ScanFrameOrigin::Annotation
                        && (kind == TokenKind::Comment
                            || ts < frame.expr_start
                            || te > frame.expr_end)
                    {
                        frame.tok_pos += 1_usize;
                        continue;
                    }
                    if let ScanFrameBuild::Frame(child) =
                        Self::try_enter_annotation(&mut frame, annotations, ts)
                    {
                        parent_stack.push(core::mem::replace(&mut frame, child));
                        continue;
                    }
                    frame.tok_pos += 1_usize;
                    if frame.cur < ts {
                        self.record_ws();
                    }
                    self.record_token(kind);
                    frame.cur = frame.cur.max(te);
                }
            }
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
    let () = PYTHON_KIND_WORDS_FIT;
    if matches!(manifest_error, ManifestDiagnostic::Invalid(_)) {
        let mut present = KindMask::EMPTY;
        present.extend([ERROR_BITS]);
        return TokenKindMasks {
            present,
            adjacent: KindMask::EMPTY,
            absent_nodes: mark_absent_nodes(0_u32),
        };
    }
    let mut acc = MaskAccumulator {
        present: [0_u64; 4],
        adjacent: [0_u64; 4],
        seen_kw: 0_u32,
        prev_sig: PrevTokenKind::Absent,
        prev_any: PrevTokenKind::Absent,
    };
    let source_len = u32::try_from(source.0.len()).unwrap_or(u32::MAX);
    let root = AnnScanFrame {
        origin: ScanFrameOrigin::MainFile,
        tokens: parsed_tokens,
        tok_pos: 0_usize,
        expr_start: 0_u32,
        expr_end: source_len,
        cur: 0_u32,
        child_anns: annotations.main_roots.as_slice(),
        ann_pos: 0_usize,
    };
    acc.scan_frames(root, annotations);
    TokenKindMasks {
        present: words_to_kind_mask(acc.present),
        adjacent: words_to_kind_mask(acc.adjacent),
        absent_nodes: mark_absent_nodes(acc.seen_kw),
    }
}
