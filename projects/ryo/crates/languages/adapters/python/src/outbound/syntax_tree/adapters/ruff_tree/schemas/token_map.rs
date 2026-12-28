//! Exhaustive O(1) mapping from `ruff_python_ast::token::TokenKind` to Ryo Python tokens.

use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::TokenKind;
use ryo_language::KindBits;

/// Expands exhaustive single-table O(1) `token_kind_bits` and `token_kind` functions from one map.
macro_rules! token_kind_map {
    (
        groups { $( [ $( $grp_src:ident ),+ $(,)? ] => $grp_dst:ident, )* }
        direct { $( $src:ident => $dst:ident, )* }
    ) => {
        /// Exhaustively map `ruff_python_ast::token::TokenKind` directly to compile-time `KindBits`.
        #[inline]
        pub(in super::super) const fn token_kind_bits(kind: TokenKind) -> KindBits {
            match kind {
                $( $( TokenKind::$grp_src )|+ => const {
                    syntax_types::kind_bits(Kind::Token(Token::$grp_dst))
                }, )*
                $( TokenKind::$src => const {
                    syntax_types::kind_bits(Kind::Token(Token::$dst))
                }, )*
            }
        }

        /// Exhaustively map `ruff_python_ast::token::TokenKind` into Ryo's Python `Kind` vocabulary.
        #[inline]
        pub(in super::super) const fn token_kind(kind: TokenKind) -> Kind {
            match kind {
                $( $( TokenKind::$grp_src )|+ => Kind::Token(Token::$grp_dst), )*
                $( TokenKind::$src => Kind::Token(Token::$dst), )*
            }
        }
    };
}

token_kind_map! {
    groups {
        [
            Identifier, And, As, Assert, Async, Await, Break, Class, Continue, Def, Del, Elif,
            Else, Except, False, Finally, For, From, Global, If, Import, In, Is, Lambda, None,
            Nonlocal, Not, Or, Pass, Raise, Return, True, Try, While, With, Yield, Case, Lazy,
            Match, Type,
        ] => Name,
        [Int, Float, Complex] => Number,
        [IpyEscapeCommand, Question, Unknown] => Errortoken,
    }
    direct {
        String => String,
        FStringStart => FstringStart,
        FStringMiddle => FstringMiddle,
        FStringEnd => FstringEnd,
        TStringStart => TstringStart,
        TStringMiddle => TstringMiddle,
        TStringEnd => TstringEnd,
        Comment => Comment,
        Newline => Newline,
        NonLogicalNewline => Nl,
        Indent => Indent,
        Dedent => Dedent,
        EndOfFile => Endmarker,
        Exclamation => Exclamation,
        Lpar => Lpar,
        Rpar => Rpar,
        Lsqb => Lsqb,
        Rsqb => Rsqb,
        Colon => Colon,
        Comma => Comma,
        Semi => Semi,
        Dot => Dot,
        Lbrace => Lbrace,
        Rbrace => Rbrace,
        Rarrow => Rarrow,
        Ellipsis => Ellipsis,
        Plus => Plus,
        Minus => Minus,
        Star => Star,
        Slash => Slash,
        Vbar => Vbar,
        Amper => Amper,
        Less => Less,
        Greater => Greater,
        Equal => Equal,
        Percent => Percent,
        Tilde => Tilde,
        CircumFlex => Circumflex,
        At => At,
        EqEqual => Eqequal,
        NotEqual => Notequal,
        LessEqual => Lessequal,
        GreaterEqual => Greaterequal,
        LeftShift => Leftshift,
        RightShift => Rightshift,
        DoubleStar => Doublestar,
        DoubleSlash => Doubleslash,
        ColonEqual => Colonequal,
        DoubleStarEqual => Doublestarequal,
        PlusEqual => Plusequal,
        MinusEqual => Minequal,
        StarEqual => Starequal,
        SlashEqual => Slashequal,
        PercentEqual => Percentequal,
        AmperEqual => Amperequal,
        VbarEqual => Vbarequal,
        CircumflexEqual => Circumflexequal,
        LeftShiftEqual => Leftshiftequal,
        RightShiftEqual => Rightshiftequal,
        DoubleSlashEqual => Doubleslashequal,
        AtEqual => Atequal,
    }
}
