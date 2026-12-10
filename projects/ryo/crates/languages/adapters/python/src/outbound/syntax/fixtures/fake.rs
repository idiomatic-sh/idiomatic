//! The fake of the `syntax` port: what tests stand in for it with.

use super::super::interface::SyntaxPort;
use super::super::types::{PythonSourceKind, ReportedSyntax, SyntaxSource};
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::node::types::{WalkBuffers, Walked, WalkedTree, Wholeness};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{
    FieldCode, FileTreeWriter, NameText, Offset, Position, SyntaxCompleteness, TreeWrite as _,
};

/// Test double for `SyntaxPort` writing a module root and optional single token.
#[derive(Debug, Default)]
pub(crate) struct SyntaxFake;

impl SyntaxPort for SyntaxFake {
    fn read(
        &self,
        text: SyntaxSource<'_>,
        _source_kind: PythonSourceKind,
        _reported: ReportedSyntax,
        builder: &mut FileTreeWriter<'_>,
        mut buffers: WalkBuffers,
        on_walked: &mut impl FnMut(Walked<'_, '_, '_>, &mut Vec<Position>),
    ) -> WalkBuffers {
        let end = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let no_field = FieldCode::from(0_u16);
        builder.enter_node(kind_bits(Kind::Node(Node::Module)), no_field, start);
        if !text.0.is_empty() {
            builder.token(kind_bits(Kind::Token(Token::Name)), no_field, start, end);
        }
        builder.leave_node(end);
        let source_text = std::str::from_utf8(text.0).unwrap_or_default();
        buffers.segments.clear();
        buffers.parents.clear();
        buffers.ends.clear();
        buffers.imports.clear();
        buffers.strings.clear();
        buffers.hosts.clear();
        let mut walked = WalkedTree {
            segments: buffers.segments,
            parents: buffers.parents,
            ends: buffers.ends,
            nodes: Vec::new(),
            imports: buffers.imports,
            strings: buffers.strings,
            annotations: BindingAnnotationTiming::Immediate,
            declarations: AnnotatedDeclarations::Unbound,
            names: buffers.names,
            text: NameText::from(source_text),
            completeness: Wholeness {
                syntax: SyntaxCompleteness::Complete,
                lexical: SyntaxCompleteness::Complete,
            },
        };
        on_walked(Walked::Whole(builder, &mut walked), &mut buffers.hosts);
        WalkBuffers {
            names: walked.names,
            parents: walked.parents,
            ends: walked.ends,
            strings: walked.strings,
            imports: walked.imports,
            segments: walked.segments,
            open_ends: buffers.open_ends,
            hosts: buffers.hosts,
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
