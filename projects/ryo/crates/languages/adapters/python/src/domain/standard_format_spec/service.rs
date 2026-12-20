//! Finite recognition of static standard format specs for Python language facts.
use super::constants::{DYNAMIC, INVALID_TYPE, OTHER_ERROR, RECOGNIZED};
use super::interface::{StandardFormatSpecProjectionServicePort, StandardFormatSpecServicePort};
use super::types::StandardFormatSpecInputs;
use super::types::{
    Alignment, ConversionChoice, DecimalDigit, FStringInput, FormatSpecText, NestedFields,
    PresentationCharacter, StandardFormatTarget, StandardSpecOutcome,
};
use crate::domain::format_syntax::types::FormatCharacter;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::literal_facts::types::{StringValue, StringValueMatch};
use crate::domain::model_lexical::types::FoundNode;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::NodePosition;
use crate::domain::spec_facts::constants::{FSTRING, NO_TEXT};
use crate::domain::spec_facts::interface::SpecFactsServicePort;
use crate::domain::spec_facts::types::ParentSpecPlace;
use crate::domain::unresolved_names::types::Unresolved;
use ruff_python_ast::AnyNodeRef;
use ryo_language::Dictionary;
use ryo_language::FormatSpecificationRow;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::RowsServicePort as Rows;
use ryo_language::Symbol;

/// Project interpolation rows using the selected field and node readers.
#[derive(Debug)]
pub(super) struct StandardFormatSpecService<I, Source, Out = ()> {
    /// Provider recorder.
    instruments: I,
    /// Dependencies of the worker or a reference to that worker for one request.
    specifications: Source,
    /// Row destination for one request.
    rows: Out,
}

impl<Voc: NameBatchServicePort, I: Instruments, Lit: LiteralFactsServicePort, G, F>
    StandardFormatSpecService<I, StandardFormatSpecInputs<G, F, Voc, Lit>>
{
    /// Bind the two readers once per worker.
    pub(super) const fn new(
        spelling: Voc,
        nodes: G,
        facts: F,
        literals: Lit,
        instruments: I,
    ) -> Self {
        Self {
            instruments,
            specifications: StandardFormatSpecInputs {
                spelling,
                nodes,
                literals,
                facts,
            },
            rows: (),
        }
    }
}

impl<
    Voc: NameBatchServicePort,
    I: Instruments,
    Lit: LiteralFactsServicePort,
    G: NodeServicePort,
    F: SpecFactsServicePort,
> StandardFormatSpecServicePort
    for StandardFormatSpecService<I, StandardFormatSpecInputs<G, F, Voc, Lit>>
{
    fn label(&self, outcome: StandardSpecOutcome) -> NameText<'static> {
        NameText::from(match outcome {
            StandardSpecOutcome::Recognized => RECOGNIZED,
            StandardSpecOutcome::Dynamic => DYNAMIC,
            StandardSpecOutcome::InvalidType(_) => INVALID_TYPE,
            StandardSpecOutcome::OtherError => OTHER_ERROR,
        })
    }

    fn recognize(
        &self,
        raw: FormatSpecText<'_>,
        nested: NestedFields,
        target: StandardFormatTarget,
    ) -> StandardSpecOutcome {
        if nested == NestedFields::Present {
            return StandardSpecOutcome::Dynamic;
        }
        let mut chars = raw.0.chars().peekable();
        let mut lookahead = chars.clone();
        let first = lookahead.next();
        let second = lookahead.next();
        if second.is_some_and(|character| Alignment::from(character) != Alignment::Other) {
            let _fill = chars.next();
            let _alignment = chars.next();
        } else if first.is_some_and(|character| Alignment::from(character) != Alignment::Other) {
            let _alignment = chars.next();
        } else {
            // No alignment specifier.
        }
        if chars
            .peek()
            .is_some_and(|character| matches!(*character, '+' | '-' | ' '))
        {
            let _sign = chars.next();
        }
        // Python 3.11 introduced sign-aware zero coercion as the `z` option.
        if target >= super::constants::ZERO_COERCION_TARGET && chars.peek() == Some(&'z') {
            let _zero_coercion = chars.next();
        }
        if chars.peek() == Some(&'#') {
            let _alternate = chars.next();
        }
        if chars.peek() == Some(&'0') {
            let _zero = chars.next();
        }
        while chars
            .peek()
            .is_some_and(|character| DecimalDigit::from(*character) == DecimalDigit::Decimal)
        {
            let _width = chars.next();
        }
        if chars
            .peek()
            .is_some_and(|character| matches!(*character, ',' | '_'))
        {
            let _grouping = chars.next();
        }
        if chars.peek() == Some(&'.') {
            let _dot = chars.next();
            if !chars
                .peek()
                .is_some_and(|character| DecimalDigit::from(*character) == DecimalDigit::Decimal)
            {
                return StandardSpecOutcome::OtherError;
            }
            while chars
                .peek()
                .is_some_and(|character| DecimalDigit::from(*character) == DecimalDigit::Decimal)
            {
                let _precision = chars.next();
            }
        }
        let Some(presentation) = chars.next() else {
            return StandardSpecOutcome::Recognized;
        };
        if !matches!(
            presentation,
            's' | 'b' | 'c' | 'd' | 'o' | 'x' | 'X' | 'n' | 'e' | 'E' | 'f' | 'F' | 'g' | 'G' | '%'
        ) {
            return StandardSpecOutcome::InvalidType(PresentationCharacter(presentation));
        }
        if chars.next().is_some() {
            StandardSpecOutcome::OtherError
        } else {
            StandardSpecOutcome::Recognized
        }
    }
    fn conversion_word(&self, words: &mut Dictionary, conversion: ConversionChoice) -> Symbol {
        let mut buffer = [0_u8; 4];
        self.specifications.spelling.word(
            words,
            match conversion {
                ConversionChoice::Explicit(each) => {
                    NameText::from(&*each.0.encode_utf8(&mut buffer))
                }
                ConversionChoice::Default => NameText::from(NO_TEXT),
            },
        )
    }

    fn invalid_type_word(&self, words: &mut Dictionary, outcome: StandardSpecOutcome) -> Symbol {
        let mut buffer = [0_u8; 4];
        self.specifications.spelling.word(
            words,
            match outcome {
                StandardSpecOutcome::InvalidType(character) => {
                    NameText::from(&*character.0.encode_utf8(&mut buffer))
                }
                StandardSpecOutcome::Recognized
                | StandardSpecOutcome::Dynamic
                | StandardSpecOutcome::OtherError => NameText::from(NO_TEXT),
            },
        )
    }

    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, Out>
        = StandardFormatSpecService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a,
        Out: 'a;
}
impl<'a, Out, I: Instruments, Worker: StandardFormatSpecServicePort<Recorder = I>>
    From<(&'a Worker, &'a mut Out)> for StandardFormatSpecService<&'a I, &'a Worker, &'a mut Out>
{
    fn from((specifications, rows): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            specifications,
            rows,
            instruments: specifications.instruments(),
        }
    }
}
impl<
    Voc: NameBatchServicePort,
    I: Instruments,
    Lit: LiteralFactsServicePort,
    G: NodeServicePort,
    F: SpecFactsServicePort,
    Out,
> StandardFormatSpecProjectionServicePort<Out>
    for StandardFormatSpecService<
        &I,
        &StandardFormatSpecService<I, StandardFormatSpecInputs<G, F, Voc, Lit>>,
        &mut Out,
    >
{
    fn fstring_rows(&mut self, input: FStringInput<'_, '_>, words: &mut Dictionary)
    where
        Out: Rows<FormatSpecificationRow>,
    {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FStringWriter.fstring_rows)
        )));
        let FStringInput {
            syntax,
            target,
            owned,
            memo,
            text,
        } = input;
        let inputs = &self.specifications.specifications;
        inputs.facts.owned_fields(syntax, owned);
        for group in owned.chunk_by(|left, right| left.owner == right.owner) {
            for (ordinal, each) in group.iter().enumerate() {
                let FoundNode::Present(AnyNodeRef::InterpolatedElement(interpolation)) =
                    inputs.nodes.node_at(syntax, each.field)
                else {
                    continue;
                };
                let Some(spec) = &interpolation.format_spec else {
                    continue;
                };
                let NodePosition::Present(origin) = inputs.nodes.id_of(&**spec) else {
                    continue;
                };
                let (value, outcome) = match inputs
                    .literals
                    .format_spec_value(AnyNodeRef::from(&**spec), text)
                {
                    StringValueMatch::Value(StringValue::Known(text)) => (
                        inputs.spelling.word(words, text),
                        self.specifications.recognize(
                            FormatSpecText(<&str>::from(text)),
                            false.into(),
                            target,
                        ),
                    ),
                    StringValueMatch::Value(StringValue::Interpolated) => (
                        inputs.spelling.unknown(Unresolved::InterpolatedString),
                        StandardSpecOutcome::Dynamic,
                    ),
                    StringValueMatch::NotString => continue,
                };
                let parent = inputs.facts.parent_place(syntax, group, *each);
                self.rows.write(FormatSpecificationRow {
                    id: inputs.nodes.node_cell(syntax, each.owner),
                    ordinal: Integer::from(ryo_language::Count::from(ordinal).integer()),
                    parent_ordinal: Integer::from(match parent {
                        ParentSpecPlace::Nested(place) => {
                            ryo_language::Count::from(place.0).integer()
                        }
                        ParentSpecPlace::TopLevel => -1,
                    }),
                    origin: inputs.nodes.node_cell(syntax, origin),
                    source_kind: inputs
                        .spelling
                        .fixed_word(words, memo, NameText::from(FSTRING)),
                    value,
                    outcome: inputs.spelling.fixed_word(
                        words,
                        memo,
                        self.specifications.label(outcome),
                    ),
                    invalid_type: self.specifications.invalid_type_word(words, outcome),
                    selector: inputs
                        .spelling
                        .fixed_word(words, memo, NameText::from(NO_TEXT)),
                    conversion: self.specifications.conversion_word(
                        words,
                        ConversionChoice::from(
                            interpolation.conversion.to_char().map(FormatCharacter),
                        ),
                    ),
                    file: syntax.file,
                    span: inputs.nodes.span_at(syntax, origin),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
