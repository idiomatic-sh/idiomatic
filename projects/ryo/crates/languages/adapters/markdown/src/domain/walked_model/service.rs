//! The `walked_model` service: works out the sections of a walked file from its headings, the section that holds
//! an element, and what a construct of the file defines, using the worker's file view.
use super::interface::WalkedModelServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{
    HeadingLevel, MarkdownDecodedText, MarkdownFile, MarkdownSyntax, MarkerName, Modelled,
    SectionedFile,
};
use crate::domain::labels::types::{Defined, LabelText};
use crate::domain::model::types::{Holding, Section, SectionPlace, Sections, Up};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::TableOrdinal;

/// Section operations for the current worker.
#[derive(Clone, Debug)]
pub(super) struct WalkedModelService<I, V> {
    /// Worker instrumentation.
    instruments: I,
    /// Worker-bound view operations.
    view: V,
}

impl<I: Instruments, V: FileViewServicePort<Instruments = I>> WalkedModelService<I, V> {
    /// Retain the selected inputs across files.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
    /// Populate the section index on first demand.
    fn settle(&self, syntax: &MarkdownSyntax<'_>, sections: &mut Sections) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            // Keep the original point name for recorded replays after moving settlement.
            stringify!(FileViews.settle)
        )));
        sections.0.clear();
        let document_end = self.view.span_at(syntax, Position::from(0_u32)).end;
        let nodes = TableOrdinal::from_index(usize::from(FileSummary::from(syntax.table).nodes)).0;
        for id in 0..nodes {
            let at = Position::from(id);
            let HeadingLevel::Level(level) = self.view.level_of(syntax, at) else {
                continue;
            };
            let start = self.view.span_at(syntax, at).start;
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

impl<I: Instruments, V: FileViewServicePort<Instruments = I>> WalkedModelServicePort<I>
    for WalkedModelService<I, V>
{
    fn sectioned<'a>(&self, file: &'a mut MarkdownFile<'_>) -> SectionedFile<'a> {
        let syntax = file.syntax;
        if file.modelled == Modelled::Waiting {
            self.settle(&syntax, file.sections);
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
        let start = self.view.span_at(syntax, at).start;
        let is_after_nodes = u64::from(u32::from(at))
            >= u64::try_from(usize::from(FileSummary::from(syntax.table).nodes))
                .unwrap_or(u64::MAX);
        let before = if is_after_nodes {
            // a token is numbered after every node: it is after a heading that starts before it
            sections
                .0
                .partition_point(|section| self.view.span_at(syntax, section.heading).start < start)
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

    fn owner(&self, syntax: &MarkdownSyntax<'_>, sections: &Sections, at: Position) -> Position {
        match self.holding(syntax, sections, at) {
            Holding::Section(section) => section.heading,
            Holding::Document => Position::from(0_u32),
        }
    }

    fn defined<'a>(&self, syntax: &MarkdownSyntax<'a>, at: Position) -> Defined<'a> {
        let of = self.view.kind(syntax, at);
        if of == Kind::Node(Node::Definition) {
            match self.view.decoded(syntax, at) {
                MarkdownDecodedText::Recorded(label) => {
                    Defined::Label(LabelText(<&str>::from(label)))
                }
                MarkdownDecodedText::Unrecorded => Defined::Nothing,
            }
        } else if of == Kind::Node(Node::FootnoteDefinition) {
            match self.view.named_by(syntax, at) {
                MarkerName::Named(label) => Defined::Label(LabelText(<&str>::from(label))),
                MarkerName::Unnamed => Defined::Nothing,
            }
        } else if matches!(self.view.level_of(syntax, at), HeadingLevel::Level(_)) {
            Defined::Section
        } else {
            Defined::Nothing
        }
    }
}
