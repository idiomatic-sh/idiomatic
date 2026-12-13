//! Where the adapter's one reading goes: into the numbered file tree the walk use case builds. The numbered tree needs each node's
//! role (its field) when the node is entered, and a role is a function of the node's kind alone.

use super::super::types::{LexicalWriter, RecordedToken};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::service::{field_bits, field_of_kind, kind_bits};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    FieldCode, FileTreeWriter, NO_SPAN, NameText, Offset, PropertyId, TreeWrite as _,
};

/// What the adapter writes a file's tree through.
pub(in crate::outbound::syntax::adapters::swc_html_parser) trait Output {
    /// Opens a node of `kind` that starts at `start`.
    fn enter(&mut self, kind: Kind, start: Offset);
    /// Opens a node of `kind` the parser implied: it has no bytes of its own and no location.
    fn imply(&mut self, kind: Kind);
    /// Writes a leaf with no bytes of its own whose text is `value`: a property of the node open, as its own element.
    fn leaf(&mut self, kind: Kind, value: NameText<'_>);
    /// Gives the node open a property: its number and its value.
    fn property(&mut self, id: PropertyId, value: NameText<'_>);
    /// Closes the node open where it ends.
    fn leave(&mut self, end: Offset);
    /// Writes a token or an extra, a node with no children.
    fn token(&mut self, kind: Kind, start: Offset, end: Offset);
    /// Reports what the library said of the file.
    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset);
}

/// The numbered file tree writer of the walk use case.
pub(in crate::outbound::syntax::adapters::swc_html_parser) struct Numbered<'b, 't, I>(
    pub(in crate::outbound::syntax::adapters::swc_html_parser) &'b mut FileTreeWriter<'t, I>,
);

/// The role a node of `kind` has under its parent, as the code the tree holds.
const fn field(kind: Kind) -> FieldCode {
    field_bits(field_of_kind(kind))
}

impl<I: ryo_language::Instruments> Output for Numbered<'_, '_, I> {
    fn enter(&mut self, kind: Kind, start: Offset) {
        self.0.enter_node(kind_bits(kind), field(kind), start);
    }

    fn imply(&mut self, kind: Kind) {
        self.0.enter_unlocated_node(kind_bits(kind), field(kind));
    }

    fn leaf(&mut self, kind: Kind, value: NameText<'_>) {
        // A token of its own: the decoded text is its word, and it has no place in the file's bytes.
        self.0.decoded_token(
            kind_bits(kind),
            field(kind),
            NO_SPAN.start,
            NO_SPAN.end,
            value,
        );
    }

    fn property(&mut self, id: PropertyId, value: NameText<'_>) {
        self.0.node_property(id, value);
    }

    fn leave(&mut self, end: Offset) {
        self.0.leave_node(end);
    }

    fn token(&mut self, kind: Kind, start: Offset, end: Offset) {
        self.0.token(kind_bits(kind), field(kind), start, end);
    }

    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.0.diagnose(start, end, message);
    }
}

impl<I: ryo_language::Instruments> LexicalWriter<I> {
    /// Writes the compact lexical tokens recorded during parsing and the bytes no token covers as text
    /// the parser could not read.
    pub(in super::super) fn lexical(
        &self,
        out: &mut impl Output,
        tokens: &[RecordedToken],
        length: Offset,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.lexical)
            )));
        let mut cursor = Offset::from(0_u32);
        for &RecordedToken { kind, from, to } in tokens {
            if cursor < from {
                out.token(Kind::Extra(Extra::Error), cursor, from);
            }
            if cursor <= from && from < to {
                out.token(Kind::Token(kind), from, to);
            }
            cursor = cursor.max(to);
        }
        if cursor < length {
            out.token(Kind::Extra(Extra::Error), cursor, length);
        }
        self.instruments.leave(mark, &[]);
    }
}
