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
use crate::lex_tokens::LexKind;
use crate::schema::{HsAsciiByte, HsSourceSlice, HsUnicodeScalar};
use crate::syntax::LexFlag;

/// Check whether an ASCII byte is a Haskell symbolic operator character (Haskell 2010 §2.2).
#[inline]
pub(crate) const fn is_ascii_symbol(byte: HsAsciiByte) -> LexFlag {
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
        LexFlag::Yes
    } else {
        LexFlag::No
    }
}

/// Check whether a Unicode scalar is a Haskell symbolic operator character.
#[inline]
pub(crate) fn is_unicode_symbol(ch: HsUnicodeScalar) -> LexFlag {
    if ch.0.is_ascii() {
        let mut buf = [0_u8; 4];
        let encoded = ch.0.encode_utf8(&mut buf);
        return match encoded.as_bytes().first() {
            Some(&byte) => is_ascii_symbol(HsAsciiByte(byte)),
            None => LexFlag::No,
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
        LexFlag::Yes
    } else {
        LexFlag::No
    }
}

/// Check whether an ASCII byte can continue a Haskell identifier (`[A-Za-z0-9_']`).
#[inline]
pub(crate) const fn is_ascii_ident_cont(byte: HsAsciiByte) -> LexFlag {
    if byte.0.is_ascii_alphanumeric() || byte.0 == b'_' || byte.0 == b'\'' {
        LexFlag::Yes
    } else {
        LexFlag::No
    }
}

/// Map a lowercase identifier spelling to a reserved Haskell keyword or `LexKind::VarId`.
pub(crate) fn classify_keyword(text: HsSourceSlice<'_>) -> LexKind {
    match text.0 {
        HS_KW_CASE => LexKind::KwCase,
        HS_KW_CLASS => LexKind::KwClass,
        HS_KW_DATA => LexKind::KwData,
        HS_KW_DEFAULT => LexKind::KwDefault,
        HS_KW_DERIVING => LexKind::KwDeriving,
        HS_KW_DO => LexKind::KwDo,
        HS_KW_ELSE => LexKind::KwElse,
        HS_KW_FOREIGN => LexKind::KwForeign,
        HS_KW_IF => LexKind::KwIf,
        HS_KW_IMPORT => LexKind::KwImport,
        HS_KW_IN => LexKind::KwIn,
        HS_KW_INFIX => LexKind::KwInfix,
        HS_KW_INFIXL => LexKind::KwInfixl,
        HS_KW_INFIXR => LexKind::KwInfixr,
        HS_KW_INSTANCE => LexKind::KwInstance,
        HS_KW_LET => LexKind::KwLet,
        HS_KW_MDO => LexKind::KwMdo,
        HS_KW_MODULE => LexKind::KwModule,
        HS_KW_NEWTYPE => LexKind::KwNewtype,
        HS_KW_OF => LexKind::KwOf,
        HS_KW_THEN => LexKind::KwThen,
        HS_KW_TYPE => LexKind::KwType,
        HS_KW_WHERE => LexKind::KwWhere,
        HS_KW_UNDERSCORE => LexKind::Underscore,
        _ => LexKind::VarId,
    }
}

/// Map a symbolic operator spelling to a reserved operator `LexKind`, `ConSym`, or `VarSym`.
pub(crate) fn classify_symbol(text: HsSourceSlice<'_>) -> LexKind {
    match text.0 {
        HS_SYM_EQ => LexKind::Equals,
        HS_SYM_ARROW | HS_SYM_ARROW_UNI => LexKind::Arrow,
        HS_SYM_LARROW | HS_SYM_LARROW_UNI => LexKind::LeftArrow,
        HS_SYM_FAT_ARROW | HS_SYM_FAT_ARROW_UNI => LexKind::FatArrow,
        HS_SYM_DCOLON | HS_SYM_DCOLON_UNI => LexKind::DoubleColon,
        HS_SYM_PIPE => LexKind::Pipe,
        HS_SYM_BSLASH | HS_SYM_LAMBDA_UNI => LexKind::Backslash,
        HS_SYM_AT => LexKind::At,
        HS_SYM_TILDE => LexKind::Tilde,
        HS_SYM_BANG => LexKind::Bang,
        HS_SYM_DOT => LexKind::Dot,
        HS_SYM_DOTDOT => LexKind::DotDot,
        HS_SYM_MINUS => LexKind::Minus,
        HS_SYM_DOLLAR | HS_SYM_DDOLLAR => LexKind::Dollar,
        HS_SYM_FORALL_UNI => LexKind::KwForallUnicode,
        HS_SYM_STAR_UNI => LexKind::StarUnicode,
        _ => {
            if text.0.starts_with(':') {
                LexKind::ConSym
            } else {
                LexKind::VarSym
            }
        }
    }
}
