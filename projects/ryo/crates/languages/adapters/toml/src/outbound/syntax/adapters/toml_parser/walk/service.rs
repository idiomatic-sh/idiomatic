//! The file tree the walk writes: the tree of the writer's events, numbered as the engine's tree numbers it, each node and token
//! with its role under the construct open.
use super::super::constants::NOT_UTF8;
use super::super::types::{ParsedEvents, TomlPasses};
use super::super::writer::service as writer;
use super::super::writer::service::TreeSink;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{DecodedSlice, Decodings};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::syntax::{service as syntax, types as syntax_types};
use ryo_language::{
    Count, FieldCode, Instruments, NameText, Offset, PointName, SyntaxAcceptance, TreeRead,
};

/// The tree written into the writer of a file's tree, and where its last token ends.
pub(in super::super) struct Numbered<'b, 'd, 'o, Tree, V> {
    /// Worker operations for recording decoded tokens.
    view: &'d V,
    /// What the tree is written through.
    builder: &'b mut Tree,
    /// Where the last token written ends.
    end: Offset,
    /// The constructs open, the document first.
    open: &'o mut Vec<Kind>,
    /// What the library decoded of the tokens, kept beside the tree.
    decodings: &'d mut Decodings,
}

impl<'b, 'd, 'o, Tree: TreeRead, V: FileViewServicePort> Numbered<'b, 'd, 'o, Tree, V> {
    /// A tree written through `builder`, whose document node is open.
    pub(in super::super) fn new(
        view: &'d V,
        builder: &'b mut Tree,
        decodings: &'d mut Decodings,
        open: &'o mut Vec<Kind>,
    ) -> Self {
        open.clear();
        open.push(Kind::Node(Node::Toml));
        Self {
            view,
            decodings,
            builder,
            end: Offset::from(0_u32),
            open,
        }
    }

    /// The role `kind` has under the construct open.
    fn field(&self, kind: Kind) -> FieldCode {
        let parent = self.open.last().copied();
        syntax::field_bits(parent.map_or(Field::None, |parent_kind| {
            syntax::field_between(parent_kind, kind)
        }))
    }

    /// Writes the text no event spans before `to` as text the parser could not read.
    fn fill_to(&mut self, to: Offset) {
        if to > self.end {
            let field = self.field(Kind::Extra(Extra::Error));
            self.builder.token(
                syntax_types::kind_bits(Kind::Extra(Extra::Error)),
                field,
                self.end,
                to,
            );
            self.end = to;
        }
    }
}

impl<Tree: TreeRead, V: FileViewServicePort> TreeSink for Numbered<'_, '_, '_, Tree, V> {
    fn end(&self) -> Offset {
        self.end
    }

    fn enter(&mut self, kind: Kind, at: Offset) {
        self.fill_to(at);
        let field = self.field(kind);
        self.builder
            .enter_node(syntax_types::kind_bits(kind), field, at.max(self.end));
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
        self.builder
            .token(syntax_types::kind_bits(kind), field, start, end);
        self.end = end;
    }

    fn decoded(&mut self, kind: Kind, start: Offset, end: Offset, text: DecodedSlice<'_>) {
        self.fill_to(start);
        let start = start.max(self.end);
        let end = end.max(start);
        let field = self.field(kind);
        self.builder
            .token(syntax_types::kind_bits(kind), field, start, end);
        self.view.record(self.decodings, start, end, text);
        self.end = end;
    }
}

/// Finalize the numbered tree with file diagnostics.
pub(in super::super) trait PublishDiagnostics {
    /// Publish the parser's diagnostics and acceptance on the completed numbered tree.
    fn publish<V>(
        &self,
        parsed: ParsedEvents<Numbered<'_, '_, '_, impl TreeRead, V>>,
        bytes: Count,
    );
}

impl<I: Instruments, S> PublishDiagnostics for TomlPasses<I, S> {
    fn publish<V>(
        &self,
        parsed: ParsedEvents<Numbered<'_, '_, '_, impl TreeRead, V>>,
        bytes: Count,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(TomlPasses.publish)
        )));
        let ParsedEvents {
            tree,
            readable,
            reports,
        } = parsed;
        let length = writer::offset(bytes);
        let tree_writer = tree.builder;
        let accepted = reports.is_empty() && usize::from(readable) == usize::from(bytes);
        if usize::from(readable) < usize::from(bytes) {
            tree_writer.diagnose(writer::offset(readable), length, NameText::from(NOT_UTF8));
        }
        for report in reports {
            tree_writer.diagnose(
                writer::offset(report.start),
                writer::offset(report.end),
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
