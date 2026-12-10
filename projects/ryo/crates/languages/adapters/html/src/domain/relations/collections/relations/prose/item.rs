//! The `prose` relation, read from the HTML DOM.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::HtmlWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, Wording};
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{NameText, Prose, ProseRow};

/// The item the engine's fill of the `prose` relation is registered on.
pub(crate) struct ProseItem;

ryo_language::fills! {
    ProseItem => Prose, walk(HtmlWalk) |file, words, rows| {
        let tree = file.tree;
        let scratch = &mut *file.text_scratch;
        for at in FileViewService.elements(tree) {
            if FileViewService.kind(tree, at) == Kind::Node(Node::Element)
                && WalkedValuesService.run_words(tree, at) == Wording::Words
            {
                WalkedValuesService.run_name_into(tree, at, scratch);
                rows.write(ProseRow {
                    id: FileViewService.node_cell(file.file, at),
                    owner: FileViewService.node_cell(file.file, WalkedValuesService.run_owner(tree, at)),
                    text: FileViewService.word(words, NameText::from(scratch.0.as_str())),
                    file: file.file,
                    span: FileViewService.span_at(tree, at),
                });
            }
        }
    }
}
