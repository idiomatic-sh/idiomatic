//! Exhaustive O(1) mapping from `ruff_python_ast::token::TokenKind` to Ryo Python tokens.

use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::TokenKind;
use ryo_language::{Flag, KindBits};

/// Closed lookup result for splitting `TokenKind` mapping cleanly across helpers.
enum TokenLookup {
    /// Mapped Python vocabulary token.
    Mapped(Token),
    /// Not handled by this subset.
    Other,
}

/// Whether a Ruff token kind maps to Python's `NAME` token.
const fn is_name_token(kind: TokenKind) -> Flag {
    if matches!(
        kind,
        TokenKind::Identifier
            | TokenKind::And
            | TokenKind::As
            | TokenKind::Assert
            | TokenKind::Async
            | TokenKind::Await
            | TokenKind::Break
            | TokenKind::Class
            | TokenKind::Continue
            | TokenKind::Def
            | TokenKind::Del
            | TokenKind::Elif
            | TokenKind::Else
            | TokenKind::Except
            | TokenKind::False
            | TokenKind::Finally
            | TokenKind::For
            | TokenKind::From
            | TokenKind::Global
            | TokenKind::If
            | TokenKind::Import
            | TokenKind::In
            | TokenKind::Is
            | TokenKind::Lambda
            | TokenKind::None
            | TokenKind::Nonlocal
            | TokenKind::Not
            | TokenKind::Or
            | TokenKind::Pass
            | TokenKind::Raise
            | TokenKind::Return
            | TokenKind::True
            | TokenKind::Try
            | TokenKind::While
            | TokenKind::With
            | TokenKind::Yield
            | TokenKind::Case
            | TokenKind::Lazy
            | TokenKind::Match
            | TokenKind::Type
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Map literal, interpolated-string, and layout Ruff token kinds onto Ryo Python `Token`.
#[inline]
const fn literal_or_layout_token(kind: TokenKind) -> TokenLookup {
    if matches!(kind, TokenKind::Int | TokenKind::Float | TokenKind::Complex) {
        return TokenLookup::Mapped(Token::Number);
    }
    if matches!(kind, TokenKind::String) {
        return TokenLookup::Mapped(Token::String);
    }
    if matches!(kind, TokenKind::FStringStart) {
        return TokenLookup::Mapped(Token::FstringStart);
    }
    if matches!(kind, TokenKind::FStringMiddle) {
        return TokenLookup::Mapped(Token::FstringMiddle);
    }
    if matches!(kind, TokenKind::FStringEnd) {
        return TokenLookup::Mapped(Token::FstringEnd);
    }
    if matches!(kind, TokenKind::TStringStart) {
        return TokenLookup::Mapped(Token::TstringStart);
    }
    if matches!(kind, TokenKind::TStringMiddle) {
        return TokenLookup::Mapped(Token::TstringMiddle);
    }
    if matches!(kind, TokenKind::TStringEnd) {
        return TokenLookup::Mapped(Token::TstringEnd);
    }
    if matches!(kind, TokenKind::Comment) {
        return TokenLookup::Mapped(Token::Comment);
    }
    if matches!(kind, TokenKind::Newline) {
        return TokenLookup::Mapped(Token::Newline);
    }
    if matches!(kind, TokenKind::NonLogicalNewline) {
        return TokenLookup::Mapped(Token::Nl);
    }
    if matches!(kind, TokenKind::Indent) {
        return TokenLookup::Mapped(Token::Indent);
    }
    if matches!(kind, TokenKind::Dedent) {
        return TokenLookup::Mapped(Token::Dedent);
    }
    if matches!(kind, TokenKind::EndOfFile) {
        return TokenLookup::Mapped(Token::Endmarker);
    }
    TokenLookup::Other
}

/// Map delimiter and punctuation Ruff token kinds onto Ryo Python `Token`.
#[inline]
const fn delim_token(kind: TokenKind) -> TokenLookup {
    if matches!(kind, TokenKind::Exclamation) {
        return TokenLookup::Mapped(Token::Exclamation);
    }
    if matches!(kind, TokenKind::Lpar) {
        return TokenLookup::Mapped(Token::Lpar);
    }
    if matches!(kind, TokenKind::Rpar) {
        return TokenLookup::Mapped(Token::Rpar);
    }
    if matches!(kind, TokenKind::Lsqb) {
        return TokenLookup::Mapped(Token::Lsqb);
    }
    if matches!(kind, TokenKind::Rsqb) {
        return TokenLookup::Mapped(Token::Rsqb);
    }
    if matches!(kind, TokenKind::Colon) {
        return TokenLookup::Mapped(Token::Colon);
    }
    if matches!(kind, TokenKind::Comma) {
        return TokenLookup::Mapped(Token::Comma);
    }
    if matches!(kind, TokenKind::Semi) {
        return TokenLookup::Mapped(Token::Semi);
    }
    if matches!(kind, TokenKind::Dot) {
        return TokenLookup::Mapped(Token::Dot);
    }
    if matches!(kind, TokenKind::Lbrace) {
        return TokenLookup::Mapped(Token::Lbrace);
    }
    if matches!(kind, TokenKind::Rbrace) {
        return TokenLookup::Mapped(Token::Rbrace);
    }
    if matches!(kind, TokenKind::Rarrow) {
        return TokenLookup::Mapped(Token::Rarrow);
    }
    if matches!(kind, TokenKind::Ellipsis) {
        return TokenLookup::Mapped(Token::Ellipsis);
    }
    TokenLookup::Other
}

/// Map simple arithmetic and bitwise operator Ruff tokens.
#[inline]
const fn simple_operator_token(kind: TokenKind) -> TokenLookup {
    if matches!(kind, TokenKind::Plus) {
        return TokenLookup::Mapped(Token::Plus);
    }
    if matches!(kind, TokenKind::Minus) {
        return TokenLookup::Mapped(Token::Minus);
    }
    if matches!(kind, TokenKind::Star) {
        return TokenLookup::Mapped(Token::Star);
    }
    if matches!(kind, TokenKind::Slash) {
        return TokenLookup::Mapped(Token::Slash);
    }
    if matches!(kind, TokenKind::Vbar) {
        return TokenLookup::Mapped(Token::Vbar);
    }
    if matches!(kind, TokenKind::Amper) {
        return TokenLookup::Mapped(Token::Amper);
    }
    if matches!(kind, TokenKind::Less) {
        return TokenLookup::Mapped(Token::Less);
    }
    if matches!(kind, TokenKind::Greater) {
        return TokenLookup::Mapped(Token::Greater);
    }
    if matches!(kind, TokenKind::Equal) {
        return TokenLookup::Mapped(Token::Equal);
    }
    if matches!(kind, TokenKind::Percent) {
        return TokenLookup::Mapped(Token::Percent);
    }
    if matches!(kind, TokenKind::Tilde) {
        return TokenLookup::Mapped(Token::Tilde);
    }
    if matches!(kind, TokenKind::CircumFlex) {
        return TokenLookup::Mapped(Token::Circumflex);
    }
    if matches!(kind, TokenKind::At) {
        return TokenLookup::Mapped(Token::At);
    }
    TokenLookup::Other
}

/// Map multi-character comparison, shift, power, and floor-div operator Ruff tokens.
#[inline]
const fn multi_char_operator_token(kind: TokenKind) -> TokenLookup {
    if matches!(kind, TokenKind::EqEqual) {
        return TokenLookup::Mapped(Token::Eqequal);
    }
    if matches!(kind, TokenKind::NotEqual) {
        return TokenLookup::Mapped(Token::Notequal);
    }
    if matches!(kind, TokenKind::LessEqual) {
        return TokenLookup::Mapped(Token::Lessequal);
    }
    if matches!(kind, TokenKind::GreaterEqual) {
        return TokenLookup::Mapped(Token::Greaterequal);
    }
    if matches!(kind, TokenKind::LeftShift) {
        return TokenLookup::Mapped(Token::Leftshift);
    }
    if matches!(kind, TokenKind::RightShift) {
        return TokenLookup::Mapped(Token::Rightshift);
    }
    if matches!(kind, TokenKind::DoubleStar) {
        return TokenLookup::Mapped(Token::Doublestar);
    }
    if matches!(kind, TokenKind::DoubleSlash) {
        return TokenLookup::Mapped(Token::Doubleslash);
    }
    if matches!(kind, TokenKind::ColonEqual) {
        return TokenLookup::Mapped(Token::Colonequal);
    }
    TokenLookup::Other
}

/// Map augmented-assignment operator Ruff tokens.
#[inline]
const fn compound_operator_token(kind: TokenKind) -> Token {
    if matches!(kind, TokenKind::DoubleStarEqual) {
        return Token::Doublestarequal;
    }
    if matches!(kind, TokenKind::PlusEqual) {
        return Token::Plusequal;
    }
    if matches!(kind, TokenKind::MinusEqual) {
        return Token::Minequal;
    }
    if matches!(kind, TokenKind::StarEqual) {
        return Token::Starequal;
    }
    if matches!(kind, TokenKind::SlashEqual) {
        return Token::Slashequal;
    }
    if matches!(kind, TokenKind::PercentEqual) {
        return Token::Percentequal;
    }
    if matches!(kind, TokenKind::AmperEqual) {
        return Token::Amperequal;
    }
    if matches!(kind, TokenKind::VbarEqual) {
        return Token::Vbarequal;
    }
    if matches!(kind, TokenKind::CircumflexEqual) {
        return Token::Circumflexequal;
    }
    if matches!(kind, TokenKind::LeftShiftEqual) {
        return Token::Leftshiftequal;
    }
    if matches!(kind, TokenKind::RightShiftEqual) {
        return Token::Rightshiftequal;
    }
    if matches!(kind, TokenKind::DoubleSlashEqual) {
        return Token::Doubleslashequal;
    }
    if matches!(kind, TokenKind::AtEqual) {
        return Token::Atequal;
    }
    Token::Errortoken
}

/// Exhaustively map `ruff_python_ast::token::TokenKind` directly to `KindBits`.
#[inline]
pub(in super::super) const fn token_kind_bits(kind: TokenKind) -> KindBits {
    syntax_types::kind_bits(token_kind(kind))
}

/// Exhaustively map `ruff_python_ast::token::TokenKind` into Ryo's Python `Kind` vocabulary.
#[inline]
pub(in super::super) const fn token_kind(kind: TokenKind) -> Kind {
    if matches!(is_name_token(kind), Flag::Raised) {
        return Kind::Token(Token::Name);
    }
    if let TokenLookup::Mapped(tok) = literal_or_layout_token(kind) {
        return Kind::Token(tok);
    }
    if let TokenLookup::Mapped(tok) = delim_token(kind) {
        return Kind::Token(tok);
    }
    if let TokenLookup::Mapped(tok) = simple_operator_token(kind) {
        return Kind::Token(tok);
    }
    if let TokenLookup::Mapped(tok) = multi_char_operator_token(kind) {
        return Kind::Token(tok);
    }
    Kind::Token(compound_operator_token(kind))
}
