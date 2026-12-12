//! The `defines` relation of the language: a heading is a section, the definition of a link reference or of a footnote is a label, and
//! so is an anchor raw HTML gives. A section is named by its title, and held by the section around it.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{MarkdownWalk, SectionedFile};
use crate::domain::labels::interface::Labels as _;
use crate::domain::labels::service::LabelsService;
use crate::domain::labels::types::Defined;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, kind_name};
use crate::domain::syntax::types::Kind;
use crate::domain::walked_model::interface::WalkedModel as _;
use crate::domain::walked_model::service::WalkedModelService;
use crate::domain::walked_prose::interface::WalkedProse as _;
use crate::domain::walked_prose::service::WalkedProseService;
use ryo_language::{DeclarationKind, Defines, DefinesRow, NameText, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct DefinesItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    DefinesItem<I> => Defines, walk(MarkdownWalk<(), I>) |file, words, rows| {
        let SectionedFile {
            sections,
            syntax,
            text,
            ..
        } = WalkedModelService.sectioned(file);
        for held in [Node::Heading, Node::FootnoteDefinition, Node::Definition, Node::Html] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                let refinement = FileViewService.word(words, kind_name(Kind::Node(held)));
                match WalkedModelService.defined(&syntax, id) {
                    Defined::Section => {
                        WalkedProseService.section_text(&syntax, id, text);
                        rows.write(DefinesRow {
                            id: FileViewService.node_cell(&syntax, id),
                            kind: DeclarationKind::Section,
                            refinement,
                            name: FileViewService.word(words, NameText::from(text.0.as_str())),
                            owner: WalkedModelService.owner(&syntax, sections, id),
                            file: syntax.file,
                            span: FileViewService.span_at(&syntax, id),
                        });
                    }
                    Defined::Label(label) => rows.write(DefinesRow {
                        id: FileViewService.node_cell(&syntax, id),
                        kind: DeclarationKind::Label,
                        refinement,
                        name: FileViewService.word(words, NameText::from(label.0)),
                        owner: WalkedModelService.owner(&syntax, sections, id),
                        file: syntax.file,
                        span: FileViewService.span_at(&syntax, id),
                    }),
                    Defined::Html(html) => {
                        for anchor in LabelsService.anchors_in(html) {
                            rows.write(DefinesRow {
                                id: FileViewService.node_cell(&syntax, id),
                                kind: DeclarationKind::Label,
                                refinement,
                                name: FileViewService.word(words, NameText::from(anchor.0)),
                                owner: WalkedModelService.owner(&syntax, sections, id),
                                file: syntax.file,
                                span: FileViewService.span_at(&syntax, id),
                            });
                        }
                    }
                    Defined::Nothing => {}
                }
            }
        }
    }
}
