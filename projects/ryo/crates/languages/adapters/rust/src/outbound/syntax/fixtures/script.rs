//! A syntax tree written by hand in the language's own kinds: its nodes and tokens, and the text they spell. The tests of the domain
//! build the tree they read from one, so they depend on no parser.

use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::Output;
use ryo_language::{
    Builders as _, BuildersService, ByteSlice, Elements, NameText, Offset, ReportText, Symbols,
    TableBuilder,
};

/// A piece of a tree written by hand.
#[derive(Clone, Debug)]
pub(crate) enum Piece {
    /// A node, with the pieces under it.
    Node(Kind, Vec<Piece>),
    /// A token with its spelling and optional explicit decoded value.
    Token(Kind, &'static str, Option<&'static str>),
    /// Something the parser said it could not read, at this point of the text.
    Error(&'static str),
}

/// A node of this kind holding these pieces.
#[must_use = "constructs a scripted syntax node"]
pub(crate) fn node(kind: Kind, children: Vec<Piece>) -> Piece {
    Piece::Node(kind, children)
}

/// A token of this kind spelling this text.
#[must_use = "constructs a scripted syntax token"]
pub(crate) const fn token(kind: Kind, text: &'static str) -> Piece {
    Piece::Token(kind, text, None)
}

/// A whitespace token spelling `text`.
#[must_use = "constructs a scripted whitespace token"]
pub(crate) const fn space(text: &'static str) -> Piece {
    Piece::Token(Kind::Token(Token::Whitespace), text, None)
}

/// `piece`, a node, with the parser's complaint added after what it holds.
#[must_use = "attaches a diagnostic error to a scripted syntax node"]
pub(crate) fn with_error(piece: Piece, message: &'static str) -> Piece {
    match piece {
        Piece::Node(kind, mut children) => {
            children.push(Piece::Error(message));
            Piece::Node(kind, children)
        }
        kept @ (Piece::Token(..) | Piece::Error(_)) => kept,
    }
}

/// The text the tokens of `piece` spell, in order.
#[must_use = "collects the source text spelled by a scripted tree"]
pub(crate) fn text_of(piece: &Piece) -> String {
    match piece {
        Piece::Node(_, children) => children.iter().map(text_of).collect(),
        Piece::Token(_, text, _) => (*text).to_owned(),
        Piece::Error(_) => String::new(),
    }
}

/// Read a scripted value for escapes, otherwise decode a plain quoted string.
fn decoded_string(
    kind: Kind,
    text: &'static str,
    scripted: Option<&'static str>,
) -> Option<&'static str> {
    if kind != Kind::Token(Token::String) {
        return None;
    }
    scripted.or_else(|| {
        text.strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .filter(|between| !between.contains('\\'))
    })
}

/// Writes the whole tree `piece` into an `Output`, from the start of the file.
pub(super) fn replay_output(piece: &Piece, out: &mut impl Output) {
    replayed_output(piece, &mut Offset::from(0_u32), out);
}

/// Writes `piece` into `out` from byte `at`, advancing `at`.
fn replayed_output(piece: &Piece, at: &mut Offset, out: &mut impl Output) {
    match piece {
        Piece::Node(kind, children) => {
            out.enter(kind_bits(*kind), *at);
            for child in children {
                replayed_output(child, at, out);
            }
            out.leave(*at);
        }
        Piece::Token(kind, text, value) => {
            let start = *at;
            let end =
                Offset::from(u32::from(start) + u32::try_from(text.len()).unwrap_or(u32::MAX));
            let decoded = decoded_string(*kind, text, *value).map(NameText::from);
            out.token(kind_bits(*kind), start, end, decoded);
            *at = end;
        }
        Piece::Error(message) => {
            out.diagnostic(ReportText::from(*message), *at, *at);
        }
    }
}

/// Writes the whole tree `piece` into `builder`, from the start of the file.
pub(super) fn replay(piece: &Piece, builder: &mut TableBuilder<'_>) {
    replayed(piece, &mut Offset::from(0_u32), builder);
}

/// Writes `piece` into `builder` from the byte `at`, and moves `at` on to the byte it ends at.
fn replayed(piece: &Piece, at: &mut Offset, builder: &mut TableBuilder<'_>) {
    match piece {
        Piece::Node(kind, children) => {
            BuildersService.enter_node(builder, kind_bits(*kind), *at);
            for child in children {
                replayed(child, at, builder);
            }
            BuildersService.leave_node(builder, *at);
        }
        Piece::Token(kind, text, value) => {
            let start = *at;
            let end =
                Offset::from(u32::from(start) + u32::try_from(text.len()).unwrap_or(u32::MAX));
            match decoded_string(*kind, text, *value) {
                Some(value) => {
                    BuildersService.decoded_token(
                        builder,
                        kind_bits(*kind),
                        start,
                        end,
                        NameText::from(value),
                    );
                }
                None => {
                    BuildersService.token(builder, kind_bits(*kind), start, end);
                }
            }
            *at = end;
        }
        Piece::Error(message) => {
            BuildersService.diagnose(builder, ReportText::from(*message), *at, *at);
        }
    }
}

/// A tree written in the language's kinds: `scripted_tree!(Fn { FnKw("fn"), Whitespace(" "), Name { Ident("f") } })`.
#[macro_export]
#[doc(hidden)]
macro_rules! scripted_tree {
    (String($text:expr, $value:expr)) => {
        $crate::outbound::syntax::fixtures::script::Piece::Token(
            $crate::domain::syntax::types::Kind::Token($crate::domain::tokens::types::Token::String),
            $text,
            Some($value),
        )
    };
    ($kind:ident ( $text:expr )) => {
        $crate::outbound::syntax::fixtures::script::token(
            $crate::domain::syntax::types::Kind::Token($crate::domain::tokens::types::Token::$kind),
            $text,
        )
    };
    ($kind:ident { $($child:ident $body:tt),* $(,)? }) => {
        $crate::outbound::syntax::fixtures::script::node(
            $crate::domain::syntax::types::Kind::Node($crate::domain::nodes::types::Node::$kind),
            vec![$($crate::scripted_tree!($child $body)),*],
        )
    };
}

/// The table the fake makes of `piece`, the symbols its tokens are interned in, and the text the tokens spell.
#[must_use = "builds an element table and symbol table from a scripted tree"]
pub(crate) fn table_of(piece: &Piece) -> (Elements, Symbols, String) {
    let text = text_of(piece);
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    replay(
        piece,
        &mut BuildersService.table_builder(
            &mut elements,
            &mut symbols,
            ByteSlice::from(text.as_bytes()),
        ),
    );
    (elements, symbols, text)
}
