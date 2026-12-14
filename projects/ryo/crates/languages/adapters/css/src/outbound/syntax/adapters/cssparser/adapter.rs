//! The syntax port, implemented with `cssparser`, Servo's CSS Syntax Level 3 parser.

use super::constants::{CHARSET, CUSTOM_PROPERTY};
use super::types::{Body, ByteIndex, Contents, SheetWriter, TargetScratch, WriterBuffers};
use super::walk::{HeldBuffers, Numbered};
use super::writer::service::Writer;
use super::writer::{Out, body_of, contents, place};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use cssparser::{
    AtRuleParser, BasicParseErrorKind, CowRcStr, DeclarationParser, ParseError, Parser,
    ParserState, QualifiedRuleParser, RuleBodyItemParser,
};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{FileTreeWriter, NameText, Offset, SyntaxAcceptance, TreeWrite as _};

/// The `cssparser` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxCssparserAdapter<I, T, V, W> {
    /// The worker's measuring kit.
    instruments: I,
    /// Source prefix reader.
    trees: T,
    /// Resolves URLs against the stylesheet path.
    targets: W,
    /// Records decoded text in the walked file.
    view: V,
}

impl<I, T, V, W> SyntaxCssparserAdapter<I, T, V, W> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(instruments: I, trees: T, view: V, targets: W) -> Self {
        Self {
            instruments,
            trees,
            targets,
            view,
        }
    }
}

impl<'i, O: Out, W: WalkedTargetsServicePort<O::Kit>> QualifiedRuleParser<'i>
    for Writer<'_, '_, O, W>
{
    type Prelude = ();
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Result<(), ParseError<()>> {
        let at = place(input);
        self.enter(Node::QualifiedRule, at);
        self.content_end = at;
        self.components(input);
        Ok(())
    }

    fn parse_block(
        &mut self,
        (): (),
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<()>> {
        self.open_body();
        self.rules(input);
        Ok(())
    }
}

impl<'i, O: Out, W: WalkedTargetsServicePort<O::Kit>> AtRuleParser<'i> for Writer<'_, '_, O, W> {
    type Prelude = Body;
    type AtRule = ();
    type Error = ();

    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<Body, ParseError<()>> {
        if name.eq_ignore_ascii_case(CHARSET) {
            return Err(ParseError::from_basic_kind(
                BasicParseErrorKind::AtRuleInvalid,
            ));
        }
        let at = place(input);
        let keyword = self.keyword_start(at);
        self.enter(Node::AtRule, keyword);
        self.content_end = at;
        self.components(input);
        Ok(body_of(NameText::from(name.as_ref())))
    }

    fn rule_without_block(&mut self, _body: Body, _start: &ParserState) -> Result<(), ()> {
        Ok(())
    }

    fn parse_block(
        &mut self,
        prelude: Body,
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<()>> {
        self.open_body();
        match prelude {
            Body::Rules => self.rules(input),
            Body::Components => self.components(input),
        }
        Ok(())
    }
}

impl<'i, O: Out, W: WalkedTargetsServicePort<O::Kit>> DeclarationParser<'i>
    for Writer<'_, '_, O, W>
{
    type Declaration = ();
    type Error = ();

    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        start: &ParserState,
    ) -> Result<(), ParseError<()>> {
        let begin = input.state();
        if !name.starts_with(CUSTOM_PROPERTY) && contents(input) == Contents::HoldsBlock {
            return Err(ParseError::from_basic_kind(
                BasicParseErrorKind::UnexpectedToken,
            ));
        }
        input.reset(&begin);
        self.enter(Node::Declaration, ByteIndex(start.position().byte_index()));
        self.content_end = ByteIndex(begin.position().byte_index());
        self.components(input);
        self.leave(self.content_end);
        Ok(())
    }
}

impl<O: Out, W: WalkedTargetsServicePort<O::Kit>> RuleBodyItemParser<'_, (), ()>
    for Writer<'_, '_, O, W>
{
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        true
    }
}

impl<
    I: ryo_language::Instruments,
    T: ryo_language::Trees + Send + Sync + 'static,
    V: FileViewServicePort<I>,
    W: WalkedTargetsServicePort<I>,
> SyntaxOutboundPort<I> for SyntaxCssparserAdapter<I, T, V, W>
{
    type Scratch = ParserScratch;
    type Reader<'a, 'tree: 'a> = SyntaxCssparserReader<'a, 'tree, I, T, V, W>;
}

/// Binds the parser to the worker's buffers and this file's writer.
pub(super) struct SyntaxCssparserReader<'a, 'tree, I, T, V, W> {
    /// Dependencies selected for this worker.
    parser: &'a SyntaxCssparserAdapter<I, T, V, W>,
    /// Destination for this file's syntax.
    builder: &'a mut FileTreeWriter<'tree, I>,
    /// Workspace reused across reads.
    scratch: &'a mut ParserScratch,
}

impl<'a, 'tree, I, T, V, W>
    From<(
        &'a SyntaxCssparserAdapter<I, T, V, W>,
        &'a mut FileTreeWriter<'tree, I>,
        &'a mut ParserScratch,
    )> for SyntaxCssparserReader<'a, 'tree, I, T, V, W>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxCssparserAdapter<I, T, V, W>,
            &'a mut FileTreeWriter<'tree, I>,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self {
            parser,
            builder,
            scratch,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    T: ryo_language::Trees + Send + Sync,
    V: FileViewServicePort<I>,
    W: WalkedTargetsServicePort<I>,
> SyntaxReadServicePort for SyntaxCssparserReader<'_, '_, I, T, V, W>
{
    fn read(
        &mut self,
        request: &ryo_language::WalkRequest<'_>,
    ) -> Result<(), ryo_language::WalkError> {
        let scratch = &mut *self.scratch;
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        let builder = &mut *self.builder;
        let mark = self
            .parser
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxCssparserAdapter.read)
            )));
        builder.enter_node(
            kind_bits(Kind::Node(Node::Stylesheet)),
            field_bits(Field::None),
            Offset::from(0_u32),
        );
        let held = HeldBuffers {
            ops: &mut scratch.held_ops,
            text: &mut scratch.held_text,
            parts: &mut scratch.decl_parts,
            roles: &mut scratch.decl_roles,
        };
        let writer_buffers = WriterBuffers {
            open: &mut scratch.open,
            error_text: &mut scratch.error_text,
            targets: TargetScratch {
                url_text: &mut scratch.url_text,
                resolved_text: &mut scratch.resolved_text,
                joined_text: &mut scratch.joined_text,
                path_parts: &mut scratch.path_parts,
            },
        };
        let sheet = SheetWriter {
            instruments: &self.parser.instruments,
            trees: &self.parser.trees,
            targets: &self.parser.targets,
            out: Numbered::new(
                builder,
                request.source,
                &mut scratch.decodings,
                held,
                &self.parser.view,
            ),
        };
        let out = sheet.sheet_into(request.source, request.path, writer_buffers);
        let said = usize::from(out.said);
        out.builder.set_syntax_acceptance(if said == 0 {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}
