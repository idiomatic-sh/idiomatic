//! Independent syntax reader for module and comment fixtures.

use crate::domain::language::types::PythonSourceKind;
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_view::interface::ParsedModuleServicePort;
use crate::domain::model_view::types::Built;
use crate::domain::model_view::types::{ParsedModule, PythonScratch};
use crate::domain::node::types::{WalkedAst, Wholeness};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{
    FieldCode, FileTreeWriter, Instruments, Offset, Position, SyntaxCompleteness, TreeWrite as _,
    WalkError, WalkRequest,
};

/// Test double writing a module root and optional single token.
pub(crate) struct SyntaxFake;

impl SyntaxFake {
    /// Select the independent syntax reader.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: Instruments> SyntaxOutboundPort<I> for SyntaxFake {
    type Scratch = PythonScratch;
    type Reader<'a, 'tree: 'a> = SyntaxFakeReader<'a, 'tree, I>;
}

/// Borrow one destination and retain the completed module for the visitor.
pub(crate) struct SyntaxFakeReader<'a, 'tree, I> {
    /// File tree under construction.
    builder: Option<&'a mut FileTreeWriter<'tree, I>>,
    /// Shared language model.
    scratch: &'a mut PythonScratch,
    /// The module once read.
    ast: Option<WalkedAst>,
}

impl<'a, 'tree, I>
    From<(
        &'a SyntaxFake,
        &'a mut FileTreeWriter<'tree, I>,
        &'a mut PythonScratch,
    )> for SyntaxFakeReader<'a, 'tree, I>
{
    fn from(
        (SyntaxFake, builder, scratch): (
            &'a SyntaxFake,
            &'a mut FileTreeWriter<'tree, I>,
            &'a mut PythonScratch,
        ),
    ) -> Self {
        Self {
            builder: Some(builder),
            scratch,
            ast: None,
        }
    }
}

impl<I: Instruments> SyntaxReadServicePort for SyntaxFakeReader<'_, '_, I> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        if self.ast.is_some() {
            return Err(WalkError::Library);
        }
        let builder = self.builder.as_deref_mut().ok_or(WalkError::Library)?;
        let bytes: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(bytes.len()).expect("short source"));
        let start = Offset::from(0_u32);
        let none = FieldCode::from(0_u16);
        builder.enter_node(kind_bits(Kind::Node(Node::Module)), none, start);
        if !bytes.is_empty() {
            let token = if bytes.starts_with(b"#") {
                Token::Comment
            } else {
                Token::Name
            };
            builder.token(kind_bits(Kind::Token(token)), none, start, end);
        }
        builder.leave_node(end);
        let recovered = std::str::from_utf8(bytes).err().map(|_invalid| {
            let mut text = String::with_capacity(bytes.len());
            for chunk in bytes.utf8_chunks() {
                text.push_str(chunk.valid());
                if !chunk.invalid().is_empty() {
                    let from = text.len();
                    text.extend(std::iter::repeat_n('$', chunk.invalid().len()));
                    builder.diagnose(
                        Offset::from(u32::try_from(from).expect("short source")),
                        Offset::from(u32::try_from(text.len()).expect("short source")),
                        "invalid UTF-8".into(),
                    );
                }
            }
            text
        });
        let status = if recovered.is_some() {
            SyntaxCompleteness::Incomplete
        } else {
            SyntaxCompleteness::Complete
        };
        let (annotations, declarations) = match PythonSourceKind::from(request.path) {
            PythonSourceKind::Python => (
                BindingAnnotationTiming::Immediate,
                AnnotatedDeclarations::Unbound,
            ),
            PythonSourceKind::Stub => (
                BindingAnnotationTiming::Deferred,
                AnnotatedDeclarations::Declared,
            ),
        };
        self.ast = Some(WalkedAst {
            module: None,
            embedded: Vec::new(),
            node_count: ryo_language::Count::from(1_usize),
            parents: vec![Position::from(0_u32)],
            ends: vec![Position::from(1_u32)],
            segments: Vec::new(),
            annotations,
            declarations,
            recovered,
            completeness: Wholeness {
                syntax: status,
                lexical: status,
            },
        });
        Ok(())
    }
}

impl<I: Instruments> ParsedModuleServicePort<I> for SyntaxFake {
    fn parsed<'r>(reader: &'r mut Self::Reader<'_, '_>) -> Result<ParsedModule<'r, I>, WalkError> {
        let ast = reader.ast.as_ref().ok_or(WalkError::Library)?;
        Ok(ParsedModule {
            table: ryo_language::finished(reader.builder.take().ok_or(WalkError::Library)?),
            ast,
            model: &mut reader.scratch.model,
            built: Built::default(),
        })
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
