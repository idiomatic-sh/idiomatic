//! The syntax port, implemented with `cssparser`, Servo's CSS Syntax Level 3 parser.

use super::constants::{CHARSET, CUSTOM_PROPERTY};
use super::types::{Body, ByteIndex, Contents};
use super::writer::service::{WriteSheet, Writer};
use super::writer::{Out, body_of, contents, place};
use crate::domain::file_view::types::CssScratch;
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
    FileTreeWriter, NameText, Offset, SourcePath, SyntaxAcceptance, TreeWrite as _,
};

/// The `cssparser` syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxCssparserAdapter<I, W> {
    /// Measures the entire parse operation.
    pub(crate) instruments: I,
    /// Writes the stylesheet with the selected file, target and source readers.
    pub(crate) writer: W,
}

impl<'i, O: Out, R: crate::domain::walked_targets::interface::WalkedTargets> QualifiedRuleParser<'i>
    for Writer<'_, '_, O, R>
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

impl<'i, O: Out, R: crate::domain::walked_targets::interface::WalkedTargets> AtRuleParser<'i>
    for Writer<'_, '_, O, R>
{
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

impl<'i, O: Out, R: crate::domain::walked_targets::interface::WalkedTargets> DeclarationParser<'i>
    for Writer<'_, '_, O, R>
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

impl<O: Out, R: crate::domain::walked_targets::interface::WalkedTargets>
    RuleBodyItemParser<'_, (), ()> for Writer<'_, '_, O, R>
{
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        true
    }
}

impl<I: ryo_language::Instruments, W: WriteSheet<I> + Send + Sync> SyntaxPort<I>
    for SyntaxCssparserAdapter<I, W>
{
    fn read(
        &self,
        text: SyntaxSource<'_>,
        at: SourcePath<'_>,
        scratch: &mut CssScratch,
        builder: &mut FileTreeWriter<'_, I>,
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
        let said = usize::from(self.writer.sheet_into(builder, text, at, scratch));
        builder.set_syntax_acceptance(if said == 0 {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.instruments.leave(mark, &[]);
    }
}
