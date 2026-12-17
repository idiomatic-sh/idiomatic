//! SWC constructs the native DOM. A source wrapper keeps its subtree and the tokenizer's
//! source-ordered leaves separately: repaired DOM order never invents lexical order or ranges.
use super::constants::{HTML_WHITESPACE, NOT_UTF8};
use super::types::{PropertyValue, RecordedToken, Recording, SourceLength};
use super::writer;
use super::writer::Numbered;
use crate::domain::bases::interface::BasesServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{BASE, HREF};
use crate::domain::syntax::types::{Kind, Property};
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use swc_atoms::Atom;
use swc_common::BytePos;
use swc_common::input::StringInput;
use swc_html_ast::{Child, TokenAndSpan};
use swc_html_parser::error::Error;
use swc_html_parser::lexer::{Lexer, State};
use swc_html_parser::parser::input::ParserInput;
use swc_html_parser::parser::{Parser, ParserConfig};

/// The standards-compliant HTML tree builder.
#[derive(Debug)]
pub(super) struct SyntaxSwcHtmlParserAdapter<I, T, B> {
    /// Reads the valid UTF-8 prefix of the source.
    source: T,
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Resolves URL-valued attributes against the document base.
    resolver: B,
}

impl<I, T, B> SyntaxSwcHtmlParserAdapter<I, T, B> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(instruments: I, resolver: B, source: T) -> Self {
        Self {
            source,
            instruments,
            resolver,
        }
    }
}

impl<I: ParserInput> Iterator for Recording<'_, I> {
    type Item = TokenAndSpan;

    fn next(&mut self) -> Option<Self::Item> {
        let token = self.input.next()?;
        if let Some(kind) = super::schemas::token_kind(&token.token) {
            let from = writer::start(token.span);
            let to = writer::end(token.span);
            if kind == Token::Characters
                && let Some(last) = self.tokens.last_mut()
                && last.kind == Token::Characters
                && from <= last.to
            {
                last.to = last.to.max(to);
            } else {
                self.tokens.push(RecordedToken { kind, from, to });
            }
        }
        Some(token)
    }
}

impl<I: ParserInput> ParserInput for Recording<'_, I> {
    fn start_pos(&mut self) -> BytePos {
        self.input.start_pos()
    }

    fn last_pos(&mut self) -> BytePos {
        self.input.last_pos()
    }

    fn take_errors(&mut self) -> Vec<Error> {
        self.input.take_errors()
    }

    fn set_last_start_tag_name(&mut self, tag_name: &Atom) {
        self.input.set_last_start_tag_name(tag_name);
    }

    fn set_input_state(&mut self, state: State) {
        self.input.set_input_state(state);
    }

    fn set_adjusted_current_node_to_html_namespace(&mut self, value: bool) {
        self.input
            .set_adjusted_current_node_to_html_namespace(value);
    }
}

/// The offset a length of the text reaches.
fn offset(value: SourceLength) -> Offset {
    Offset::from(u32::try_from(value.0).unwrap_or(u32::MAX))
}

/// The `href` of the first `<base>` element of the document that has one, in tree order, template contents left out.
fn base_href(children: &[Child]) -> Option<WrittenTarget<'_>> {
    children.iter().find_map(|item| {
        let Child::Element(value) = item else {
            return None;
        };
        if value.tag_name == BASE
            && let Some(href) = value
                .attributes
                .iter()
                .find(|attribute| attribute.name == HREF && attribute.namespace.is_none())
                .and_then(|attribute| attribute.value.as_deref())
        {
            return Some(WrittenTarget(NameText::from(
                href.trim_matches(HTML_WHITESPACE),
            )));
        }
        base_href(&value.children)
    })
}

impl<I: Instruments, T: Trees + Send + Sync + 'static, B: BasesServicePort + Send + Sync + 'static>
    SyntaxReadServicePort<I> for SyntaxSwcHtmlParserAdapter<I, T, B>
{
    type Scratch = ();
    fn scratch(&self) -> Self::Scratch {}
    type Reader<'a, Tree: TreeRead> = SyntaxSwcHtmlParserReader<'a, Tree, I, T, B>;
}

/// The worker and its destination for one HTML file. SWC keeps no buffers across visits.
pub(super) struct SyntaxSwcHtmlParserReader<'a, Tree, I, T, B> {
    /// The source, base URL and lexical readers configured at the edge.
    worker: &'a SyntaxSwcHtmlParserAdapter<I, T, B>,
    /// The numbered file tree for this visit.
    writer: Numbered<'a, Tree, I, B>,
}

impl<'a, Tree, I, T, B>
    From<(
        &'a SyntaxSwcHtmlParserAdapter<I, T, B>,
        &'a mut Tree,
        &'a mut (),
    )> for SyntaxSwcHtmlParserReader<'a, Tree, I, T, B>
{
    fn from(
        (worker, writer, ()): (
            &'a SyntaxSwcHtmlParserAdapter<I, T, B>,
            &'a mut Tree,
            &'a mut (),
        ),
    ) -> Self {
        Self {
            worker,
            writer: Numbered::new(writer, &worker.instruments, &worker.resolver),
        }
    }
}

impl<Tree: TreeRead, I: Instruments, T: Trees, B: BasesServicePort> BoundSyntaxServicePort
    for SyntaxSwcHtmlParserReader<'_, Tree, I, T, B>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let worker = self.worker;
        let mark = worker.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxSwcHtmlParserAdapter.read)
        )));
        let out = &mut self.writer;
        let text: &[u8] = request.source.into();
        let source = <&str>::from(worker.source.readable_text(request.source).0);
        let readable = source.len();
        let lexer = Lexer::new(StringInput::new(
            source,
            BytePos(1),
            BytePos(u32::from(offset(SourceLength(readable))).saturating_add(1_u32)),
        ));
        let mut tokens = Vec::with_capacity((readable / 4_usize).max(32_usize));
        let mut parser = Parser::new(
            Recording {
                input: lexer,
                tokens: &mut tokens,
            },
            ParserConfig {
                scripting_enabled: true,
                ..ParserConfig::default()
            },
        );
        let document = parser.parse_document();
        let mut errors = parser.take_errors();
        drop(parser);
        out.enter(Kind::Node(Node::SourceFile), Offset::from(0_u32));
        match document {
            Ok(document) => {
                out.enter_dom(Node::Document, document.span);
                out.properties(&[PropertyValue {
                    key: Property::DocumentMode,
                    value: NameText::from(document.mode.as_str()),
                }]);
                let targeting = worker
                    .resolver
                    .based(request.path, base_href(&document.children));
                for item in &document.children {
                    out.child(item, &targeting);
                }
                out.leave(writer::end(document.span));
            }
            Err(error) => errors.push(error),
        }
        for error in errors {
            let message = error.message();
            let span = error.into_inner().0;
            let location = if span.is_dummy() {
                ByteSpan::NO_SPAN
            } else {
                ByteSpan {
                    start: writer::start(span),
                    end: writer::end(span),
                }
            };
            out.diagnose(
                NameText::from(message.as_ref()),
                location.start,
                location.end,
            );
        }
        out.lexical(&tokens, offset(SourceLength(readable)));
        if readable < text.len() {
            out.token(
                Kind::Extra(Extra::Error),
                offset(SourceLength(readable)),
                offset(SourceLength(text.len())),
            );
            out.diagnose(
                NameText::from(NOT_UTF8),
                offset(SourceLength(readable)),
                offset(SourceLength(text.len())),
            );
        }
        out.leave(offset(SourceLength(text.len())));
        worker.instruments.leave(mark, &[]);
        Ok(())
    }
}
