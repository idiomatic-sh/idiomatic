//! Pure Haskell 2010 + GHC keyword, symbol, and character classifiers.

use crate::constants::{
    HS_KW_CASE, HS_KW_CLASS, HS_KW_DATA, HS_KW_DEFAULT, HS_KW_DERIVING, HS_KW_DO, HS_KW_ELSE,
    HS_KW_FOREIGN, HS_KW_IF, HS_KW_IMPORT, HS_KW_IN, HS_KW_INFIX, HS_KW_INFIXL, HS_KW_INFIXR,
    HS_KW_INSTANCE, HS_KW_LET, HS_KW_MDO, HS_KW_MODULE, HS_KW_NEWTYPE, HS_KW_OF, HS_KW_THEN,
    HS_KW_TYPE, HS_KW_UNDERSCORE, HS_KW_WHERE, HS_SYM_ARROW, HS_SYM_ARROW_UNI, HS_SYM_AT,
    HS_SYM_BANG, HS_SYM_BSLASH, HS_SYM_DCOLON, HS_SYM_DCOLON_UNI, HS_SYM_DDOLLAR, HS_SYM_DOLLAR,
    HS_SYM_DOT, HS_SYM_DOTDOT, HS_SYM_EQ, HS_SYM_FAT_ARROW, HS_SYM_FAT_ARROW_UNI,
    HS_SYM_FORALL_UNI, HS_SYM_LAMBDA_UNI, HS_SYM_LARROW, HS_SYM_LARROW_UNI, HS_SYM_MINUS,
    HS_SYM_PIPE, HS_SYM_STAR_UNI, HS_SYM_TILDE,
};
use crate::lex_tokens::HaskellLexKind;
use crate::schema::{HsAsciiByte, HsSourceSlice, HsUnicodeScalar};
use crate::syntax::HaskellFlag;

/// Check whether an ASCII byte is a Haskell symbolic operator character (Haskell 2010 §2.2).
#[inline]
pub(crate) const fn is_ascii_symbol(byte: HsAsciiByte) -> HaskellFlag {
    if matches!(
        byte.0,
        b'!' | b'#'
            | b'$'
            | b'%'
            | b'&'
            | b'*'
            | b'+'
            | b'.'
            | b'/'
            | b'<'
            | b'='
            | b'>'
            | b'?'
            | b'@'
            | b'\\'
            | b'^'
            | b'|'
            | b'-'
            | b'~'
            | b':'
    ) {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Check whether a Unicode scalar is a Haskell symbolic operator character.
#[inline]
pub(crate) fn is_unicode_symbol(ch: HsUnicodeScalar) -> HaskellFlag {
    if ch.0.is_ascii() {
        let mut buf = [0_u8; 4];
        let encoded = ch.0.encode_utf8(&mut buf);
        return match encoded.as_bytes().first() {
            Some(&byte) => is_ascii_symbol(HsAsciiByte(byte)),
            None => HaskellFlag::No,
        };
    }
    if matches!(
        ch.0,
        '∀' | '→'
            | '←'
            | '⇒'
            | '∷'
            | '★'
            | '∘'
            | 'λ'
            | '×'
            | '÷'
            | '≤'
            | '≥'
            | '≠'
            | '≡'
            | '∈'
            | '∉'
            | '∧'
            | '∨'
            | '¬'
            | '⊕'
            | '⊗'
            | '⊥'
            | '⊤'
            | '⊢'
            | '⊨'
            | '⟨'
            | '⟩'
            | '≪'
            | '≫'
            | '•'
            | '·'
    ) || (!ch.0.is_alphanumeric()
        && !ch.0.is_whitespace()
        && !ch.0.is_control()
        && !matches!(
            ch.0,
            '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '`' | '\'' | '"' | '_'
        ))
    {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Check whether an ASCII byte can continue a Haskell identifier (`[A-Za-z0-9_']`).
#[inline]
pub(crate) const fn is_ascii_ident_cont(byte: HsAsciiByte) -> HaskellFlag {
    if byte.0.is_ascii_alphanumeric() || byte.0 == b'_' || byte.0 == b'\'' {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Map a lowercase identifier spelling to a reserved Haskell keyword or `HaskellLexKind::VarId`.
pub(crate) fn classify_keyword(text: HsSourceSlice<'_>) -> HaskellLexKind {
    match text.0 {
        HS_KW_CASE => HaskellLexKind::KwCase,
        HS_KW_CLASS => HaskellLexKind::KwClass,
        HS_KW_DATA => HaskellLexKind::KwData,
        HS_KW_DEFAULT => HaskellLexKind::KwDefault,
        HS_KW_DERIVING => HaskellLexKind::KwDeriving,
        HS_KW_DO => HaskellLexKind::KwDo,
        HS_KW_ELSE => HaskellLexKind::KwElse,
        HS_KW_FOREIGN => HaskellLexKind::KwForeign,
        HS_KW_IF => HaskellLexKind::KwIf,
        HS_KW_IMPORT => HaskellLexKind::KwImport,
        HS_KW_IN => HaskellLexKind::KwIn,
        HS_KW_INFIX => HaskellLexKind::KwInfix,
        HS_KW_INFIXL => HaskellLexKind::KwInfixl,
        HS_KW_INFIXR => HaskellLexKind::KwInfixr,
        HS_KW_INSTANCE => HaskellLexKind::KwInstance,
        HS_KW_LET => HaskellLexKind::KwLet,
        HS_KW_MDO => HaskellLexKind::KwMdo,
        HS_KW_MODULE => HaskellLexKind::KwModule,
        HS_KW_NEWTYPE => HaskellLexKind::KwNewtype,
        HS_KW_OF => HaskellLexKind::KwOf,
        HS_KW_THEN => HaskellLexKind::KwThen,
        HS_KW_TYPE => HaskellLexKind::KwType,
        HS_KW_WHERE => HaskellLexKind::KwWhere,
        HS_KW_UNDERSCORE => HaskellLexKind::Underscore,
        _ => HaskellLexKind::VarId,
    }
}

/// Map a symbolic operator spelling to a reserved operator `HaskellLexKind`, `ConSym`, or `VarSym`.
pub(crate) fn classify_symbol(text: HsSourceSlice<'_>) -> HaskellLexKind {
    match text.0 {
        HS_SYM_EQ => HaskellLexKind::Equals,
        HS_SYM_ARROW | HS_SYM_ARROW_UNI => HaskellLexKind::Arrow,
        HS_SYM_LARROW | HS_SYM_LARROW_UNI => HaskellLexKind::LeftArrow,
        HS_SYM_FAT_ARROW | HS_SYM_FAT_ARROW_UNI => HaskellLexKind::FatArrow,
        HS_SYM_DCOLON | HS_SYM_DCOLON_UNI => HaskellLexKind::DoubleColon,
        HS_SYM_PIPE => HaskellLexKind::Pipe,
        HS_SYM_BSLASH | HS_SYM_LAMBDA_UNI => HaskellLexKind::Backslash,
        HS_SYM_AT => HaskellLexKind::At,
        HS_SYM_TILDE => HaskellLexKind::Tilde,
        HS_SYM_BANG => HaskellLexKind::Bang,
        HS_SYM_DOT => HaskellLexKind::Dot,
        HS_SYM_DOTDOT => HaskellLexKind::DotDot,
        HS_SYM_MINUS => HaskellLexKind::Minus,
        HS_SYM_DOLLAR | HS_SYM_DDOLLAR => HaskellLexKind::Dollar,
        HS_SYM_FORALL_UNI => HaskellLexKind::KwForallUnicode,
        HS_SYM_STAR_UNI => HaskellLexKind::StarUnicode,
        _ => {
            if text.0.starts_with(':') {
                HaskellLexKind::ConSym
            } else {
                HaskellLexKind::VarSym
            }
        }
    }
}
