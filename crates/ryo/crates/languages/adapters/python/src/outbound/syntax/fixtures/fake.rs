//! The fake of the `syntax` port: what tests stand in for it with.

use super::super::interface::SyntaxPort;
use super::super::types::{PythonSourceKind, ReportedSyntax, SyntaxSource};
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_lexical::types::WalkNames;
use crate::domain::node::types::{Walked, WalkedTree, Wholeness};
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
        names: WalkNames,
        on_walked: &mut impl FnMut(Walked<'_, '_, '_>) -> Vec<Position>,
    ) {
        let end = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let no_field = FieldCode::from(0_u16);
        builder.enter_node(kind_bits(Kind::Node(Node::Module)), no_field, start);
        if !text.0.is_empty() {
            builder.token(kind_bits(Kind::Token(Token::Name)), no_field, start, end);
        }
        builder.leave_node(end);
        let source_text = std::str::from_utf8(text.0).unwrap_or_default();
        let walked = WalkedTree {
            segments: Vec::new(),
            parents: Vec::new(),
            ends: Vec::new(),
            nodes: Vec::new(),
            imports: Vec::new(),
            strings: Vec::new(),
            annotations: BindingAnnotationTiming::Immediate,
            declarations: AnnotatedDeclarations::Unbound,
            names,
            text: NameText::from(source_text),
            completeness: Wholeness {
                syntax: SyntaxCompleteness::Complete,
                lexical: SyntaxCompleteness::Complete,
            },
        };
        let mut walked = walked;
        let _hosts = on_walked(Walked::Whole(builder, &mut walked));
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
