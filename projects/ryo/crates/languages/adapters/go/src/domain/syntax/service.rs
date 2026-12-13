//! The generated Go kind tables, shared by tree writers and readers.

use super::types::Kind;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;

use strum::EnumCount as _;

/// Number of entries in the Go grammar table, including extras.
pub(crate) const KIND_COUNT: ryo_language::Count =
    ryo_language::count_from_le_bytes((Node::COUNT + Token::COUNT + Extra::COUNT).to_le_bytes());

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::Illegal));
