//! The `scope` relation, read from the HTML DOM.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::HtmlWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, Rootness, Section};
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{Scope, ScopeRow};

/// The item the engine's fill of the `scope` relation is registered on.
pub(crate) struct ScopeItem;

ryo_language::fills! {
    ScopeItem => Scope, walk(HtmlWalk) |file, _words, rows| {
        let tree = file.tree;
        for at in FileViewService.elements(tree) {
            if matches!(
                FileViewService.kind(tree, at),
                Kind::Node(Node::SourceFile | Node::Element)
            ) && (WalkedValuesService.is_root(tree, at) == Rootness::Root
                || WalkedValuesService.section(tree, at) == Section::Section)
            {
                rows.write(ScopeRow {
                    parent: FileViewService.node_cell(file.file, WalkedValuesService.owner(tree, at)),
                    child: FileViewService.node_cell(file.file, at),
                    file: file.file,
                    span: FileViewService.span_at(tree, at),
                });
            }
        }
    }
}
