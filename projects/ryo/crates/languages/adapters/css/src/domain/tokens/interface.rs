//! Reading decoded CSS URL tokens.

use crate::domain::file_view::types::Syntax;
use ryo_language::{Instruments, NameText, Position};

/// Read URL occurrences from bare tokens and functions in a stylesheet.
pub(crate) trait Tokens {
    /// Visit bare URLs followed by decoded URL functions.
    fn emit_url_rows<'a>(
        &self,
        syntax: &Syntax<'a, impl Instruments>,
        emit: impl FnMut(Position, NameText<'a>),
    );
}
