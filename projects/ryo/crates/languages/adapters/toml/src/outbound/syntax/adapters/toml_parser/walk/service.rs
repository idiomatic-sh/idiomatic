//! The file tree the walk writes: the tree of the writer's events, numbered as the engine's tree numbers it, each node and token
//! with its role under the construct open.

use super::super::constants::NOT_UTF8;
use super::super::schemas::offset;
use super::super::types::ParsedEvents;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{DecodedSlice, Decodings};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::syntax::{interface::Syntax, service::kind_bits};
use crate::domain::tokens::types::Token;
use ryo_language::{Count, NameText, SyntaxAcceptance};
use ryo_language::{FieldCode, FileTreeWriter, Offset, TreeWrite as _};

/// A tree the writer writes the parser's events into. Every byte before its end is in one token: the text no event spans is
/// written as text the parser could not read before the next event.
pub(in super::super) trait TreeSink {
    /// Where the last token written ends.
    fn end(&self) -> Offset;
    /// Opens a node of `kind` at `at`, after the gap before it, or where the last token ends when the event starts before it.
    fn enter(&mut self, kind: Kind, at: Offset);
    /// Closes the innermost node open where the last token ends.
    fn leave(&mut self);
    /// Writes a token of `kind` from `start` to `end`, after the gap before it.
    fn token(&mut self, kind: Kind, start: Offset, end: Offset);
    /// Writes the text no event spans up to `length`, and closes the document.
    fn finish(&mut self, length: Offset);
    /// Writes a token as `token` does, with the text its library decoded from it.
    fn decoded(&mut self, kind: Kind, start: Offset, end: Offset, text: DecodedSlice<'_>);

    /// Attach diagnostics after the event pass is complete.
    fn publish(self, parsed: ParsedEvents, bytes: Count);
}

/// Open a numbered tree for one document.
pub(in super::super) trait Walk<I: ryo_language::Instruments> {
    /// Open the document node and reset the numbering stack.
    fn open<'d>(
        &'d self,
        builder: &mut FileTreeWriter<'_, I>,
        decodings: &'d mut Decodings,
        open: &mut Vec<Kind>,
    ) -> impl TreeSink;
}

/// Provider dependencies shared by numbered trees.
#[derive(Debug)]
pub(in crate::outbound::syntax) struct WalkService<I, R, S> {
    /// Measures publication of diagnostics.
    instruments: I,
    /// Retains decoded tokens.
    recorder: R,
    /// Assigns fields to the numbered tree.
    syntax: S,
}
impl<I: ryo_language::Instruments, R, S> WalkService<I, R, S> {
    /// Bind the provider's kit, recorder and grammar.
    pub(in crate::outbound::syntax) const fn new(instruments: I, recorder: R, syntax: S) -> Self {
        Self {
            instruments,
            recorder,
            syntax,
        }
    }
}
impl<I: ryo_language::Instruments, R: FileView, S: Syntax> Walk<I> for WalkService<I, R, S> {
    fn open<'d>(
        &'d self,
        builder: &mut FileTreeWriter<'_, I>,
        decodings: &'d mut Decodings,
        open: &mut Vec<Kind>,
    ) -> impl TreeSink {
        builder.enter_node(
            kind_bits(Kind::Node(Node::Toml)),
            self.syntax.field_bits(Field::None),
            Offset::from(0_u32),
        );
        open.clear();
        open.push(Kind::Node(Node::Toml));
        TomlTokenWriter {
            recorder: &self.recorder,
            syntax: &self.syntax,
            instruments: &self.instruments,
            builder,
            decodings,
            open,
            end: Offset::from(0_u32),
        }
    }
}

/// The tree written into the writer of a file's tree, and where its last token ends.
struct TomlTokenWriter<'b, 'w, 'd, 'o, I, R, S> {
    /// Provider instruments for this tree.
    instruments: &'d I,
    /// Role assignment for this tree.
    syntax: &'d S,
    /// Where decoded token text is retained.
    recorder: &'d R,
    /// What the tree is written through.
    builder: &'b mut FileTreeWriter<'w, I>,
    /// Where the last token written ends.
    end: Offset,
    /// The constructs open, the document first.
    open: &'o mut Vec<Kind>,
    /// What the library decoded of the tokens, kept beside the tree.
    decodings: &'d mut Decodings,
}

impl<I: ryo_language::Instruments, R, S: Syntax> TomlTokenWriter<'_, '_, '_, '_, I, R, S> {
    /// The role of an element of `element` kind under a parent of `parent` kind, by the element of `toml.abnf` it is in its parent's rule.
    fn field_between(&self, parent: Kind, element: Kind) -> Field {
        match parent {
            Kind::Node(Node::Keyval) if element == Kind::Node(Node::Key) => Field::Key,
            Kind::Node(Node::Keyval | Node::Array) if self.syntax.value_kind(element).is_some() => {
                Field::Val
            }
            Kind::Node(Node::StdTable | Node::ArrayTable) if element == Kind::Node(Node::Key) => {
                Field::Key
            }
            Kind::Node(Node::Key)
                if matches!(
                    element,
                    Kind::Token(Token::UnquotedKey | Token::BasicString | Token::LiteralString)
                ) =>
            {
                Field::SimpleKey
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => Field::None,
        }
    }

    /// The role `kind` has under the construct open.
    fn field(&self, kind: Kind) -> FieldCode {
        let parent = self.open.last().copied();
        self.syntax
            .field_bits(parent.map_or(Field::None, |parent_kind| {
                self.field_between(parent_kind, kind)
            }))
    }

    /// Writes the text no event spans before `to` as text the parser could not read.
    fn fill_to(&mut self, to: Offset) {
        if to > self.end {
            let field = self.field(Kind::Extra(Extra::Error));
            self.builder
                .token(kind_bits(Kind::Extra(Extra::Error)), field, self.end, to);
            self.end = to;
        }
    }
}

impl<I: ryo_language::Instruments, R: FileView, S: Syntax> TreeSink
    for TomlTokenWriter<'_, '_, '_, '_, I, R, S>
{
    fn end(&self) -> Offset {
        self.end
    }

    fn enter(&mut self, kind: Kind, at: Offset) {
        self.fill_to(at);
        let field = self.field(kind);
        self.builder
            .enter_node(kind_bits(kind), field, at.max(self.end));
        self.open.push(kind);
    }

    fn leave(&mut self) {
        let end = self.end;
        self.builder.leave_node(end);
        let _: Option<Kind> = self.open.pop();
    }

    fn finish(&mut self, length: Offset) {
        self.fill_to(length);
        self.builder.leave_node(length);
    }

    fn token(&mut self, kind: Kind, start: Offset, end: Offset) {
        self.fill_to(start);
        let start = start.max(self.end);
        let end = end.max(start);
        let field = self.field(kind);
        self.builder.token(kind_bits(kind), field, start, end);
        self.end = end;
    }

    fn decoded(&mut self, kind: Kind, start: Offset, end: Offset, text: DecodedSlice<'_>) {
        self.fill_to(start);
        let start = start.max(self.end);
        let end = end.max(start);
        let field = self.field(kind);
        self.builder.token(kind_bits(kind), field, start, end);
        self.recorder.record(self.decodings, start, end, text);
        self.end = end;
    }

    fn publish(self, parsed: ParsedEvents, bytes: Count) {
        // Keep the original TomlPasses.publish point for existing replays and timing series.
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TomlPasses.publish)
            )));
        let ParsedEvents { readable, reports } = parsed;
        let length = offset(bytes);
        let tree_writer = self.builder;
        let accepted = reports.is_empty() && usize::from(readable) == usize::from(bytes);
        if usize::from(readable) < usize::from(bytes) {
            tree_writer.diagnose(offset(readable), length, NameText::from(NOT_UTF8));
        }
        for report in reports {
            tree_writer.diagnose(
                offset(report.start),
                offset(report.end),
                NameText::from(report.message.0.as_str()),
            );
        }
        tree_writer.set_syntax_acceptance(if accepted {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.instruments.leave(mark, &[]);
    }
}
