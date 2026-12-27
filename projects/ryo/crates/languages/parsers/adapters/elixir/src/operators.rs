//! Compact 1-byte Elixir operator tags, token projections, and precedence classification.

use crate::constants::{
    TOK_FLAG_FOLLOWED_BY_SPACE, TOK_FLAG_HEREDOC, TOK_FLAG_PRECEDED_BY_NEWLINE,
    TOK_FLAG_PRECEDED_BY_SPACE, TOK_FLAG_SINGLE_QUOTE,
};
use crate::frames::{ElixirInfixLookup, ElixirInfixOp};
use crate::syntax::{ElixirFlag, ElixirNodeKind};
use crate::tokens::{ElixirLexKind, ElixirLexToken, ElixirTokenKind, ElixirTokenLookup};
use ryo_parser::offset_to_usize;

/// Compact 1-byte Elixir operator tag stored 1-to-1 alongside flat preorder AST nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ElixirOperator {
    /// Node carries no operator token.
    None = 0,
    /// `|>`.
    Pipe = 1,
    /// `=`.
    Match = 2,
    /// `==`.
    Eq = 3,
    /// `!=`.
    Neq = 4,
    /// `===`.
    StrictEq = 5,
    /// `!==`.
    StrictNeq = 6,
    /// `=~`.
    RegexMatch = 7,
    /// `<`.
    Lt = 8,
    /// `>`.
    Gt = 9,
    /// `<=`.
    Le = 10,
    /// `>=`.
    Ge = 11,
    /// `&&`.
    And = 12,
    /// `||`.
    Or = 13,
    /// `&&&`.
    BitAnd = 14,
    /// `|||`.
    BitOr = 15,
    /// `^^^`.
    BitXor = 16,
    /// `~~~`.
    BitNot = 17,
    /// `and`.
    KwAnd = 18,
    /// `or`.
    KwOr = 19,
    /// `not`.
    KwNot = 20,
    /// `!`.
    Bang = 21,
    /// `in`.
    In = 22,
    /// `not in`.
    NotIn = 23,
    /// `+`.
    Plus = 24,
    /// `-`.
    Minus = 25,
    /// `*`.
    Star = 26,
    /// `/`.
    Slash = 27,
    /// `**`.
    Power = 28,
    /// `++`.
    PlusPlus = 29,
    /// `--`.
    MinusMinus = 30,
    /// `+++`.
    Plus3 = 31,
    /// `---`.
    Minus3 = 32,
    /// `<>`.
    Concat = 33,
    /// `..`.
    Range = 34,
    /// `//`.
    Step = 35,
    /// `<-`.
    LeftArrow = 36,
    /// `->`.
    Arrow = 37,
    /// `=>`.
    FatArrow = 38,
    /// `\\`.
    Default = 39,
    /// `when`.
    When = 40,
    /// `::`.
    DoubleColon = 41,
    /// `|`.
    Bar = 42,
    /// `&`.
    Amp = 43,
    /// `@`.
    At = 44,
    /// `^`.
    Caret = 45,
    /// `.`.
    Dot = 46,
    /// `<<<`.
    ArrowL3 = 47,
    /// `>>>`.
    ArrowR3 = 48,
    /// `<<~`.
    ArrowLTilde = 49,
    /// `~>>`.
    ArrowRTilde = 50,
    /// `<~`.
    LtTilde = 51,
    /// `~>`.
    TildeGt = 52,
    /// `<~>`.
    LtTildeGt = 53,
    /// `<|>`.
    Choice = 54,
}

impl ElixirOperator {
    /// Canonical Elixir source spelling of this operator, or `""` for [`Self::None`].
    #[must_use = "returns the canonical Elixir spelling of this operator"]
    #[inline]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Pipe => "|>",
            Self::Match => "=",
            Self::Eq => "==",
            Self::Neq => "!=",
            Self::StrictEq => "===",
            Self::StrictNeq => "!==",
            Self::RegexMatch => "=~",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Le => "<=",
            Self::Ge => ">=",
            Self::And => "&&",
            Self::Or => "||",
            Self::BitAnd => "&&&",
            Self::BitOr => "|||",
            Self::BitXor => "^^^",
            Self::BitNot => "~~~",
            Self::KwAnd => "and",
            Self::KwOr => "or",
            Self::KwNot => "not",
            Self::Bang => "!",
            Self::In => "in",
            Self::NotIn => "not in",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Star => "*",
            Self::Slash => "/",
            Self::Power => "**",
            Self::PlusPlus => "++",
            Self::MinusMinus => "--",
            Self::Plus3 => "+++",
            Self::Minus3 => "---",
            Self::Concat => "<>",
            Self::Range => "..",
            Self::Step => "//",
            Self::LeftArrow => "<-",
            Self::Arrow => "->",
            Self::FatArrow => "=>",
            Self::Default => "\\\\",
            Self::When => "when",
            Self::DoubleColon => "::",
            Self::Bar => "|",
            Self::Amp => "&",
            Self::At => "@",
            Self::Caret => "^",
            Self::Dot => ".",
            Self::ArrowL3 => "<<<",
            Self::ArrowR3 => ">>>",
            Self::ArrowLTilde => "<<~",
            Self::ArrowRTilde => "~>>",
            Self::LtTilde => "<~",
            Self::TildeGt => "~>",
            Self::LtTildeGt => "<~>",
            Self::Choice => "<|>",
        }
    }

    /// Map this operator tag to its [`ElixirTokenLookup`].
    #[must_use = "returns the vocabulary token kind for this operator"]
    #[inline]
    pub const fn token_kind(self) -> ElixirTokenLookup {
        match self {
            Self::None => ElixirTokenLookup::Absent,
            Self::Pipe => ElixirTokenLookup::Present(ElixirTokenKind::OpPipe),
            Self::Match => ElixirTokenLookup::Present(ElixirTokenKind::OpMatch),
            Self::Eq => ElixirTokenLookup::Present(ElixirTokenKind::OpEq),
            Self::Neq => ElixirTokenLookup::Present(ElixirTokenKind::OpNeq),
            Self::StrictEq => ElixirTokenLookup::Present(ElixirTokenKind::OpStrictEq),
            Self::StrictNeq => ElixirTokenLookup::Present(ElixirTokenKind::OpStrictNeq),
            Self::RegexMatch => ElixirTokenLookup::Present(ElixirTokenKind::OpRegexMatch),
            Self::Lt => ElixirTokenLookup::Present(ElixirTokenKind::OpLt),
            Self::Gt => ElixirTokenLookup::Present(ElixirTokenKind::OpGt),
            Self::Le => ElixirTokenLookup::Present(ElixirTokenKind::OpLe),
            Self::Ge => ElixirTokenLookup::Present(ElixirTokenKind::OpGe),
            Self::And => ElixirTokenLookup::Present(ElixirTokenKind::OpAnd),
            Self::Or => ElixirTokenLookup::Present(ElixirTokenKind::OpOr),
            Self::BitAnd => ElixirTokenLookup::Present(ElixirTokenKind::OpBitAnd),
            Self::BitOr => ElixirTokenLookup::Present(ElixirTokenKind::OpBitOr),
            Self::BitXor => ElixirTokenLookup::Present(ElixirTokenKind::OpBitXor),
            Self::BitNot => ElixirTokenLookup::Present(ElixirTokenKind::OpBitNot),
            Self::KwAnd => ElixirTokenLookup::Present(ElixirTokenKind::OpKwAnd),
            Self::KwOr => ElixirTokenLookup::Present(ElixirTokenKind::OpKwOr),
            Self::KwNot => ElixirTokenLookup::Present(ElixirTokenKind::OpKwNot),
            Self::Bang => ElixirTokenLookup::Present(ElixirTokenKind::OpBang),
            Self::In => ElixirTokenLookup::Present(ElixirTokenKind::OpIn),
            Self::NotIn => ElixirTokenLookup::Present(ElixirTokenKind::OpNotIn),
            Self::Plus => ElixirTokenLookup::Present(ElixirTokenKind::OpPlus),
            Self::Minus => ElixirTokenLookup::Present(ElixirTokenKind::OpMinus),
            Self::Star => ElixirTokenLookup::Present(ElixirTokenKind::OpStar),
            Self::Slash => ElixirTokenLookup::Present(ElixirTokenKind::OpSlash),
            Self::Power => ElixirTokenLookup::Present(ElixirTokenKind::OpPower),
            Self::PlusPlus => ElixirTokenLookup::Present(ElixirTokenKind::OpPlusPlus),
            Self::MinusMinus => ElixirTokenLookup::Present(ElixirTokenKind::OpMinusMinus),
            Self::Plus3 => ElixirTokenLookup::Present(ElixirTokenKind::OpPlus3),
            Self::Minus3 => ElixirTokenLookup::Present(ElixirTokenKind::OpMinus3),
            Self::Concat => ElixirTokenLookup::Present(ElixirTokenKind::OpConcat),
            Self::Range => ElixirTokenLookup::Present(ElixirTokenKind::OpRange),
            Self::Step => ElixirTokenLookup::Present(ElixirTokenKind::OpStep),
            Self::LeftArrow => ElixirTokenLookup::Present(ElixirTokenKind::OpLeftArrow),
            Self::Arrow => ElixirTokenLookup::Present(ElixirTokenKind::OpArrow),
            Self::FatArrow => ElixirTokenLookup::Present(ElixirTokenKind::OpFatArrow),
            Self::Default => ElixirTokenLookup::Present(ElixirTokenKind::OpDefault),
            Self::When => ElixirTokenLookup::Present(ElixirTokenKind::OpWhen),
            Self::DoubleColon => ElixirTokenLookup::Present(ElixirTokenKind::OpDoubleColon),
            Self::Bar => ElixirTokenLookup::Present(ElixirTokenKind::OpBar),
            Self::Amp => ElixirTokenLookup::Present(ElixirTokenKind::OpAmp),
            Self::At => ElixirTokenLookup::Present(ElixirTokenKind::OpAt),
            Self::Caret => ElixirTokenLookup::Present(ElixirTokenKind::OpCaret),
            Self::Dot => ElixirTokenLookup::Present(ElixirTokenKind::OpDot),
            Self::ArrowL3 => ElixirTokenLookup::Present(ElixirTokenKind::OpArrowL3),
            Self::ArrowR3 => ElixirTokenLookup::Present(ElixirTokenKind::OpArrowR3),
            Self::ArrowLTilde => ElixirTokenLookup::Present(ElixirTokenKind::OpArrowLTilde),
            Self::ArrowRTilde => ElixirTokenLookup::Present(ElixirTokenKind::OpArrowRTilde),
            Self::LtTilde => ElixirTokenLookup::Present(ElixirTokenKind::OpLtTilde),
            Self::TildeGt => ElixirTokenLookup::Present(ElixirTokenKind::OpTildeGt),
            Self::LtTildeGt => ElixirTokenLookup::Present(ElixirTokenKind::OpLtTildeGt),
            Self::Choice => ElixirTokenLookup::Present(ElixirTokenKind::OpChoice),
        }
    }
}

/// Map a leaf [`ElixirNodeKind`] to its direct lexical [`ElixirTokenKind`].
#[must_use = "returns the lexical token kind for a leaf AST node"]
#[inline]
pub const fn leaf_token_for_node(node: ElixirNodeKind) -> ElixirTokenLookup {
    match node {
        ElixirNodeKind::Identifier => ElixirTokenLookup::Present(ElixirTokenKind::IdentifierLex),
        ElixirNodeKind::Alias => ElixirTokenLookup::Present(ElixirTokenKind::AliasLex),
        ElixirNodeKind::Atom => ElixirTokenLookup::Present(ElixirTokenKind::AtomLex),
        ElixirNodeKind::Keyword => ElixirTokenLookup::Present(ElixirTokenKind::KeywordLex),
        ElixirNodeKind::Integer => ElixirTokenLookup::Present(ElixirTokenKind::IntegerLex),
        ElixirNodeKind::Float => ElixirTokenLookup::Present(ElixirTokenKind::FloatLex),
        ElixirNodeKind::Char => ElixirTokenLookup::Present(ElixirTokenKind::CharLex),
        ElixirNodeKind::Boolean => ElixirTokenLookup::Present(ElixirTokenKind::BooleanLex),
        ElixirNodeKind::Nil => ElixirTokenLookup::Present(ElixirTokenKind::NilLex),
        ElixirNodeKind::OperatorIdentifier => {
            ElixirTokenLookup::Present(ElixirTokenKind::OperatorIdentifierLex)
        }
        ElixirNodeKind::QuotedContent => {
            ElixirTokenLookup::Present(ElixirTokenKind::QuotedContentLex)
        }
        ElixirNodeKind::EscapeSequence => {
            ElixirTokenLookup::Present(ElixirTokenKind::EscapeSequenceLex)
        }
        ElixirNodeKind::SigilName => ElixirTokenLookup::Present(ElixirTokenKind::SigilNameLex),
        ElixirNodeKind::SigilModifiers => {
            ElixirTokenLookup::Present(ElixirTokenKind::SigilModifiersLex)
        }
        ElixirNodeKind::Source
        | ElixirNodeKind::AccessCall
        | ElixirNodeKind::AfterBlock
        | ElixirNodeKind::AnonymousFunction
        | ElixirNodeKind::Arguments
        | ElixirNodeKind::BinaryOperator
        | ElixirNodeKind::Bitstring
        | ElixirNodeKind::Block
        | ElixirNodeKind::Body
        | ElixirNodeKind::Call
        | ElixirNodeKind::CatchBlock
        | ElixirNodeKind::Charlist
        | ElixirNodeKind::DoBlock
        | ElixirNodeKind::Dot
        | ElixirNodeKind::ElseBlock
        | ElixirNodeKind::Interpolation
        | ElixirNodeKind::Keywords
        | ElixirNodeKind::List
        | ElixirNodeKind::Map
        | ElixirNodeKind::MapContent
        | ElixirNodeKind::Pair
        | ElixirNodeKind::QuotedAtom
        | ElixirNodeKind::QuotedKeyword
        | ElixirNodeKind::RescueBlock
        | ElixirNodeKind::Sigil
        | ElixirNodeKind::StabClause
        | ElixirNodeKind::String
        | ElixirNodeKind::Struct
        | ElixirNodeKind::Tuple
        | ElixirNodeKind::UnaryOperator => ElixirTokenLookup::Absent,
    }
}

/// Map a lexical token to its direct unnamed/punctuation [`ElixirTokenKind`].
#[must_use = "returns the vocabulary token kind for an unnamed lexical token"]
#[inline]
pub fn lex_to_token(tok: ElixirLexToken, source: &str) -> ElixirTokenLookup {
    let op = op_of_lex_kind(tok.kind);
    if op != ElixirOperator::None {
        return op.token_kind();
    }
    if matches!(
        tok.kind,
        ElixirLexKind::SigilOpen | ElixirLexKind::QuotedEnd
    ) {
        return delim_token_for_slice(tok, source);
    }
    non_op_lex_to_token(tok.kind)
}

/// Map a non-operator, non-quoted-delimiter [`ElixirLexKind`] to its direct [`ElixirTokenKind`].
#[inline]
fn non_op_lex_to_token(kind: ElixirLexKind) -> ElixirTokenLookup {
    const MAP: [(ElixirLexKind, ElixirTokenKind); 28] = [
        (ElixirLexKind::KwDo, ElixirTokenKind::KwDo),
        (ElixirLexKind::KwEnd, ElixirTokenKind::KwEnd),
        (ElixirLexKind::KwFn, ElixirTokenKind::KwFn),
        (ElixirLexKind::KwAfter, ElixirTokenKind::KwAfter),
        (ElixirLexKind::KwCatch, ElixirTokenKind::KwCatch),
        (ElixirLexKind::KwElse, ElixirTokenKind::KwElse),
        (ElixirLexKind::KwRescue, ElixirTokenKind::KwRescue),
        (ElixirLexKind::KwTrue, ElixirTokenKind::KwTrue),
        (ElixirLexKind::KwFalse, ElixirTokenKind::KwFalse),
        (ElixirLexKind::KwNil, ElixirTokenKind::KwNil),
        (ElixirLexKind::LParen, ElixirTokenKind::LParen),
        (ElixirLexKind::RParen, ElixirTokenKind::RParen),
        (ElixirLexKind::LBracket, ElixirTokenKind::LBracket),
        (ElixirLexKind::RBracket, ElixirTokenKind::RBracket),
        (ElixirLexKind::LBrace, ElixirTokenKind::LBrace),
        (ElixirLexKind::RBrace, ElixirTokenKind::RBrace),
        (ElixirLexKind::InterpEnd, ElixirTokenKind::RBrace),
        (ElixirLexKind::LBitstring, ElixirTokenKind::LBitstring),
        (ElixirLexKind::RBitstring, ElixirTokenKind::RBitstring),
        (ElixirLexKind::Percent, ElixirTokenKind::Percent),
        (ElixirLexKind::Comma, ElixirTokenKind::Comma),
        (ElixirLexKind::Semicolon, ElixirTokenKind::Semicolon),
        (ElixirLexKind::Colon, ElixirTokenKind::Colon),
        (ElixirLexKind::QuotedAtomColon, ElixirTokenKind::Colon),
        (ElixirLexKind::SigilTilde, ElixirTokenKind::Tilde),
        (ElixirLexKind::InterpStart, ElixirTokenKind::InterpStart),
        (ElixirLexKind::StringStart, ElixirTokenKind::DoubleQuote),
        (ElixirLexKind::CharlistStart, ElixirTokenKind::SingleQuote),
    ];
    for &(lex_k, tok_k) in &MAP {
        if lex_k == kind {
            return ElixirTokenLookup::Present(tok_k);
        }
    }
    ElixirTokenLookup::Absent
}

/// Map a sigil or quoted delimiter token (`SigilOpen` / `QuotedEnd`) to its [`ElixirTokenKind`].
fn delim_token_for_slice(tok: ElixirLexToken, source: &str) -> ElixirTokenLookup {
    const DELIMS: [(&str, ElixirTokenKind); 14] = [
        ("\"", ElixirTokenKind::DoubleQuote),
        ("\"\"\"", ElixirTokenKind::DoubleQuote),
        ("'", ElixirTokenKind::SingleQuote),
        ("'''", ElixirTokenKind::SingleQuote),
        ("/", ElixirTokenKind::OpSlash),
        ("|", ElixirTokenKind::OpBar),
        ("(", ElixirTokenKind::LParen),
        (")", ElixirTokenKind::RParen),
        ("[", ElixirTokenKind::LBracket),
        ("]", ElixirTokenKind::RBracket),
        ("{", ElixirTokenKind::LBrace),
        ("}", ElixirTokenKind::RBrace),
        ("<", ElixirTokenKind::OpLt),
        (">", ElixirTokenKind::OpGt),
    ];
    if (tok.flags & TOK_FLAG_HEREDOC) != 0_u8 {
        if (tok.flags & TOK_FLAG_SINGLE_QUOTE) != 0_u8 {
            return ElixirTokenLookup::Present(ElixirTokenKind::SingleQuote);
        }
        return ElixirTokenLookup::Present(ElixirTokenKind::DoubleQuote);
    }
    let (Ok(start), Ok(end)) = (offset_to_usize(tok.start), offset_to_usize(tok.end)) else {
        return ElixirTokenLookup::Absent;
    };
    let Some(slice) = source.get(start..end) else {
        return ElixirTokenLookup::Absent;
    };
    for &(pat, tok_kind) in &DELIMS {
        if slice == pat {
            return ElixirTokenLookup::Present(tok_kind);
        }
    }
    ElixirTokenLookup::Absent
}

/// Map an [`ElixirLexKind`] operator token to its [`ElixirOperator`].
#[inline]
pub(crate) const fn op_of_lex_kind(kind: ElixirLexKind) -> ElixirOperator {
    match kind {
        ElixirLexKind::OpPipe => ElixirOperator::Pipe,
        ElixirLexKind::OpMatch => ElixirOperator::Match,
        ElixirLexKind::OpEq => ElixirOperator::Eq,
        ElixirLexKind::OpNeq => ElixirOperator::Neq,
        ElixirLexKind::OpStrictEq => ElixirOperator::StrictEq,
        ElixirLexKind::OpStrictNeq => ElixirOperator::StrictNeq,
        ElixirLexKind::OpRegexMatch => ElixirOperator::RegexMatch,
        ElixirLexKind::OpLt => ElixirOperator::Lt,
        ElixirLexKind::OpGt => ElixirOperator::Gt,
        ElixirLexKind::OpLe => ElixirOperator::Le,
        ElixirLexKind::OpGe => ElixirOperator::Ge,
        ElixirLexKind::OpAnd => ElixirOperator::And,
        ElixirLexKind::OpOr => ElixirOperator::Or,
        ElixirLexKind::OpBitAnd => ElixirOperator::BitAnd,
        ElixirLexKind::OpBitOr => ElixirOperator::BitOr,
        ElixirLexKind::OpBitXor => ElixirOperator::BitXor,
        ElixirLexKind::OpBitNot => ElixirOperator::BitNot,
        ElixirLexKind::OpKwAnd => ElixirOperator::KwAnd,
        ElixirLexKind::OpKwOr => ElixirOperator::KwOr,
        ElixirLexKind::OpKwNot => ElixirOperator::KwNot,
        ElixirLexKind::OpBang => ElixirOperator::Bang,
        ElixirLexKind::OpIn => ElixirOperator::In,
        ElixirLexKind::OpPlus => ElixirOperator::Plus,
        ElixirLexKind::OpMinus => ElixirOperator::Minus,
        ElixirLexKind::OpStar => ElixirOperator::Star,
        ElixirLexKind::OpSlash => ElixirOperator::Slash,
        ElixirLexKind::OpPower => ElixirOperator::Power,
        ElixirLexKind::OpPlusPlus => ElixirOperator::PlusPlus,
        ElixirLexKind::OpMinusMinus => ElixirOperator::MinusMinus,
        ElixirLexKind::OpPlus3 => ElixirOperator::Plus3,
        ElixirLexKind::OpMinus3 => ElixirOperator::Minus3,
        ElixirLexKind::OpConcat => ElixirOperator::Concat,
        ElixirLexKind::OpRange => ElixirOperator::Range,
        ElixirLexKind::OpStep => ElixirOperator::Step,
        ElixirLexKind::OpLeftArrow => ElixirOperator::LeftArrow,
        ElixirLexKind::OpArrow => ElixirOperator::Arrow,
        ElixirLexKind::OpFatArrow => ElixirOperator::FatArrow,
        ElixirLexKind::OpDefault => ElixirOperator::Default,
        ElixirLexKind::OpWhen => ElixirOperator::When,
        ElixirLexKind::OpDoubleColon => ElixirOperator::DoubleColon,
        ElixirLexKind::OpBar => ElixirOperator::Bar,
        ElixirLexKind::OpAmp => ElixirOperator::Amp,
        ElixirLexKind::OpAt => ElixirOperator::At,
        ElixirLexKind::OpCaret => ElixirOperator::Caret,
        ElixirLexKind::OpDot => ElixirOperator::Dot,
        ElixirLexKind::OpArrowL3 => ElixirOperator::ArrowL3,
        ElixirLexKind::OpArrowR3 => ElixirOperator::ArrowR3,
        ElixirLexKind::OpArrowLTilde => ElixirOperator::ArrowLTilde,
        ElixirLexKind::OpArrowRTilde => ElixirOperator::ArrowRTilde,
        ElixirLexKind::OpLtTilde => ElixirOperator::LtTilde,
        ElixirLexKind::OpTildeGt => ElixirOperator::TildeGt,
        ElixirLexKind::OpLtTildeGt => ElixirOperator::LtTildeGt,
        ElixirLexKind::OpChoice => ElixirOperator::Choice,
        ElixirLexKind::Eof
        | ElixirLexKind::Ident
        | ElixirLexKind::Alias
        | ElixirLexKind::Atom
        | ElixirLexKind::Keyword
        | ElixirLexKind::Integer
        | ElixirLexKind::Float
        | ElixirLexKind::Char
        | ElixirLexKind::Ellipsis
        | ElixirLexKind::KwDo
        | ElixirLexKind::KwEnd
        | ElixirLexKind::KwFn
        | ElixirLexKind::KwAfter
        | ElixirLexKind::KwCatch
        | ElixirLexKind::KwElse
        | ElixirLexKind::KwRescue
        | ElixirLexKind::KwTrue
        | ElixirLexKind::KwFalse
        | ElixirLexKind::KwNil
        | ElixirLexKind::LParen
        | ElixirLexKind::RParen
        | ElixirLexKind::LBracket
        | ElixirLexKind::RBracket
        | ElixirLexKind::LBrace
        | ElixirLexKind::RBrace
        | ElixirLexKind::LBitstring
        | ElixirLexKind::RBitstring
        | ElixirLexKind::Percent
        | ElixirLexKind::Comma
        | ElixirLexKind::Semicolon
        | ElixirLexKind::Colon
        | ElixirLexKind::StringStart
        | ElixirLexKind::CharlistStart
        | ElixirLexKind::QuotedAtomColon
        | ElixirLexKind::SigilTilde
        | ElixirLexKind::SigilName
        | ElixirLexKind::SigilOpen
        | ElixirLexKind::QuotedContent
        | ElixirLexKind::EscapeSequence
        | ElixirLexKind::InterpStart
        | ElixirLexKind::InterpEnd
        | ElixirLexKind::QuotedEnd
        | ElixirLexKind::SigilModifiers => ElixirOperator::None,
    }
}

/// Closed infix binding-power lookup without bare `Option`.
#[derive(Clone, Copy)]
enum ElixirBpPair {
    /// Left and right binding powers for a single-token binary operator.
    Pair(u8, u8),
    /// Token is not a single-token binary operator.
    None,
}

/// Classify `cur` (and `next` for `not in`) as an Elixir binary infix operator.
pub(crate) fn classify_infix(cur: ElixirLexToken, next: ElixirLexToken) -> ElixirInfixLookup {
    if (cur.flags & TOK_FLAG_PRECEDED_BY_NEWLINE) != 0_u8
        && matches!(cur.kind, ElixirLexKind::OpPlus | ElixirLexKind::OpMinus)
        && (cur.flags & TOK_FLAG_FOLLOWED_BY_SPACE) == 0_u8
    {
        return ElixirInfixLookup::None;
    }
    if cur.kind == ElixirLexKind::OpKwNot && next.kind == ElixirLexKind::OpIn {
        return ElixirInfixLookup::Op(ElixirInfixOp {
            left_bp: 52_u8,
            right_bp: 53_u8,
            op: ElixirOperator::NotIn,
            tok_count: 2_u8,
        });
    }
    let op = op_of_lex_kind(cur.kind);
    let ElixirBpPair::Pair(left_bp, right_bp) = infix_binding_power(op) else {
        return ElixirInfixLookup::None;
    };
    ElixirInfixLookup::Op(ElixirInfixOp {
        left_bp,
        right_bp,
        op,
        tok_count: 1_u8,
    })
}

/// Lookup `(left_bp, right_bp)` for single-token Elixir binary operators.
const fn infix_binding_power(op: ElixirOperator) -> ElixirBpPair {
    match op {
        ElixirOperator::LeftArrow | ElixirOperator::Default => ElixirBpPair::Pair(10_u8, 11_u8),
        ElixirOperator::When => ElixirBpPair::Pair(14_u8, 13_u8),
        ElixirOperator::DoubleColon => ElixirBpPair::Pair(18_u8, 17_u8),
        ElixirOperator::Bar => ElixirBpPair::Pair(22_u8, 21_u8),
        ElixirOperator::FatArrow => ElixirBpPair::Pair(24_u8, 23_u8),
        ElixirOperator::Match => ElixirBpPair::Pair(28_u8, 27_u8),
        ElixirOperator::Or | ElixirOperator::BitOr | ElixirOperator::KwOr => {
            ElixirBpPair::Pair(32_u8, 33_u8)
        }
        ElixirOperator::And | ElixirOperator::BitAnd | ElixirOperator::KwAnd => {
            ElixirBpPair::Pair(36_u8, 37_u8)
        }
        ElixirOperator::Eq
        | ElixirOperator::Neq
        | ElixirOperator::RegexMatch
        | ElixirOperator::StrictEq
        | ElixirOperator::StrictNeq => ElixirBpPair::Pair(40_u8, 41_u8),
        ElixirOperator::Lt | ElixirOperator::Gt | ElixirOperator::Le | ElixirOperator::Ge => {
            ElixirBpPair::Pair(44_u8, 45_u8)
        }
        ElixirOperator::Pipe
        | ElixirOperator::ArrowL3
        | ElixirOperator::ArrowR3
        | ElixirOperator::ArrowLTilde
        | ElixirOperator::ArrowRTilde
        | ElixirOperator::LtTilde
        | ElixirOperator::TildeGt
        | ElixirOperator::LtTildeGt
        | ElixirOperator::Choice => ElixirBpPair::Pair(48_u8, 49_u8),
        ElixirOperator::In | ElixirOperator::NotIn => ElixirBpPair::Pair(52_u8, 53_u8),
        ElixirOperator::BitXor => ElixirBpPair::Pair(56_u8, 57_u8),
        ElixirOperator::Step => ElixirBpPair::Pair(58_u8, 57_u8),
        ElixirOperator::Range
        | ElixirOperator::PlusPlus
        | ElixirOperator::MinusMinus
        | ElixirOperator::Plus3
        | ElixirOperator::Minus3
        | ElixirOperator::Concat => ElixirBpPair::Pair(60_u8, 59_u8),
        ElixirOperator::Plus | ElixirOperator::Minus => ElixirBpPair::Pair(64_u8, 65_u8),
        ElixirOperator::Star | ElixirOperator::Slash => ElixirBpPair::Pair(68_u8, 69_u8),
        ElixirOperator::Power => ElixirBpPair::Pair(76_u8, 77_u8),
        ElixirOperator::None
        | ElixirOperator::BitNot
        | ElixirOperator::KwNot
        | ElixirOperator::Bang
        | ElixirOperator::Arrow
        | ElixirOperator::Amp
        | ElixirOperator::At
        | ElixirOperator::Caret
        | ElixirOperator::Dot => ElixirBpPair::None,
    }
}

/// Whether `tok` can begin a parenless call argument after an identifier or remote dot call.
pub(crate) fn can_start_parenless_arg(tok: ElixirLexToken, next: ElixirLexToken) -> ElixirFlag {
    if (tok.flags & TOK_FLAG_PRECEDED_BY_NEWLINE) != 0_u8 {
        return ElixirFlag::No;
    }
    if matches!(tok.kind, ElixirLexKind::OpPlus | ElixirLexKind::OpMinus) {
        if (tok.flags & TOK_FLAG_PRECEDED_BY_SPACE) != 0_u8
            && (tok.flags & TOK_FLAG_FOLLOWED_BY_SPACE) == 0_u8
        {
            return ElixirFlag::Yes;
        }
        return ElixirFlag::No;
    }
    if tok.kind == ElixirLexKind::OpKwNot && next.kind == ElixirLexKind::OpIn {
        return ElixirFlag::No;
    }
    if matches!(
        tok.kind,
        ElixirLexKind::Ident
            | ElixirLexKind::Alias
            | ElixirLexKind::Atom
            | ElixirLexKind::Keyword
            | ElixirLexKind::Integer
            | ElixirLexKind::Float
            | ElixirLexKind::Char
            | ElixirLexKind::Ellipsis
            | ElixirLexKind::KwFn
            | ElixirLexKind::KwTrue
            | ElixirLexKind::KwFalse
            | ElixirLexKind::KwNil
            | ElixirLexKind::OpBang
            | ElixirLexKind::OpKwNot
            | ElixirLexKind::OpCaret
            | ElixirLexKind::OpBitNot
            | ElixirLexKind::OpAt
            | ElixirLexKind::OpAmp
            | ElixirLexKind::LParen
            | ElixirLexKind::LBracket
            | ElixirLexKind::LBrace
            | ElixirLexKind::LBitstring
            | ElixirLexKind::Percent
            | ElixirLexKind::StringStart
            | ElixirLexKind::CharlistStart
            | ElixirLexKind::QuotedAtomColon
            | ElixirLexKind::SigilTilde
    ) {
        ElixirFlag::Yes
    } else {
        ElixirFlag::No
    }
}

/// Whether `kind` is an operator that can appear as an `operator_identifier` after `.` or `&`.
pub(crate) const fn is_operator_ident_kind(kind: ElixirLexKind) -> ElixirFlag {
    let op = op_of_lex_kind(kind);
    if matches!(op, ElixirOperator::None | ElixirOperator::Dot) {
        ElixirFlag::No
    } else {
        ElixirFlag::Yes
    }
}
