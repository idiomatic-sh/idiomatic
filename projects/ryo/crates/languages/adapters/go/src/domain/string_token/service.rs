//! Find a string token before decoding or interning a Go literal.
use super::interface::StringTokenServicePort;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::syntax::service::child;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Position;

/// Literal lookup shared by the worker's notes and relation readers.
#[derive(Clone)]
pub(super) struct StringTokenService<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I: ryo_language::Instruments> StringTokenService<I> {
    /// Bind before parsing files.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> StringTokenServicePort for StringTokenService<I> {
    fn string_token(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StringTokenService.string_token)
            )),
            || child(tree, at, Kind::Token(Token::String)),
        )
    }
}
