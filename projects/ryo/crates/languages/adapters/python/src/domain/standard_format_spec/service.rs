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
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::spec_facts::constants::{FSTRING, NO_TEXT};
use crate::domain::spec_facts::interface::SpecFacts as _;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;
use crate::domain::unresolved_names::types::Unresolved;
use ruff_python_ast::AnyNodeRef;

/// The `standard_format_spec` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StandardFormatSpecService;

impl StandardFormatSpec for StandardFormatSpecService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = super::types::FStringWriter<'i, I>;
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::FStringWriter {
            instruments,
            facts: crate::domain::spec_facts::service::SpecFactsService::new(instruments),
        }
    }

    fn label(&self, outcome: StandardSpecOutcome) -> ryo_language::NameText<'static> {
        ryo_language::NameText::from(match outcome {
            StandardSpecOutcome::Recognized => RECOGNIZED,
            StandardSpecOutcome::Dynamic => DYNAMIC,
            StandardSpecOutcome::InvalidType(_) => INVALID_TYPE,
            StandardSpecOutcome::OtherError => OTHER_ERROR,
        })
    }

    fn conversion_word(
        &self,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        conversion: Option<FormatCharacter>,
    ) -> ryo_language::Symbol {
        let mut buffer = [0_u8; 4];
        NodeService.word(
            words,
            conversion.map_or(ryo_language::NameText::from(NO_TEXT), |each| {
                ryo_language::NameText::from(&*each.0.encode_utf8(&mut buffer))
            }),
        )
    }

    fn invalid_type_word(
        &self,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        outcome: StandardSpecOutcome,
    ) -> ryo_language::Symbol {
        let mut buffer = [0_u8; 4];
        NodeService.word(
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

impl<I: ryo_language::Instruments> super::interface::WriteFString
    for super::types::FStringWriter<'_, I>
{
    fn fstring_rows(
        &self,
        input: super::types::FStringInput<'_, '_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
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
                    NodeService.node_at(syntax, each.field)
                else {
                    continue;
                };
                let Some(spec) = &interpolation.format_spec else {
                    continue;
                };
                let Some(origin) = NodeService.id_of(&**spec) else {
                    continue;
                };
                let (value, outcome) =
                    match LiteralFactsService.format_spec_value(AnyNodeRef::from(&**spec), text) {
                        Some(StringValue::Known(text)) => (
                            NodeService.word(words, text),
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
                    id: NodeService.node_cell(syntax, each.owner),
                    ordinal: ryo_language::Integer::from(
                        i64::try_from(ordinal).unwrap_or(i64::MAX),
                    ),
                    parent_ordinal: ryo_language::Integer::from(
                        parent.map_or(-1, |place| i64::try_from(place.0).unwrap_or(i64::MAX)),
                    ),
                    origin: NodeService.node_cell(syntax, origin),
                    source_kind: ModelNamesService.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(FSTRING),
                    ),
                    value,
                    outcome: ModelNamesService.fixed_word(
                        words,
                        memo,
                        StandardFormatSpecService.label(outcome),
                    ),
                    invalid_type: StandardFormatSpecService.invalid_type_word(words, outcome),
                    selector: ModelNamesService.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(NO_TEXT),
                    ),
                    conversion: StandardFormatSpecService.conversion_word(
                        words,
                        interpolation.conversion.to_char().map(FormatCharacter),
                    ),
                    file: syntax.file,
                    span: NodeService.span_at(syntax, origin),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
