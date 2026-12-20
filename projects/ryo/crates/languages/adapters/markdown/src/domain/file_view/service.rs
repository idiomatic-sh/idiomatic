//! The `file_view` service: operations over a walked Markdown file's syntax tree, decoded token
//! store, link target resolution, and per-file dictionary interning.
use super::constants::{CURRENT_SEGMENT, EMPTY_DIRECTORY, PARENT_SEGMENT};
use super::interface::{FileViewReadServicePort, FileViewServicePort};
use super::types::{
    Decodings, HeadingLevel, JoinedTarget, MarkdownDecodedText, MarkdownFile, MarkdownScratch,
    MarkdownSyntax, MarkerName, Modelled, RowText, TextSlice, TextSlices, TokenSpan, ViewPorts,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, Level};
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::targets::interface::TargetsServicePort as Targets;
use ryo_language::author::concepts::targets::types::TargetReach;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::WalkRequest;

/// File view operations for the current worker.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, State> {
    /// Worker instrumentation.
    instruments: I,
    /// The worker owns its ports. A file reader borrows only that file's buffers.
    state: State,
}

impl<
    D: Dictionaries<Instruments = I>,
    I: Instruments,
    C: Fn(FileId, Position) -> NodeId + Clone + Send + Sync + 'static,
    T: Targets + Clone + Send + Sync + 'static,
> FileViewService<I, ViewPorts<C, T, D>>
{
    /// Retain the selected inputs across files.
    pub(super) const fn new(instruments: I, dictionaries: D, node_id: C, targets: T) -> Self {
        Self {
            instruments,
            state: ViewPorts {
                dictionaries,
                node_id,
                targets,
            },
        }
    }
}

impl<
    D: Dictionaries<Instruments = I>,
    I: Instruments,
    C: Fn(FileId, Position) -> NodeId + Clone + Send + Sync + 'static,
    T: Targets + Clone + Send + Sync + 'static,
> FileViewServicePort for FileViewService<I, ViewPorts<C, T, D>>
{
    type Instruments = I;
    type Reader<'worker, 'f>
        = FileViewService<&'worker I, &'f mut MarkdownScratch>
    where
        Self: 'worker;

    fn kind(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> Kind {
        syntax_types::kind_of(Element::from((syntax.table, at)).kind)
    }

    fn children<'f>(
        &self,
        syntax: &MarkdownSyntax<'f>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'f, I, C, T, D> {
        Element::from((syntax.table, at)).children.iter().copied()
    }

    fn parent(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> Position {
        Element::from((syntax.table, at)).parent
    }

    fn between<'f>(&self, syntax: &MarkdownSyntax<'f>, start: Offset, end: Offset) -> NameText<'f> {
        NameText::from(SymbolText::from((syntax.text, start, end)))
    }

    fn written<'f>(&self, syntax: &MarkdownSyntax<'f>, at: Position) -> NameText<'f> {
        let span = Element::from((syntax.table, at)).span;
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &MarkdownSyntax<'f>, at: Position) -> MarkdownDecodedText<'f> {
        let span = Element::from((syntax.table, at)).span;
        let Some(&slice) = syntax.decodings.places.get(&TokenSpan {
            start: span.start,
            end: span.end,
        }) else {
            return MarkdownDecodedText::Unrecorded;
        };
        syntax
            .decodings
            .text
            .0
            .get(usize::from(slice.start)..usize::from(slice.end))
            .map_or(MarkdownDecodedText::Unrecorded, |text| {
                MarkdownDecodedText::Recorded(NameText::from(text))
            })
    }

    fn named_by<'f>(&self, syntax: &MarkdownSyntax<'f>, at: Position) -> MarkerName<'f> {
        let Some(marker) = self
            .children(syntax, at)
            .find(|child| self.kind(syntax, *child) == Kind::Extra(Extra::Markup))
        else {
            return MarkerName::Unnamed;
        };
        match self.decoded(syntax, marker) {
            MarkdownDecodedText::Recorded(text) => MarkerName::Named(text),
            MarkdownDecodedText::Unrecorded => MarkerName::Unnamed,
        }
    }

    fn level_of(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> HeadingLevel {
        if self.kind(syntax, at) != Kind::Node(Node::Heading) {
            return HeadingLevel::NotHeading;
        }
        let MarkerName::Named(marked) = self.named_by(syntax, at) else {
            return HeadingLevel::NotHeading;
        };
        match <&str>::from(marked).parse::<u8>() {
            Ok(depth) => HeadingLevel::Level(Level(depth)),
            Err(_) => HeadingLevel::NotHeading,
        }
    }

    fn span_at(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> ByteSpan {
        Element::from((syntax.table, at)).span
    }

    fn node_cell(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> NodeId {
        (self.state.node_id)(syntax.file, at)
    }

    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let id = self
            .state
            .dictionaries
            .intern(words, TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }

    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: NameText<'_>) {
        let from = decodings.text.0.len();
        decodings.text.0.push_str(<&str>::from(text));
        let _: Option<TextSlice> = decodings.places.insert(
            TokenSpan { start, end },
            TextSlice {
                start: Count::from(from),
                end: Count::from(decodings.text.0.len()),
            },
        );
    }

    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: NameText<'_>,
        out: &mut RowText,
        joined: &mut JoinedTarget,
        parts: &mut TextSlices,
    ) {
        let written_str = <&str>::from(written);
        out.0.clear();
        if written_str.is_empty()
            || self.state.targets.reach_of(WrittenTarget(written)) == TargetReach::Outside
        {
            out.0.push_str(written_str);
            return;
        }
        let located_str = <&str>::from(located);
        if written_str.starts_with('#') {
            out.0.push_str(located_str);
            out.0.push_str(written_str);
            return;
        }
        let split = written_str.find(['#', '?']).unwrap_or(written_str.len());
        let (path, rest) = written_str.split_at(split);
        joined.0.clear();
        if let Some(from_root) = path.strip_prefix('/') {
            joined.0.push_str(from_root);
        } else {
            let directory = located_str
                .rsplit_once('/')
                .map_or(EMPTY_DIRECTORY, |(dir, _)| dir);
            joined.0.push_str(directory);
            joined.0.push('/');
            joined.0.push_str(path);
        }
        parts.clear();
        let mut cursor = 0_usize;
        for part in joined.0.split('/') {
            let start = cursor;
            let end = start + part.len();
            cursor = end + 1;
            if part.is_empty() || part == CURRENT_SEGMENT {
                continue;
            }
            let prev_is_not_up = parts.last().is_some_and(|slice| {
                joined
                    .0
                    .get(usize::from(slice.start)..usize::from(slice.end))
                    != Some(PARENT_SEGMENT)
            });
            if part == PARENT_SEGMENT && prev_is_not_up {
                let _: Option<TextSlice> = parts.pop();
            } else {
                parts.push(TextSlice {
                    start: Count::from(start),
                    end: Count::from(end),
                });
            }
        }
        for (place, slice) in parts.iter().enumerate() {
            if place > 0 {
                out.0.push('/');
            }
            if let Some(segment) = joined
                .0
                .get(usize::from(slice.start)..usize::from(slice.end))
            {
                out.0.push_str(segment);
            }
        }
        out.0.push_str(rest);
    }
}

impl<'worker, 'f, I, D, C, T>
    From<(
        &'worker FileViewService<I, ViewPorts<C, T, D>>,
        &'f mut MarkdownScratch,
    )> for FileViewService<&'worker I, &'f mut MarkdownScratch>
{
    fn from(
        (worker, scratch): (
            &'worker FileViewService<I, ViewPorts<C, T, D>>,
            &'f mut MarkdownScratch,
        ),
    ) -> Self {
        Self {
            instruments: &worker.instruments,
            state: scratch,
        }
    }
}

impl<'f, I: Instruments> FileViewReadServicePort<'f, I>
    for FileViewService<&I, &'f mut MarkdownScratch>
{
    fn open(self, table: &'f FileColumns, request: &WalkRequest<'f>) -> MarkdownFile<'f> {
        let Self {
            instruments,
            state: scratch,
        } = self;
        let _open = instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FileViewService.open)
        )));
        MarkdownFile {
            syntax: MarkdownSyntax {
                table,
                text: request.source,
                file: request.file,
                path: request.path,
                decodings: &scratch.parser.decodings,
            },
            sections: &mut scratch.sections,
            text: &mut scratch.text,
            target_joined: &mut scratch.target_joined,
            target_parts: &mut scratch.target_parts,
            line_starts: &mut scratch.line_starts,
            modelled: Modelled::Waiting,
        }
    }
}
