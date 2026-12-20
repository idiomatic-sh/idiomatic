//! A syntax tree written by hand in the language's own kinds: its nodes and tokens, and the text they spell. The tests of the domain
//! build the tree they read from one, so they depend on no parser.
use crate::domain::spelling::types::Names;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, ParserScratch};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::FieldCode;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::{Count, FileSummary, TreesServicePort as _};

/// A piece of a tree written by hand.
#[derive(Clone, Debug)]
pub(crate) enum Piece {
    /// A node, with the pieces under it.
    Node(Kind, Vec<Piece>),
    /// A token with its spelling.
    Token(Kind, &'static str),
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
    Piece::Token(kind, text)
}

/// A whitespace token spelling `text`.
#[must_use = "constructs a scripted whitespace token"]
pub(crate) const fn space(text: &'static str) -> Piece {
    Piece::Token(Kind::Token(Token::Whitespace), text)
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
        Piece::Token(_, text) => (*text).to_owned(),
        Piece::Error(_) => String::new(),
    }
}

/// Write the script and record token positions independently of the native parser.
pub(super) fn replay_output(piece: &Piece, out: &mut impl TreeRead, scratch: &mut ParserScratch) {
    replayed_output(piece, &mut Offset::from(0_u32), out);
    scratch.written = FileSummary::from(out.as_ref()).elements;
}

/// Writes `piece` into `out` from byte `at`, advancing `at`.
fn replayed_output(piece: &Piece, at: &mut Offset, out: &mut impl TreeRead) {
    match piece {
        Piece::Node(kind, children) => {
            out.enter_node(syntax_types::kind_bits(*kind), FieldCode::NO_FIELD, *at);
            for child in children {
                replayed_output(child, at, out);
            }
            out.leave_node(*at);
        }
        Piece::Token(kind, text) => {
            let start = *at;
            let end =
                Offset::from(u32::from(start) + u32::try_from(text.len()).unwrap_or(u32::MAX));
            out.token(
                syntax_types::kind_bits(*kind),
                FieldCode::NO_FIELD,
                start,
                end,
            );
            *at = end;
        }
        Piece::Error(message) => {
            out.diagnose(*at, *at, NameText::from(*message));
        }
    }
}

/// A tree written in the language's kinds: `scripted_tree!(Fn { FnKw("fn"), Whitespace(" "), Name { Ident("f") } })`.
#[macro_export]
#[doc(hidden)]
macro_rules! scripted_tree {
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

/// Publish the script using the same column layout as native syntax.
pub(crate) fn table_of(piece: &Piece) -> (impl TreeRead, Names, String) {
    let mut tree = ryo_provider_fixtures::trees(QuietKit).empty();
    let writer = tree.writer(Count::from(syntax_types::kinds().count()));
    replay_output(piece, writer, &mut ParserScratch::default());
    let _published = writer.finished();
    (tree, Names::default(), text_of(piece))
}

/// A source fixture builds its tree only when selected.
pub(super) struct Script {
    /// The complete source, including whitespace.
    pub(super) source: &'static str,
    /// Independent expected tree.
    pub(super) build: fn() -> Piece,
}
