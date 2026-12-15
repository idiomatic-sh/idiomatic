//! Finite recognition of static standard format specs for Python language facts.
use super::constants::{DYNAMIC, INVALID_TYPE, OTHER_ERROR, RECOGNIZED};
use super::interface::StandardFormatSpec;
use super::types::{
    Alignment, DecimalDigit, FormatSpecText, NestedFields, PresentationCharacter,
    StandardFormatTarget, StandardSpecOutcome,
};
use crate::domain::format_syntax::types::FormatCharacter;
use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::literal_facts::types::StringValue;
use crate::domain::node::interface::NodeServicePort;

use crate::domain::spec_facts::constants::{FSTRING, NO_TEXT};
use crate::domain::spec_facts::interface::SpecFacts;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;
use crate::domain::unresolved_names::types::Unresolved;
use ruff_python_ast::AnyNodeRef;

/// The `standard_format_spec` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StandardFormatSpecService;

impl StandardFormatSpec for StandardFormatSpecService {
    fn label(&self, outcome: StandardSpecOutcome) -> ryo_language::NameText<'static> {
        ryo_language::NameText::from(match outcome {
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
}

/// Project interpolation rows using the selected field and node readers.
#[derive(Debug)]
pub(crate) struct FStringWriter<I, G, F, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Read typed nodes and intern words.
    nodes: G,
    /// Interpolation ownership and ordering.
    facts: F,
}

impl<Voc: crate::domain::model_names::interface::NameBatchServicePort, I, G, F>
    FStringWriter<I, G, F, Voc>
{
    /// Bind the two readers once per worker.
    pub(crate) const fn new(spelling: Voc, nodes: G, facts: F, instruments: I) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
            facts,
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: NodeServicePort,
    F: SpecFacts,
> super::interface::WriteFString for FStringWriter<I, G, F, Voc>
{
    fn conversion_word(
        &self,
        words: &mut ryo_language::Dictionary,
        conversion: Option<FormatCharacter>,
    ) -> ryo_language::Symbol {
        let mut buffer = [0_u8; 4];
        self.spelling.word(
            words,
            conversion.map_or(ryo_language::NameText::from(NO_TEXT), |each| {
                ryo_language::NameText::from(&*each.0.encode_utf8(&mut buffer))
            }),
        )
    }

    fn invalid_type_word(
        &self,
        words: &mut ryo_language::Dictionary,
        outcome: StandardSpecOutcome,
    ) -> ryo_language::Symbol {
        let mut buffer = [0_u8; 4];
        self.spelling.word(
            words,
            match outcome {
                StandardSpecOutcome::InvalidType(character) => {
                    ryo_language::NameText::from(&*character.0.encode_utf8(&mut buffer))
                }
                StandardSpecOutcome::Recognized
                | StandardSpecOutcome::Dynamic
                | StandardSpecOutcome::OtherError => ryo_language::NameText::from(NO_TEXT),
            },
        )
    }

    fn fstring_rows(
        &self,
        input: super::types::FStringInput<'_, '_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatSpecificationRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FStringWriter.fstring_rows)
            )));
        let super::types::FStringInput {
            syntax,
            target,
            owned,
            memo,
            text,
        } = input;
        self.facts.owned_fields(syntax, owned);
        for group in owned.chunk_by(|left, right| left.owner == right.owner) {
            for (ordinal, each) in group.iter().enumerate() {
                let Some(AnyNodeRef::InterpolatedElement(interpolation)) =
                    self.nodes.node_at(syntax, each.field)
                else {
                    continue;
                };
                let Some(spec) = &interpolation.format_spec else {
                    continue;
                };
                let Some(origin) = self.nodes.id_of(&**spec) else {
                    continue;
                };
                let (value, outcome) =
                    match LiteralFactsService.format_spec_value(AnyNodeRef::from(&**spec), text) {
                        Some(StringValue::Known(text)) => (
                            self.spelling.word(words, text),
                            StandardFormatSpecService.recognize(
                                FormatSpecText(<&str>::from(text)),
                                false.into(),
                                target,
                            ),
                        ),
                        Some(StringValue::Interpolated) => (
                            UnresolvedNamesService.unknown(Unresolved::InterpolatedString),
                            StandardSpecOutcome::Dynamic,
                        ),
                        None => continue,
                    };
                let parent = self.facts.parent_place(syntax, group, *each);
                rows.write(ryo_language::FormatSpecificationRow {
                    id: self.nodes.node_cell(syntax, each.owner),
                    ordinal: ryo_language::Integer::from(
                        i64::try_from(ordinal).unwrap_or(i64::MAX),
                    ),
                    parent_ordinal: ryo_language::Integer::from(
                        parent.map_or(-1, |place| i64::try_from(place.0).unwrap_or(i64::MAX)),
                    ),
                    origin: self.nodes.node_cell(syntax, origin),
                    source_kind: self.spelling.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(FSTRING),
                    ),
                    value,
                    outcome: self.spelling.fixed_word(
                        words,
                        memo,
                        StandardFormatSpecService.label(outcome),
                    ),
                    invalid_type: self.invalid_type_word(words, outcome),
                    selector: self.spelling.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(NO_TEXT),
                    ),
                    conversion: self.conversion_word(
                        words,
                        interpolation.conversion.to_char().map(FormatCharacter),
                    ),
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, origin),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
