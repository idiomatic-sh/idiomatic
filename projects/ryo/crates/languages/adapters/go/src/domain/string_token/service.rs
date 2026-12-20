//! Find a string token before decoding or interning a Go literal.

use super::interface::StringTokenServicePort;
use super::types::FoundStringToken;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
/// Literal lookup shared by the worker's notes and relation readers.
#[derive(Clone)]
pub(super) struct StringTokenService<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I: Instruments> StringTokenService<I> {
    /// Bind before parsing files.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> StringTokenServicePort for StringTokenService<I> {
    fn string_token(&self, tree: &WalkedTree<'_>, at: Position) -> FoundStringToken {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StringTokenService.string_token)
            )),
            || {
                Element::from((tree.table, at))
                    .children
                    .iter()
                    .copied()
                    .find(|each| Kind::from((tree.table, *each)) == Kind::Token(Token::String))
                    .into()
            },
        )
    }
}
