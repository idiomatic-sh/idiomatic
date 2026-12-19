//! The names of the `implementations` concept: the parts of an `impl`'s header its name leaves out.
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::author::types::NameNote;

/// The parts of an `impl` its name leaves out: its attributes, its generic parameters, the generic arguments of the types it names, and
/// its where clause.
pub(crate) const OMITTED: [Kind; 4] = [
    Kind::Node(Node::Attr),
    Kind::Node(Node::GenericParamList),
    Kind::Node(Node::GenericArgList),
    Kind::Node(Node::WhereClause),
];

/// The note of a name that more than one `struct` or `enum` of the file declares.
pub(crate) const MANY: NameNote = NameNote::from_le_bytes(u32::MAX.to_le_bytes());
