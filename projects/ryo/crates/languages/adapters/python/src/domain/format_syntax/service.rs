//! Grammar vocabulary and whole-file projection of decoded percent-format outcomes.

/// Stable replay identifier retained when the writer moved into the service.
const POINT_PARSE_ROWS: &str = concat!(
    module_path!(),
    stringify!(::),
    stringify!(PercentWriter.parse_rows)
);
/// Stable replay identifier retained when the writer moved into the service.
const POINT_FIELD_ROWS: &str = concat!(
    module_path!(),
    stringify!(::),
    stringify!(PercentWriter.field_rows)
);

use super::constants::INCOMPLETE;
use super::constants::{
    DECODED_PERCENT_STRING, DOT_QUANTITY, FIXED_QUANTITY, INCOMPLETE_FORMAT, MAPPING, NO_CHARACTER,
    NO_ERROR_CATEGORY, NO_KEY, NO_QUANTITY, PERCENT_MALFORMED, PERCENT_PARSED, PERCENT_STRING,
    PERCENT_UNAVAILABLE, PERCENT_UNKNOWN_INPUT, POSITIONAL, STAR_QUANTITY,
    UNMATCHED_KEY_PARENTHESES, UNSUPPORTED_FORMAT_CHARACTER, WIDTH_OR_PRECISION_TOO_LARGE,
};
use super::interface::FormatSyntax;
use super::types::{
    DynamicInput, ErrorParts, FormatArgument, FormatParseResult, FormatQuantityMode,
    PercentOutcome, Summarized,
};
use super::types::{FlagRecognition, FlagSpelling, FormatCharacter, FormatFlags, FormatProperty};
use super::types::{FormatErrorKind, FormatSummary};
use crate::domain::model_names::interface::ModelNames;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node_projection::interface::{NodeRows, NodeWords};
use crate::domain::node_projection::types::RowProjection;
use crate::domain::node_projection::types::SyntaxFile;

/// The `format_syntax` concept's implementation.
#[derive(Clone, Debug)]
pub(crate) struct FormatSyntaxService<I, N, W> {
    /// Row policies selected at the provider root.
    projection: RowProjection<N, W>,
    /// Recording kit selected at provider construction.
    instruments: I,
}

impl<I: ryo_language::Instruments, N, W> FormatSyntaxService<I, N, W> {
    /// Bind row projection and instrumentation once for all files.
    pub(crate) const fn new(projection: RowProjection<N, W>, instruments: I) -> Self {
        Self {
            projection,
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments, N: NodeRows + NodeWords, W: ModelNames> FormatSyntax
    for FormatSyntaxService<I, N, W>
{
    fn summary_of(&self, result: Option<&FormatParseResult>, unknown: DynamicInput) -> Summarized {
        let summarized = |summary, outcome| Summarized {
            summary,
            outcome: ryo_language::NameText::from(outcome),
        };
        match result {
            Some(FormatParseResult::Parsed(parsed)) => summarized(parsed.summary, PERCENT_PARSED),
            Some(FormatParseResult::Malformed(_)) => {
                summarized(FormatSummary::default(), PERCENT_MALFORMED)
            }
            None if unknown == DynamicInput::Observed => {
                summarized(FormatSummary::default(), PERCENT_UNKNOWN_INPUT)
            }
            Some(FormatParseResult::Unavailable) | None => {
                summarized(FormatSummary::default(), PERCENT_UNAVAILABLE)
            }
        }
    }

    fn error_parts(&self, result: Option<&FormatParseResult>) -> ErrorParts {
        let Some(FormatParseResult::Malformed(error)) = result else {
            return ErrorParts {
                category: ryo_language::NameText::from(NO_ERROR_CATEGORY),
                character: None,
                index: ryo_language::Integer::from(0),
            };
        };
        let category = match error.kind {
            FormatErrorKind::UnmatchedKeyParentheses => UNMATCHED_KEY_PARENTHESES,
            FormatErrorKind::IncompleteFormat => INCOMPLETE_FORMAT,
            FormatErrorKind::UnsupportedFormatCharacter => UNSUPPORTED_FORMAT_CHARACTER,
            FormatErrorKind::WidthOrPrecisionTooLarge => WIDTH_OR_PRECISION_TOO_LARGE,
        };
        ErrorParts {
            category: ryo_language::NameText::from(category),
            character: error.character,
            index: ryo_language::Integer::from(i64::try_from(error.index.0).unwrap_or(i64::MAX)),
        }
    }

    fn property_flag(&self, property: FormatProperty) -> ryo_language::Flag {
        if bool::from(property) {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        }
    }

    fn quantity_mode(&self, value: FormatQuantityMode) -> ryo_language::NameText<'static> {
        ryo_language::NameText::from(match value {
            FormatQuantityMode::None => NO_QUANTITY,
            FormatQuantityMode::Fixed => FIXED_QUANTITY,
            FormatQuantityMode::Star => STAR_QUANTITY,
            FormatQuantityMode::Dot => DOT_QUANTITY,
        })
    }

    fn argument_kind(&self, argument: &FormatArgument) -> ryo_language::NameText<'static> {
        ryo_language::NameText::from(match argument {
            FormatArgument::Positional => POSITIONAL,
            FormatArgument::Mapping(_) => MAPPING,
        })
    }

    fn mapping_key<'a>(&self, argument: &'a FormatArgument) -> ryo_language::NameText<'a> {
        ryo_language::NameText::from(match argument {
            FormatArgument::Positional => NO_KEY,
            FormatArgument::Mapping(key) => key.0.as_str(),
        })
    }

    fn flag_text(&self, flags: FormatFlags) -> FlagSpelling {
        let index = usize::from(flags.space_sign)
            | (usize::from(flags.alternate_form) << 1_i32)
            | (usize::from(flags.sign) << 2_i32)
            | (usize::from(flags.left_adjust) << 3_i32)
            | (usize::from(flags.zero_pad) << 4_i32);
        FlagSpelling(
            super::constants::FLAG_SPELLINGS
                .get(index)
                .copied()
                .unwrap_or_default(),
        )
    }
}

impl std::ops::AddAssign<usize> for super::types::PositionalConsumption {
    fn add_assign(&mut self, rhs: usize) {
        self.0 += rhs;
    }
}

/// Whether the file was read whole: a percent-format reading of a file the parser or the lexer refused a part of is partial.
fn read_whole(
    file: &SyntaxFile<'_, impl ryo_language::Instruments>,
) -> ryo_language::SyntaxCompleteness {
    if file.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
        ryo_language::SyntaxCompleteness::Incomplete
    } else {
        file.completeness.lexical
    }
}

impl<I: ryo_language::Instruments, N: NodeRows + NodeWords, W: ModelNames>
    super::interface::WriteFormats for FormatSyntaxService<I, N, W>
{
    fn parse_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatParseRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(POINT_PARSE_ROWS));
        let mut whole = read_whole(syntax);
        for PercentOutcome { id, parsed } in outcomes {
            let parsed = parsed.as_ref();
            let summary = self.summary_of(parsed, DynamicInput::from(parsed.is_none()));
            let error = self.error_parts(parsed);
            let mut buffer = [0_u8; 4];
            let character = match error.character {
                Some(character) => &*character.0.encode_utf8(&mut buffer),
                None => NO_CHARACTER,
            };
            if matches!(parsed, Some(FormatParseResult::Unavailable)) {
                whole = ryo_language::SyntaxCompleteness::Incomplete;
            }
            rows.write(ryo_language::FormatParseRow {
                id: self.projection.nodes.node_cell(syntax, id),
                dialect: self.projection.names.fixed_word(
                    words,
                    memo,
                    ryo_language::NameText::from(PERCENT_STRING),
                ),
                representation: self.projection.names.fixed_word(
                    words,
                    memo,
                    ryo_language::NameText::from(DECODED_PERCENT_STRING),
                ),
                outcome: self
                    .projection
                    .names
                    .fixed_word(words, memo, summary.outcome),
                error_category: self
                    .projection
                    .names
                    .fixed_word(words, memo, error.category),
                error_character: self
                    .projection
                    .nodes
                    .word(words, ryo_language::NameText::from(character)),
                error_index: error.index,
                positional_consumption: ryo_language::Integer::from(
                    i64::try_from(summary.summary.positional_consumption.0).unwrap_or(i64::MAX),
                ),
                mapping_present: self.property_flag(summary.summary.mapping_present),
                dynamic_width: self.property_flag(summary.summary.dynamic_width),
                dynamic_precision: self.property_flag(summary.summary.dynamic_precision),
                file: syntax.file,
                span: self.projection.nodes.span_at(syntax, id),
            });
        }
        if whole == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(
                ryo_language::ReportText::from(INCOMPLETE),
                ryo_language::Missing::Any,
            );
        }
        self.instruments.leave(mark, &[]);
    }
    fn field_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatFieldRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(POINT_FIELD_ROWS));
        let mut whole = read_whole(syntax);
        for PercentOutcome { id, parsed } in outcomes {
            let parsed = parsed.as_ref();
            if matches!(parsed, Some(FormatParseResult::Unavailable)) {
                whole = ryo_language::SyntaxCompleteness::Incomplete;
            }
            let Some(FormatParseResult::Parsed(parsed)) = parsed else {
                continue;
            };
            for field in &parsed.fields {
                let mut buffer = [0_u8; 4];
                let conversion = &*field.conversion.0.encode_utf8(&mut buffer);
                rows.write(ryo_language::FormatFieldRow {
                    id: self.projection.nodes.node_cell(syntax, id),
                    ordinal: ryo_language::Integer::from(
                        i64::try_from(field.ordinal.0).unwrap_or(i64::MAX),
                    ),
                    argument_kind: self.projection.names.fixed_word(
                        words,
                        memo,
                        self.argument_kind(&field.argument),
                    ),
                    mapping_key: self
                        .projection
                        .nodes
                        .word(words, self.mapping_key(&field.argument)),
                    conversion: self
                        .projection
                        .nodes
                        .word(words, ryo_language::NameText::from(conversion)),
                    width_mode: self.projection.names.fixed_word(
                        words,
                        memo,
                        self.quantity_mode(field.width),
                    ),
                    precision_mode: self.projection.names.fixed_word(
                        words,
                        memo,
                        self.quantity_mode(field.precision),
                    ),
                    file: syntax.file,
                    span: self.projection.nodes.span_at(syntax, id),
                });
            }
        }
        if whole == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(
                ryo_language::ReportText::from(INCOMPLETE),
                ryo_language::Missing::Any,
            );
        }
        self.instruments.leave(mark, &[]);
    }
}

impl<I: ryo_language::Instruments, N: NodeRows + NodeWords, W: ModelNames>
    super::interface::ReadFlags for FormatSyntaxService<I, N, W>
{
    fn insert_flag(&self, flags: &mut FormatFlags, character: FormatCharacter) -> FlagRecognition {
        match character.0 {
            ' ' => flags.space_sign = FormatProperty::Present,
            '#' => flags.alternate_form = FormatProperty::Present,
            '+' => flags.sign = FormatProperty::Present,
            '-' => flags.left_adjust = FormatProperty::Present,
            '0' => flags.zero_pad = FormatProperty::Present,
            _ => return FlagRecognition::Other,
        }
        FlagRecognition::Consumed
    }
}
