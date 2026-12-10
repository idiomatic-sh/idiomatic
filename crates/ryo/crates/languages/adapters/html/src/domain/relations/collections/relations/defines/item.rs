//! The `defines` relation, read from the HTML DOM: a sectioning element titled by a heading is a section, named by its title and held
//! by the section around it; an `id`, or the `name` of an anchor element, is a label.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::HtmlWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_name;
use crate::domain::syntax::types::{Defined, Kind, Property};
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{DeclarationKind, Defines, DefinesRow, NameText};

/// The item the engine's fill of the `defines` relation is registered on.
pub(crate) struct DefinesItem;

ryo_language::fills! {
    DefinesItem => Defines, walk(HtmlWalk) |file, words, rows| {
        let tree = file.tree;
        let scratch = &mut *file.text_scratch;
        for at in FileViewService.elements(tree) {
            let elem_kind = FileViewService.kind(tree, at);
            if !matches!(elem_kind, Kind::Node(Node::Element | Node::Attribute)) {
                continue;
            }
            let (declared, name) = match WalkedValuesService.defined(tree, at) {
                Defined::Section(heading) => {
                    WalkedValuesService.section_name_into(tree, heading, scratch);
                    (
                        DeclarationKind::Section,
                        FileViewService.word(words, NameText::from(scratch.0.as_str())),
                    )
                }
                Defined::Label => (
                    DeclarationKind::Label,
                    FileViewService.word(words, FileViewService.property(tree, at, Property::Value)),
                ),
                Defined::Nothing => continue,
            };
            let refinement = FileViewService.word(words, kind_name(elem_kind));
            rows.write(DefinesRow {
                id: FileViewService.node_cell(file.file, at),
                kind: declared,
                refinement,
                name,
                owner: FileViewService.node_cell(file.file, WalkedValuesService.owner(tree, at)),
                file: file.file,
                span: FileViewService.span_at(tree, at),
            });
        }
    }
}
