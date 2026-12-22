//! The names of the `fields` concept: the spellings of the tokens that mark where a property of a node begins.

use super::types::Marker;

/// The `)` that closes a parenthesized operand.
pub(crate) const CLOSE_PARENTHESIS: Marker = Marker(")");

/// The `(` before the parameters of a function.
pub(crate) const OPEN_PARENTHESIS: Marker = Marker("(");

/// The parentheses around an operand, which spell no operator.
pub(crate) const PARENTHESES: [Marker; 2] = [OPEN_PARENTHESIS, CLOSE_PARENTHESIS];
