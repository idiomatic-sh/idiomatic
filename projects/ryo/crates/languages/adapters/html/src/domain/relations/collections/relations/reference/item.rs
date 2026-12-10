//! The `reference` relation, read from the HTML DOM: every URL-valued attribute, with what it points at resolved to a path of the run
//! as a link is (`href="../guide.html#setup"` in `docs/a.html` points at `guide.html#setup`).

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::HtmlWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, Reference as UrlReference};
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{Reference, ReferenceRow};

/// The item the engine's fill of the `reference` relation is registered on.
pub(crate) struct ReferenceItem;

ryo_language::fills! {
    ReferenceItem => Reference, walk(HtmlWalk) |file, words, rows| {
        let tree = file.tree;
        for at in FileViewService.elements(tree) {
            if FileViewService.kind(tree, at) == Kind::Node(Node::Attribute)
                && WalkedValuesService.reference(tree, at) == UrlReference::Url
            {
                rows.write(ReferenceRow {
                    occurrence: FileViewService.node_cell(file.file, at),
                    owner: FileViewService.node_cell(file.file, WalkedValuesService.owner(tree, at)),
                    target: FileViewService.word(words, FileViewService.target(tree, at)),
                    file: file.file,
                    span: FileViewService.span_at(tree, at),
                });
            }
        }
    }
}
