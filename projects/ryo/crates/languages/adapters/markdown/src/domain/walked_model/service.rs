//! The `walked_model` service: works out the sections of a walked file from its headings, the section that holds
//! an element, and what a construct of the file defines, with no IO and no ports.

use super::interface::{SettleSections, WalkedModel};
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::FileViews;
use crate::domain::file_view::types::{MarkdownFile, MarkdownSyntax, Modelled, SectionedFile};
use crate::domain::labels::types::{Defined, HtmlText, LabelText};
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::model::types::{Holding, Scoped, Section, SectionPlace, Sections, Up};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::{Cells as _, CellsService, NodeId, Position, TreeRead as _};

/// Stateless service implementing `WalkedModel`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkedModelService;

impl WalkedModel for WalkedModelService {
    fn sectioned<'a, V>(&self, file: &'a mut MarkdownFile<'_, V>) -> SectionedFile<'a>
    where
        V: SettleSections,
    {
        let syntax = file.syntax;
        if file.modelled == Modelled::Waiting {
            file.views.settle(&syntax, file.sections);
            file.modelled = Modelled::Done;
        }
        SectionedFile {
            sections: &*file.sections,
            syntax,
            text: &mut *file.text,
            target_joined: &mut *file.target_joined,
            target_parts: &mut *file.target_parts,
        }
    }

    fn holding(&self, syntax: &MarkdownSyntax<'_>, sections: &Sections, at: Position) -> Holding {
        let start = FileViewService.span_at(syntax, at).start;
        let is_after_nodes = u64::from(u32::from(at))
            >= u64::try_from(usize::from(syntax.table.node_count())).unwrap_or(u64::MAX);
        let before = if is_after_nodes {
            // a token is numbered after every node: it is after a heading that starts before it
            sections.0.partition_point(|section| {
                FileViewService.span_at(syntax, section.heading).start < start
            })
        } else {
            sections.0.partition_point(|section| section.heading < at)
        };
        let mut candidate = before.checked_sub(1).map(SectionPlace);
        while let Some(place) = candidate {
            let Some(&section) = sections.0.get(place.0) else {
                break;
            };
            if start < section.end {
                return Holding::Section(section);
            }
            candidate = match section.up {
                Up::Section(above) => Some(above),
                Up::Document => None,
            };
        }
        Holding::Document
    }

    fn owner(&self, syntax: &MarkdownSyntax<'_>, sections: &Sections, at: Position) -> NodeId {
        match self.holding(syntax, sections, at) {
            Holding::Section(section) => CellsService.node_id(syntax.file, section.heading),
            Holding::Document => CellsService.node_id(syntax.file, Position::from(0_u32)),
        }
    }

    fn opened_by(&self, sections: &Sections, heading: Position) -> Option<Section> {
        ModelService.opened_by(sections, heading)
    }

    fn scoped(&self, syntax: &MarkdownSyntax<'_>, sections: &Sections, at: Position) -> Scoped {
        if FileViewService.kind(syntax, at) == Kind::Node(Node::Root) {
            Scoped::Document
        } else {
            self.opened_by(sections, at)
                .map_or(Scoped::Nothing, Scoped::Section)
        }
    }

    fn defined<'a>(&self, syntax: &MarkdownSyntax<'a>, at: Position) -> Defined<'a> {
        let of = FileViewService.kind(syntax, at);
        if of == Kind::Node(Node::Definition) {
            FileViewService
                .decoded(syntax, at)
                .map_or(Defined::Nothing, |label| {
                    Defined::Label(LabelText(<&str>::from(label)))
                })
        } else if of == Kind::Node(Node::FootnoteDefinition) {
            FileViewService
                .named_by(syntax, at)
                .map_or(Defined::Nothing, |label| {
                    Defined::Label(LabelText(<&str>::from(label)))
                })
        } else if of == Kind::Node(Node::Html) {
            Defined::Html(HtmlText(<&str>::from(FileViewService.written(syntax, at))))
        } else if FileViewService.level_of(syntax, at).is_some() {
            Defined::Section
        } else {
            Defined::Nothing
        }
    }
}

#[cfg(test)]
#[path = "service_test.rs"]
mod tests;

impl<I: ryo_language::Instruments> SettleSections for FileViews<I> {
    fn settle(&self, syntax: &MarkdownSyntax<'_>, sections: &mut Sections) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FileViews.settle)
            )));
        sections.0.clear();
        let document_end = FileViewService.span_at(syntax, Position::from(0_u32)).end;
        let nodes = u32::try_from(usize::from(syntax.table.node_count())).unwrap_or(u32::MAX);
        for id in 0..nodes {
            let at = Position::from(id);
            let Some(level) = FileViewService.level_of(syntax, at) else {
                continue;
            };
            let start = FileViewService.span_at(syntax, at).start;
            // The sections still open are the last one and those that hold it; those as deep as this heading or deeper end where it starts.
            let mut open = sections.0.len().checked_sub(1).map(SectionPlace);
            while let Some(place) = open {
                let Some(section) = sections.0.get_mut(place.0) else {
                    break;
                };
                if section.level < level {
                    break;
                }
                section.end = start;
                open = match section.up {
                    Up::Section(above) => Some(above),
                    Up::Document => None,
                };
            }
            let parent = open
                .and_then(|place| sections.0.get(place.0))
                .map_or(Position::from(0_u32), |section| section.heading);
            sections.0.push(Section {
                heading: at,
                parent,
                end: document_end,
                level,
                up: open.map_or(Up::Document, Up::Section),
            });
        }
        self.instruments.leave(mark, &[]);
    }
}
