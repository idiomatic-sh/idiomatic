//! Exact per-file token presence, consecutive adjacency, and keyword-gated AST absence masks.

use super::super::schemas;
use super::super::types::{AnnotationIdx, ManifestDiagnostic, PyTokenKindMasks, SourceText};
use super::dismantle::StringAnnotations;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, EMPTY_KIND_MASK};
use ryo_language::{KindBits, Offset};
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
/// Initial nested annotation scan stack capacity when sub-annotations are present.
const ANN_STACK_INIT_CAP: usize = 8_usize;

/// Bitset of observed AST-gating keyword and delimiter lexical tokens.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct KwBits(u32);

/// Raw 256-bit vocabulary kind bitset packed as four 64-bit words.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct KindBitWords([u64; 4]);

/// Word cursor inside a 256-bit [`KindBitWords`] array (`0..4`).
#[derive(Clone, Copy)]
#[repr(transparent)]
struct WordIdx(usize);

/// Token slice cursor inside one [`AnnScanFrame`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct TokCursor(usize);

/// Child annotation slice cursor inside one [`AnnScanFrame`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct AnnCursor(usize);

/// Mapping from a gating keyword bitset to the AST kinds guaranteed absent when it is unseen.
struct AbsentKindRule {
    /// Required gating keyword/delimiter bitmask.
    required_bits: KwBits,
    /// Precomputed 256-bit mask of AST kinds absent when `required_bits` is unseen.
    rule_words: KindBitWords,
}

/// Empty gating keyword bitmask.
const KW_NONE: KwBits = KwBits(0_u32);
/// Bit flag for the `yield` keyword token.
const KW_YIELD: KwBits = KwBits(1_u32 << 0_u32);
/// Bit flag for the `global` keyword token.
const KW_GLOBAL: KwBits = KwBits(1_u32 << 1_u32);
/// Bit flag for the `nonlocal` keyword token.
const KW_NONLOCAL: KwBits = KwBits(1_u32 << 2_u32);
/// Bit flag for the `pass` keyword token.
const KW_PASS: KwBits = KwBits(1_u32 << 3_u32);
/// Bit flag for the `del` keyword token.
const KW_DEL: KwBits = KwBits(1_u32 << 4_u32);
/// Bit flag for the `await` keyword token.
const KW_AWAIT: KwBits = KwBits(1_u32 << 5_u32);
/// Bit flag for the `async` keyword token.
const KW_ASYNC: KwBits = KwBits(1_u32 << 6_u32);
/// Bit flag for the `def` keyword token.
const KW_DEF: KwBits = KwBits(1_u32 << 7_u32);
/// Bit flag for the `class` keyword token.
const KW_CLASS: KwBits = KwBits(1_u32 << 8_u32);
/// Bit flag for the `lambda` keyword token.
const KW_LAMBDA: KwBits = KwBits(1_u32 << 9_u32);
/// Bit flag for the `try` keyword token.
const KW_TRY: KwBits = KwBits(1_u32 << 10_u32);
/// Bit flag for the `assert` keyword token.
const KW_ASSERT: KwBits = KwBits(1_u32 << 11_u32);
/// Bit flag for the `raise` keyword token.
const KW_RAISE: KwBits = KwBits(1_u32 << 12_u32);
/// Bit flag for the `while` keyword token.
const KW_WHILE: KwBits = KwBits(1_u32 << 13_u32);
/// Bit flag for the `with` keyword token.
const KW_WITH: KwBits = KwBits(1_u32 << 14_u32);
/// Bit flag for the `match` keyword token.
const KW_MATCH: KwBits = KwBits(1_u32 << 15_u32);
/// Bit flag for the `type` keyword token.
const KW_TYPE: KwBits = KwBits(1_u32 << 16_u32);
/// Bit flag for the `import` keyword token.
const KW_IMPORT: KwBits = KwBits(1_u32 << 17_u32);
/// Bit flag for the `from` keyword token.
const KW_FROM: KwBits = KwBits(1_u32 << 18_u32);
/// Bit flag for the `@` decorator/matmul punctuator token.
const KW_AT: KwBits = KwBits(1_u32 << 19_u32);
/// Bit flag for the `:=` walrus operator token.
const KW_COLONEQUAL: KwBits = KwBits(1_u32 << 20_u32);
/// Bit flag for an f-string start token.
const KW_FSTRING: KwBits = KwBits(1_u32 << 21_u32);
/// Bit flag for a t-string start token.
const KW_TSTRING: KwBits = KwBits(1_u32 << 22_u32);
/// Bit flag for the `{` delimiter token.
const KW_LBRACE: KwBits = KwBits(1_u32 << 23_u32);
/// Bit flag for the `[` delimiter token.
const KW_LSQB: KwBits = KwBits(1_u32 << 24_u32);
/// Bit flag for the `for` keyword token.
const KW_FOR: KwBits = KwBits(1_u32 << 25_u32);
/// Bit flag for the `if` keyword token.
const KW_IF: KwBits = KwBits(1_u32 << 26_u32);
/// Bit flag for the `break` keyword token.
const KW_BREAK: KwBits = KwBits(1_u32 << 27_u32);
/// Bit flag for the `continue` keyword token.
const KW_CONTINUE: KwBits = KwBits(1_u32 << 28_u32);
/// Bit flag for the `return` keyword token.
const KW_RETURN: KwBits = KwBits(1_u32 << 29_u32);
/// Bit flag for the `*` operator token.
const KW_STAR: KwBits = KwBits(1_u32 << 30_u32);

/// Pack a static slice of vocabulary `Kind`s into a compile-time 256-bit word mask.
const fn pack_kind_words(kinds: &[Kind]) -> KindBitWords {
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
    KindBitWords([w0, w1, w2, w3])
}

/// Static table mapping each gating keyword/delimiter bit to its precomputed 256-bit AST kind mask.
const ABSENT_KIND_RULES: &[AbsentKindRule] = &[
    AbsentKindRule {
        required_bits: KW_YIELD,
        rule_words: pack_kind_words(&[Kind::Node(Node::Yield), Kind::Node(Node::YieldFrom)]),
    },
    AbsentKindRule {
        required_bits: KW_GLOBAL,
        rule_words: pack_kind_words(&[Kind::Node(Node::Global)]),
    },
    AbsentKindRule {
        required_bits: KW_NONLOCAL,
        rule_words: pack_kind_words(&[Kind::Node(Node::Nonlocal)]),
    },
    AbsentKindRule {
        required_bits: KW_PASS,
        rule_words: pack_kind_words(&[Kind::Node(Node::Pass)]),
    },
    AbsentKindRule {
        required_bits: KW_DEL,
        rule_words: pack_kind_words(&[Kind::Node(Node::Delete)]),
    },
    AbsentKindRule {
        required_bits: KW_AWAIT,
        rule_words: pack_kind_words(&[Kind::Node(Node::Await)]),
    },
    AbsentKindRule {
        required_bits: KW_ASYNC,
        rule_words: pack_kind_words(&[
            Kind::Node(Node::AsyncFunctionDef),
            Kind::Node(Node::AsyncFor),
            Kind::Node(Node::AsyncWith),
        ]),
    },
    AbsentKindRule {
        required_bits: KW_DEF,
        rule_words: pack_kind_words(&[
            Kind::Node(Node::FunctionDef),
            Kind::Node(Node::AsyncFunctionDef),
        ]),
    },
    AbsentKindRule {
        required_bits: KW_CLASS,
        rule_words: pack_kind_words(&[Kind::Node(Node::ClassDef)]),
    },
    AbsentKindRule {
        required_bits: KW_LAMBDA,
        rule_words: pack_kind_words(&[Kind::Node(Node::Lambda)]),
    },
    AbsentKindRule {
        required_bits: KW_TRY,
        rule_words: pack_kind_words(&[Kind::Node(Node::Try), Kind::Node(Node::ExceptHandler)]),
    },
    AbsentKindRule {
        required_bits: KW_ASSERT,
        rule_words: pack_kind_words(&[Kind::Node(Node::Assert)]),
    },
    AbsentKindRule {
        required_bits: KW_RAISE,
        rule_words: pack_kind_words(&[Kind::Node(Node::Raise)]),
    },
    AbsentKindRule {
        required_bits: KW_WHILE,
        rule_words: pack_kind_words(&[Kind::Node(Node::While)]),
    },
    AbsentKindRule {
        required_bits: KW_WITH,
        rule_words: pack_kind_words(&[
            Kind::Node(Node::With),
            Kind::Node(Node::AsyncWith),
            Kind::Node(Node::Withitem),
        ]),
    },
    AbsentKindRule {
        required_bits: KW_MATCH,
        rule_words: pack_kind_words(&[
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
    },
    AbsentKindRule {
        required_bits: KW_TYPE,
        rule_words: pack_kind_words(&[Kind::Node(Node::TypeAlias)]),
    },
    AbsentKindRule {
        required_bits: KW_IMPORT,
        rule_words: pack_kind_words(&[
            Kind::Node(Node::Import),
            Kind::Node(Node::ImportFrom),
            Kind::Node(Node::Alias),
        ]),
    },
    AbsentKindRule {
        required_bits: KW_FROM,
        rule_words: pack_kind_words(&[Kind::Node(Node::ImportFrom), Kind::Node(Node::YieldFrom)]),
    },
    AbsentKindRule {
        required_bits: KW_AT,
        rule_words: pack_kind_words(&[Kind::Extra(Extra::Decorator)]),
    },
    AbsentKindRule {
        required_bits: KW_COLONEQUAL,
        rule_words: pack_kind_words(&[Kind::Node(Node::NamedExpr)]),
    },
    AbsentKindRule {
        required_bits: KW_FSTRING,
        rule_words: pack_kind_words(&[
            Kind::Extra(Extra::FStringPart),
            Kind::Node(Node::FormattedValue),
        ]),
    },
    AbsentKindRule {
        required_bits: KwBits(KW_FSTRING.0 | KW_TSTRING.0),
        rule_words: pack_kind_words(&[Kind::Node(Node::JoinedStr)]),
    },
    AbsentKindRule {
        required_bits: KW_TSTRING,
        rule_words: pack_kind_words(&[
            Kind::Node(Node::TemplateStr),
            Kind::Extra(Extra::TStringPart),
            Kind::Node(Node::Interpolation),
        ]),
    },
    AbsentKindRule {
        required_bits: KW_LBRACE,
        rule_words: pack_kind_words(&[
            Kind::Node(Node::Dict),
            Kind::Node(Node::Set),
            Kind::Node(Node::DictComp),
            Kind::Node(Node::SetComp),
        ]),
    },
    AbsentKindRule {
        required_bits: KW_LSQB,
        rule_words: pack_kind_words(&[
            Kind::Node(Node::List),
            Kind::Node(Node::ListComp),
            Kind::Node(Node::Subscript),
            Kind::Node(Node::Slice),
            Kind::Extra(Extra::TypeParams),
            Kind::Node(Node::TypeVar),
            Kind::Node(Node::TypeVarTuple),
            Kind::Node(Node::ParamSpec),
        ]),
    },
    AbsentKindRule {
        required_bits: KW_FOR,
        rule_words: pack_kind_words(&[
            Kind::Node(Node::For),
            Kind::Node(Node::AsyncFor),
            Kind::Node(Node::Comprehension),
            Kind::Node(Node::ListComp),
            Kind::Node(Node::SetComp),
            Kind::Node(Node::DictComp),
            Kind::Node(Node::GeneratorExp),
        ]),
    },
    AbsentKindRule {
        required_bits: KW_IF,
        rule_words: pack_kind_words(&[
            Kind::Node(Node::If),
            Kind::Node(Node::IfExp),
            Kind::Extra(Extra::ElifElseClause),
        ]),
    },
    AbsentKindRule {
        required_bits: KW_BREAK,
        rule_words: pack_kind_words(&[Kind::Node(Node::Break)]),
    },
    AbsentKindRule {
        required_bits: KW_CONTINUE,
        rule_words: pack_kind_words(&[Kind::Node(Node::Continue)]),
    },
    AbsentKindRule {
        required_bits: KW_RETURN,
        rule_words: pack_kind_words(&[Kind::Node(Node::Return)]),
    },
    AbsentKindRule {
        required_bits: KW_STAR,
        rule_words: pack_kind_words(&[Kind::Node(Node::Starred)]),
    },
];

/// Expands an exhaustive single-table `kw_bit(TokenKind) -> KwBits` lookup without a catch-all arm.
macro_rules! kw_bit_map {
    (
        gated { $( $src:ident => $bit:ident, )* }
        ungated { $( $other:ident ),* $(,)? }
    ) => {
        /// Map a Ruff `TokenKind` directly to its gating keyword/delimiter bit (or `KW_NONE`) via one dense table.
        #[inline]
        const fn kw_bit(kind: TokenKind) -> KwBits {
            match kind {
                $( TokenKind::$src => $bit, )*
                $( TokenKind::$other )|* => KW_NONE,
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

/// Iterator yielding every raised `KindBits` from a 256-bit [`KindBitWords`] bitset.
struct BitWordsIter {
    /// Remaining 64-bit bitset words.
    words: KindBitWords,
    /// Current word index in `0..4`.
    word_idx: WordIdx,
}

impl Iterator for BitWordsIter {
    type Item = KindBits;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while let Some(word) = self.words.0.get_mut(self.word_idx.0) {
            if *word != 0_u64 {
                let bit = match usize::try_from(word.trailing_zeros()) {
                    Ok(bit) => bit,
                    Err(_) => return None,
                };
                *word &= *word - 1_u64;
                let code = match u16::try_from((self.word_idx.0 << 6_u32) | bit) {
                    Ok(code) => code,
                    Err(_) => return None,
                };
                return Some(KindBits(code));
            }
            self.word_idx.0 += 1_usize;
        }
        None
    }
}

/// Convert a 256-bit [`KindBitWords`] bitset into a canonical `KindMask` in one pass over raised bits.
#[inline]
fn words_to_kind_mask(words: KindBitWords) -> KindMask {
    KindMask::from_iter(BitWordsIter {
        words,
        word_idx: WordIdx(0_usize),
    })
}

/// Compute the mask of AST kinds guaranteed absent from the file given the observed keyword bitset.
fn mark_absent_nodes(seen: KwBits) -> KindMask {
    let mut words = [0_u64; 4];
    for rule in ABSENT_KIND_RULES {
        if (seen.0 & rule.required_bits.0) == 0_u32 {
            words[0] |= rule.rule_words.0[0];
            words[1] |= rule.rule_words.0[1];
            words[2] |= rule.rule_words.0[2];
            words[3] |= rule.rule_words.0[3];
        }
    }
    words_to_kind_mask(KindBitWords(words))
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
    tok_pos: TokCursor,
    /// Start byte offset of the frame span.
    expr_start: Offset,
    /// End byte offset of the frame span.
    expr_end: Offset,
    /// Current byte cursor inside `expr_start..expr_end`.
    cur: Offset,
    /// Nested child annotations owned by this stream.
    child_anns: &'a [AnnotationIdx],
    /// Next child annotation index to flush.
    ann_pos: AnnCursor,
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
        let expr_start = Offset::from(expr_range.start().to_u32());
        let expr_end = Offset::from(expr_range.end().to_u32());
        let child_anns = match annotations.sub_children.get(idx.0) {
            Some(children) => children.as_slice(),
            None => &[],
        };
        ScanFrameBuild::Frame(AnnScanFrame {
            origin: ScanFrameOrigin::Annotation,
            tokens: entry.parsed.tokens(),
            tok_pos: TokCursor(0_usize),
            expr_start,
            expr_end,
            cur: expr_start,
            child_anns,
            ann_pos: AnnCursor(0_usize),
        })
    }
}

/// Exact single-pass accumulator mirroring canonical token emission order (`push_file_tokens`).
struct MaskAccumulator {
    /// Raw 256-bit word set of lexical token kinds (including `Extra::Whitespace`) emitted in this file.
    present: KindBitWords,
    /// Raw 256-bit word set of lexical token kinds appearing in two consecutive emitted or significant slots.
    adjacent: KindBitWords,
    /// Observed AST-gating keyword/delimiter bits.
    seen_kw: KwBits,
    /// Immediately preceding significant (non-trivia) token kind for `Navigation::Prior`.
    prev_sig: PrevTokenKind,
    /// Immediately preceding emitted token kind (including trivia/whitespace) for `Navigation::Prev`.
    prev_any: PrevTokenKind,
}

impl MaskAccumulator {
    /// Record one emitted `Extra::Whitespace` gap token directly into bitwords.
    #[inline]
    fn record_ws(&mut self) {
        let idx = usize::from(u16::from(WS_BITS));
        let word_idx = idx >> 6_u32;
        let bit = 1_u64 << (idx & 63_usize);
        if let Some(word) = self.present.0.get_mut(word_idx) {
            *word |= bit;
        }
        if self.prev_any == PrevTokenKind::Kind(WS_BITS)
            && let Some(word) = self.adjacent.0.get_mut(word_idx)
        {
            *word |= bit;
        }
        self.prev_any = PrevTokenKind::Kind(WS_BITS);
    }

    /// Record one emitted `RuffToken` directly into bitwords.
    #[inline]
    fn record_token(&mut self, kind: TokenKind) {
        self.seen_kw.0 |= kw_bit(kind).0;
        let bits = schemas::token_kind_bits(kind);
        let idx = usize::from(u16::from(bits));
        let word_idx = idx >> 6_u32;
        let bit = 1_u64 << (idx & 63_usize);
        if let Some(word) = self.present.0.get_mut(word_idx) {
            *word |= bit;
        }
        if self.prev_any == PrevTokenKind::Kind(bits)
            && let Some(word) = self.adjacent.0.get_mut(word_idx)
        {
            *word |= bit;
        }
        self.prev_any = PrevTokenKind::Kind(bits);
        if !matches!(kind, TokenKind::Comment | TokenKind::NonLogicalNewline) {
            if self.prev_sig == PrevTokenKind::Kind(bits)
                && let Some(word) = self.adjacent.0.get_mut(word_idx)
            {
                *word |= bit;
            }
            self.prev_sig = PrevTokenKind::Kind(bits);
        }
    }

    /// Scan `root` and all nested PEP 484 annotation frames iteratively into bitwords.
    fn scan_frames(&mut self, root: AnnScanFrame<'_>, annotations: &StringAnnotations) {
        let mut frame = root;
        let init_cap = if annotations.sub_children.is_empty() {
            0_usize
        } else {
            ANN_STACK_INIT_CAP
        };
        let mut parent_stack: Vec<AnnScanFrame<'_>> = Vec::with_capacity(init_cap);
        loop {
            let next_tok = frame.tokens.get(frame.tok_pos.0).copied();
            match next_tok {
                None => {
                    if let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos.0) {
                        frame.ann_pos.0 += 1_usize;
                        if let Some(entry) = annotations.entries.get(ann_idx.0)
                            && entry.parent_span.start >= frame.expr_start
                            && entry.parent_span.end <= frame.expr_end
                            && let ScanFrameBuild::Frame(child) =
                                AnnScanFrame::from_annotation(ann_idx, annotations)
                        {
                            parent_stack.push(core::mem::replace(&mut frame, child));
                        }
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
                    let ts = Offset::from(tok.start().to_u32());
                    let te = Offset::from(tok.end().to_u32());
                    if frame.origin == ScanFrameOrigin::Annotation
                        && (kind == TokenKind::Comment
                            || ts < frame.expr_start
                            || te > frame.expr_end)
                    {
                        frame.tok_pos.0 += 1_usize;
                        continue;
                    }
                    if let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos.0) {
                        match annotations.entries.get(ann_idx.0) {
                            None => {
                                frame.ann_pos.0 += 1_usize;
                                continue;
                            }
                            Some(entry) if entry.parent_span.end <= ts => {
                                frame.ann_pos.0 += 1_usize;
                                if entry.parent_span.start >= frame.expr_start
                                    && entry.parent_span.end <= frame.expr_end
                                    && let ScanFrameBuild::Frame(child) =
                                        AnnScanFrame::from_annotation(ann_idx, annotations)
                                {
                                    parent_stack.push(core::mem::replace(&mut frame, child));
                                }
                                continue;
                            }
                            Some(_) => {}
                        }
                    }
                    frame.tok_pos.0 += 1_usize;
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
) -> PyTokenKindMasks {
    let () = PYTHON_KIND_WORDS_FIT;
    if matches!(manifest_error, ManifestDiagnostic::Invalid(_)) {
        let mut present = EMPTY_KIND_MASK;
        present.extend([ERROR_BITS]);
        return PyTokenKindMasks {
            present,
            adjacent: EMPTY_KIND_MASK,
            absent_nodes: mark_absent_nodes(KW_NONE),
        };
    }
    let mut acc = MaskAccumulator {
        present: KindBitWords([0_u64; 4]),
        adjacent: KindBitWords([0_u64; 4]),
        seen_kw: KW_NONE,
        prev_sig: PrevTokenKind::Absent,
        prev_any: PrevTokenKind::Absent,
    };
    let source_len = match u32::try_from(source.0.len()) {
        Ok(len) => Offset::from(len),
        Err(_) => Offset::from(u32::MAX),
    };
    if annotations.main_roots.is_empty() {
        let mut cur = Offset::from(0_u32);
        for tok in parsed_tokens {
            let ts = Offset::from(tok.start().to_u32());
            if cur < ts {
                acc.record_ws();
            }
            acc.record_token(tok.kind());
            cur = cur.max(Offset::from(tok.end().to_u32()));
        }
        if cur < source_len {
            acc.record_ws();
        }
    } else {
        let root = AnnScanFrame {
            origin: ScanFrameOrigin::MainFile,
            tokens: parsed_tokens,
            tok_pos: TokCursor(0_usize),
            expr_start: Offset::from(0_u32),
            expr_end: source_len,
            cur: Offset::from(0_u32),
            child_anns: annotations.main_roots.as_slice(),
            ann_pos: AnnCursor(0_usize),
        };
        acc.scan_frames(root, annotations);
    }
    PyTokenKindMasks {
        present: words_to_kind_mask(acc.present),
        adjacent: words_to_kind_mask(acc.adjacent),
        absent_nodes: mark_absent_nodes(acc.seen_kw),
    }
}
