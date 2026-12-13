//! The `file_view` service: operations over a walked Markdown file's syntax tree, decoded token
//! store, link target resolution, and per-file dictionary interning.

use super::constants::{CURRENT_SEGMENT, EMPTY_DIRECTORY, PARENT_SEGMENT};
use super::interface::{FileView, OpenFile, RecordDecoded};
use super::types::{
    Decodings, JoinedTarget, MarkdownFile, MarkdownScratch, MarkdownSyntax, Modelled, RowText,
    TextSlice, TokenSpan,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::{Kind, Level};
use ryo_language::{
    ByteSpan, Cells, Count, Dictionary, Intern as _, NameText, NodeId, Offset, Position,
    SourcePath, Symbol, TargetReach, Targets, TextBytes, TreeRead as _, WrittenTarget,
};

/// File operations bound once at provider composition.
#[derive(Clone, Debug)]
pub(crate) struct FileViewService<I, C, T> {
    /// Measures file completion.
    instruments: I,
    /// Encodes syntax positions into row cells.
    cells: C,
    /// Classifies link destinations.
    targets: T,
}

impl<I: ryo_language::Instruments, C: Cells, T: Targets> FileViewService<I, C, T> {
    /// Bind the parser and relation view to the provider's selected policies.
    pub(crate) const fn new(instruments: I, cells: C, targets: T) -> Self {
        Self {
            instruments,
            cells,
            targets,
        }
    }
}

impl<I: ryo_language::Instruments, C: Cells, T: Targets> FileView for FileViewService<I, C, T> {
    fn kind(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Kind {
        kind_of(syntax.table.kind_of(at))
    }

    fn children<'f>(
        &self,
        syntax: &MarkdownSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> std::iter::Copied<std::slice::Iter<'f, Position>> {
        syntax.table.children_of(at).iter().copied()
    }

    fn parent(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        syntax.table.parent_of(at)
    }

    fn between<'f>(
        &self,
        syntax: &MarkdownSyntax<'f, impl ryo_language::Instruments>,
        start: Offset,
        end: Offset,
    ) -> NameText<'f> {
        syntax.text.row_text(start, end)
    }

    fn written<'f>(
        &self,
        syntax: &MarkdownSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> NameText<'f> {
        let span = syntax.table.span_of(at);
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(
        &self,
        syntax: &MarkdownSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<NameText<'f>> {
        let span = syntax.table.span_of(at);
        let slice = *syntax.decodings.places.get(&TokenSpan {
            start: span.start,
            end: span.end,
        })?;
        syntax
            .decodings
            .text
            .0
            .get(usize::from(slice.start)..usize::from(slice.end))
            .map(NameText::from)
    }

    fn named_by<'f>(
        &self,
        syntax: &MarkdownSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<NameText<'f>> {
        let marker = self
            .children(syntax, at)
            .find(|child| self.kind(syntax, *child) == Kind::Extra(Extra::Markup))?;
        self.decoded(syntax, marker)
    }

    fn level_of(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Level> {
        if self.kind(syntax, at) != Kind::Node(Node::Heading) {
            return None;
        }
        let marked = self.named_by(syntax, at)?;
        match <&str>::from(marked).parse::<u8>() {
            Ok(depth) => Some(Level(depth)),
            Err(_) => None,
        }
    }

    fn span_at(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan {
        syntax.table.span_of(at)
    }

    fn node_cell(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        self.cells.node_id(syntax.file, at)
    }

    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol {
        let id = words.intern(TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }

    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: NameText<'_>,
        out: &mut RowText,
        joined: &mut JoinedTarget,
        parts: &mut Vec<TextSlice>,
    ) {
        let written_str = <&str>::from(written);
        out.0.clear();
        if written_str.is_empty()
            || self.targets.reach_of(WrittenTarget(written)) == TargetReach::Outside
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

#[cfg(test)]
#[path = "service_test.rs"]
mod tests;

impl<I: ryo_language::Instruments, C, T> OpenFile<I> for FileViewService<I, C, T> {
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut MarkdownScratch,
    ) -> MarkdownFile<'f, I> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::MarkdownPoint::WalkFinished,
        ));
        let table = ryo_language::finished(writer);
        let view = MarkdownFile {
            syntax: MarkdownSyntax {
                table,
                text: request.source,
                file: request.file,
                path: request.path,
                decodings: &scratch.decodings,
            },
            sections: &mut scratch.sections,
            text: &mut scratch.text,
            target_joined: &mut scratch.target_joined,
            target_parts: &mut scratch.target_parts,
            line_starts: &mut scratch.line_starts,
            modelled: Modelled::Waiting,
        };
        self.instruments.leave(start, &[]);
        view
    }
}

impl<I, C, T> RecordDecoded for FileViewService<I, C, T> {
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
}
