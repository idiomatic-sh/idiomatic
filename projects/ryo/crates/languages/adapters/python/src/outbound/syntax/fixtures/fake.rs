//! Independent syntax reader for module and comment fixtures.
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model::types::TextBuffer;
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_view::types::{Built, ParsedModule, PythonScratch};
use crate::domain::node::types::{WalkedAst, Wholeness};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::ParsedModuleServicePort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::settings::Settings;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// Test double writing a module root and optional single token.
pub(crate) struct SyntaxFake;

impl SyntaxFake {
    /// Select the independent syntax reader.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: Instruments> SyntaxReadServicePort<I> for SyntaxFake {
    type Scratch = PythonScratch;
    fn scratch(&self) -> Self::Scratch {
        PythonScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxFakeReader<'a, Tree>;
}

/// Borrow one destination and retain the completed module for the visitor.
pub(crate) struct SyntaxFakeReader<'a, Tree> {
    /// File tree under construction.
    builder: Option<&'a mut Tree>,
    /// Shared language model.
    scratch: &'a mut PythonScratch,
    /// The module once read.
    ast: Option<WalkedAst>,
}

impl<'a, Tree> From<(&'a SyntaxFake, &'a mut Tree, &'a mut PythonScratch)>
    for SyntaxFakeReader<'a, Tree>
{
    fn from(
        (SyntaxFake, builder, scratch): (&'a SyntaxFake, &'a mut Tree, &'a mut PythonScratch),
    ) -> Self {
        Self {
            builder: Some(builder),
            scratch,
            ast: None,
        }
    }
}

impl<Tree: TreeRead> BoundSyntaxServicePort for SyntaxFakeReader<'_, Tree> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        if self.ast.is_some() {
            return Err(WalkError::Library);
        }
        let builder = self.builder.as_deref_mut().ok_or(WalkError::Library)?;
        let bytes: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(bytes.len()).expect("short source"));
        let start = Offset::from(0_u32);
        let none = FieldCode::from(0_u16);
        builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Module)),
            none,
            start,
        );
        if !bytes.is_empty() {
            let token = if bytes.starts_with(b"#") {
                Token::Comment
            } else {
                Token::Name
            };
            builder.token(
                syntax_types::kind_bits(Kind::Token(token)),
                none,
                start,
                end,
            );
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
            TextBuffer(text)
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
            node_count: Count::from(1_usize),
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

impl<I: Instruments> SyntaxOutboundPort<I> for SyntaxFake {
    fn settings(&self) -> Settings {
        Settings::default()
    }
    type Session<'a, T: TreeRead> = <Self as SyntaxReadServicePort<I>>::Reader<'a, T>;
}
impl<T: TreeRead> ParsedModuleServicePort for SyntaxFakeReader<'_, T> {
    fn parsed(&mut self) -> Result<ParsedModule<'_>, WalkError> {
        let reader = self;
        let ast = reader.ast.as_ref().ok_or(WalkError::Library)?;
        Ok(ParsedModule {
            table: TreeRead::finished(reader.builder.take().ok_or(WalkError::Library)?).as_ref(),
            ast,
            model: &mut reader.scratch.model,
            built: Built::default(),
        })
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
