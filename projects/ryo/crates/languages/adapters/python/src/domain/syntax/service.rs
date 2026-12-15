//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no ports. It moves about a file's
//! syntax tree: a position is an element of the table; its kind is a node, a token or an extra, by the standards' names.

use super::types::{Kind, kind_name, kinds};
use crate::domain::nodes::types::Category;

ryo_language::kinds!(@names pub);

/// The standard's category of a kind; `Other` for a token or an extra.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn category_of(kind: Kind) -> Category {
    match kind {
        Kind::Node(each) => Category::from(each),
        Kind::Token(_) | Kind::Extra(_) => Category::Other,
    }
}
