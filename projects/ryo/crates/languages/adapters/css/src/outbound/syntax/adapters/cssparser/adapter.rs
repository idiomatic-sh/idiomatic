//! The syntax port, implemented with `cssparser`, Servo's CSS Syntax Level 3 parser.

use super::constants::{BYTE_ORDER_MARK, CHARSET, CUSTOM_PROPERTY, NOT_UTF8};
use super::types::{Body, ByteIndex, Contents, CssText, TargetScratch, WriterBuffers};
use super::walk::{HeldBuffers, Numbered};
use super::writer::service::Writer;
use super::writer::{Out, body_of, contents, place};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{CssScratch, OpenClosing, OpenFrame};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::SyntaxSource;
use cssparser::{
    AtRuleParser, BasicParseErrorKind, CowRcStr, DeclarationParser, ParseError, Parser,
    ParserState, QualifiedRuleParser, RuleBodyItemParser,
};
use ryo_language::{
    ByteSlice, FileTreeWriter, NameText, Offset, SourcePath, SyntaxAcceptance, TreeWrite as _,
    Trees as _, TreesService,
};

/// The `cssparser` syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxCssparserAdapter<I> {
    /// The instrument kit supplied by the language composition root.
    pub(crate) instruments: I,
}

impl<'i, O: Out> QualifiedRuleParser<'i> for Writer<'_, '_, O> {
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

impl<'i, O: Out> AtRuleParser<'i> for Writer<'_, '_, O> {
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

impl<'i, O: Out> DeclarationParser<'i> for Writer<'_, '_, O> {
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

impl<O: Out> RuleBodyItemParser<'_, (), ()> for Writer<'_, '_, O> {
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        true
    }
}

/// Reads `text` into `out`, which holds the stylesheet node open, and closes the stylesheet.
fn sheet_into<O>(
    out: O,
    text: SyntaxSource<'_>,
    at: SourcePath<'_>,
    buffers: WriterBuffers<'_>,
) -> O
where
    O: Out,
{
    let readable: &str = TreesService.readable_text(ByteSlice::from(text.0)).0.into();
    let (base, sheet) = match readable.strip_prefix(BYTE_ORDER_MARK) {
        Some(rest) => (BYTE_ORDER_MARK.len_utf8(), rest),
        None => (0, readable),
    };
    let length = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
    buffers.open.clear();
    buffers.open.push(OpenFrame {
        node: Node::Stylesheet,
        closing: OpenClosing::AtContent,
    });
    buffers.error_text.0.clear();
    buffers.targets.url_text.0.clear();
    buffers.targets.resolved_text.0.clear();
    buffers.targets.joined_text.0.clear();
    buffers.targets.path_parts.clear();
    let mut writer = Writer {
        out,
        text: CssText(sheet),
        location: at,
        base: ByteIndex(base),
        written: ByteIndex(0),
        content_end: ByteIndex(0),
        open: buffers.open,
        error_text: buffers.error_text,
        targets: buffers.targets,
    };
    if base > 0 {
        writer.out.token(
            Kind::Extra(Extra::ByteOrderMark),
            Offset::from(0_u32),
            Offset::from(u32::try_from(base).unwrap_or(u32::MAX)),
            None,
        );
    }
    let mut parser = Parser::new(sheet);
    writer.stylesheet(&mut parser);
    writer.advance(ByteIndex(sheet.len()));
    let read = writer.offset(ByteIndex(sheet.len()));
    if read < length {
        writer
            .out
            .token(Kind::Extra(Extra::Error), read, length, None);
        writer.out.diagnose(NameText::from(NOT_UTF8), read, length);
    }
    writer.out.leave(length);
    writer.out
}

impl<I: ryo_language::Instruments> SyntaxPort for SyntaxCssparserAdapter<I> {
    fn read(
        &self,
        text: SyntaxSource<'_>,
        at: SourcePath<'_>,
        scratch: &mut CssScratch,
        builder: &mut FileTreeWriter<'_>,
    ) {
        let mark = self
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
            ops: &mut scratch.buffers.held_ops,
            text: &mut scratch.buffers.held_text,
            parts: &mut scratch.buffers.decl_parts,
            roles: &mut scratch.buffers.decl_roles,
        };
        let writer_buffers = WriterBuffers {
            open: &mut scratch.buffers.open,
            error_text: &mut scratch.buffers.error_text,
            targets: TargetScratch {
                url_text: &mut scratch.buffers.url_text,
                resolved_text: &mut scratch.buffers.resolved_text,
                joined_text: &mut scratch.buffers.joined_text,
                path_parts: &mut scratch.buffers.path_parts,
            },
        };
        let out = sheet_into(
            Numbered::new(
                builder,
                ByteSlice::from(text.0),
                &mut scratch.decodings,
                held,
            ),
            text,
            at,
            writer_buffers,
        );
        let said = usize::from(out.said);
        out.builder.set_syntax_acceptance(if said == 0 {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.instruments.leave(mark, &[]);
    }
}
