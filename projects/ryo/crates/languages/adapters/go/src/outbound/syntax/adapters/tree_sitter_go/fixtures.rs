//! What the conformance holds the adapter to, which only tests and the `fixtures` feature use: the library's own walk of a tree and
//! its own reading of the items of a file.

use super::writer;
use crate::domain::grammar::interface::GrammarAssemblyServicePort as _;
use crate::domain::grammar::types::RawNodes;
use crate::domain::grammar::types::{Concrete, GoText};
use crate::fixtures::contract::QuietKit;
pub(crate) mod oracle;
pub(crate) mod walk;

/// The library's tree of `text` as plain data in the words of Go: what the services of the domain are run on; none when the grammar
/// and the library disagree on their versions or the library gives no tree.
pub(crate) fn concreted(text: GoText<'_>) -> Option<Concrete<'_>> {
    let tree = writer::parser().ok()?.parse(text.0, None)?;
    let grammar = crate::domain::grammar::factory::new(QuietKit);
    Some(grammar.assemble(
        text,
        &mut RawNodes::default(),
        writer::records(&tree, &mut Vec::new(), &mut Vec::new()),
    ))
}
