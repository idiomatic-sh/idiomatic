//! CSS decoding of plain and functional URL tokens.

use super::interface::{TokenReads, Tokens};

use ryo_language::{Instruments, NameText, PointName, Position};

/// Reads CSS tokens with the provider's syntax view and measuring kit.
#[derive(Clone, Debug)]
pub(crate) struct TokensService<V, I> {
    /// Reads syntax positions and decoded token text.
    view: V,
    /// Measures emission of one file's rows.
    instruments: I,
}

impl<V, I: Instruments> TokensService<V, I> {
    /// Bind the provider's view and kit once for all files.
    pub(crate) const fn new(view: V, instruments: I) -> Self {
        Self { view, instruments }
    }
}

impl<V, I: Instruments> Tokens for TokensService<V, I> {
    type View = V;

    fn emit_url_rows<'a, S>(&self, syntax: &S, mut emit: impl FnMut(Position, NameText<'a>))
    where
        V: TokenReads<'a, S>,
    {
        let plain = self.view.url_positions(syntax);
        let functions = self.view.function_positions(syntax);
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(emit_url_rows)
        )));
        for &at in plain {
            if let Some(target) = self.view.decoded_url(syntax, at) {
                emit(at, target);
            }
        }
        for &at in functions {
            if let Some(token) = self.view.function_token(syntax, at)
                && let Some(target) = self.view.decoded_url(syntax, token)
            {
                emit(at, target);
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
