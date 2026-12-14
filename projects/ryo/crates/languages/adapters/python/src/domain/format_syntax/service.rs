//! Grammar vocabulary and whole-file projection of decoded percent-format outcomes.
use super::constants::INCOMPLETE;
use super::constants::{
    DECODED_PERCENT_STRING, DOT_QUANTITY, FIXED_QUANTITY, INCOMPLETE_FORMAT, MAPPING, NO_CHARACTER,
    NO_ERROR_CATEGORY, NO_KEY, NO_QUANTITY, PERCENT_MALFORMED, PERCENT_PARSED, PERCENT_STRING,
    PERCENT_UNAVAILABLE, PERCENT_UNKNOWN_INPUT, POSITIONAL, STAR_QUANTITY,
    UNMATCHED_KEY_PARENTHESES, UNSUPPORTED_FORMAT_CHARACTER, WIDTH_OR_PRECISION_TOO_LARGE,
};

use super::types::{
    ArgumentSelection, FlagSpelling, FormatCharacter, FormatFlag, FormatFlags, FormatProperty,
};
use super::types::{
    DynamicInput, ErrorParts, FormatArgument, FormatParseResult, FormatQuantityMode,
    PercentOutcome, Summarized,
};
use super::types::{FormatErrorKind, FormatSummary};
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;

/// Returns the parse summary and its stable outcome label.
impl From<(Option<&FormatParseResult>, DynamicInput)> for Summarized {
    fn from((result, unknown): (Option<&FormatParseResult>, DynamicInput)) -> Self {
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
}

/// Returns the error category, character and scalar index, or empty defaults.
impl From<Option<&FormatParseResult>> for ErrorParts {
    fn from(result: Option<&FormatParseResult>) -> Self {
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
}

/// Converts a format property to the relation's typed flag.
impl From<FormatProperty> for ryo_language::Flag {
    fn from(property: FormatProperty) -> Self {
        if bool::from(property) {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        }
    }
}

/// Names how a field obtains its width or precision.
impl From<FormatQuantityMode> for ryo_language::NameText<'static> {
    fn from(value: FormatQuantityMode) -> Self {
        ryo_language::NameText::from(match value {
            FormatQuantityMode::None => NO_QUANTITY,
            FormatQuantityMode::Fixed => FIXED_QUANTITY,
            FormatQuantityMode::Star => STAR_QUANTITY,
            FormatQuantityMode::Dot => DOT_QUANTITY,
        })
    }
}

impl<'a> From<&'a FormatArgument> for ArgumentSelection<'a> {
    fn from(argument: &'a FormatArgument) -> Self {
        let (kind, key) = match argument {
            FormatArgument::Positional => (POSITIONAL, NO_KEY),
            FormatArgument::Mapping(key) => (MAPPING, key.0.as_str()),
        };
        Self {
            kind: ryo_language::NameText::from(kind),
            key: ryo_language::NameText::from(key),
        }
    }
}

/// A non-flag starts the next part of the conversion specification.
impl From<FormatCharacter> for Option<FormatFlag> {
    fn from(character: FormatCharacter) -> Self {
        match character.0 {
            ' ' => Some(FormatFlag::Space),
            '#' => Some(FormatFlag::Alternate),
            '+' => Some(FormatFlag::Sign),
            '-' => Some(FormatFlag::Left),
            '0' => Some(FormatFlag::Zero),
            _ => None,
        }
    }
}

impl FromIterator<FormatFlag> for FormatFlags {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = FormatFlag>,
    {
        let mut flags = Self::default();
        for flag in iter {
            match flag {
                FormatFlag::Space => flags.space_sign = FormatProperty::Present,
                FormatFlag::Alternate => flags.alternate_form = FormatProperty::Present,
                FormatFlag::Sign => flags.sign = FormatProperty::Present,
                FormatFlag::Left => flags.left_adjust = FormatProperty::Present,
                FormatFlag::Zero => flags.zero_pad = FormatProperty::Present,
            }
        }
        flags
    }
}

/// Unique flag characters in ASCII order, with no allocation or semantic simplification.
impl From<FormatFlags> for FlagSpelling {
    fn from(flags: FormatFlags) -> Self {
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

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct FormatSyntaxService<I, N> {
    /// Worker recorder.
    instruments: I,
    /// Syntax reader selected at composition.
    nodes: N,
}

impl<I: ryo_language::Instruments, N: NodeServicePort> FormatSyntaxService<I, N> {
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(nodes: N, instruments: I) -> Self {
        Self { instruments, nodes }
    }
}

impl<I: ryo_language::Instruments, N: NodeServicePort> super::interface::FormatSyntaxServicePort
    for FormatSyntaxService<I, N>
{
    type Nodes = N;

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
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PercentWriter.parse_rows)
            )));
        let mut whole = read_whole(syntax);
        for PercentOutcome { id, parsed } in outcomes {
            let parsed = parsed.as_ref();
            let summary = Summarized::from((parsed, DynamicInput::from(parsed.is_none())));
            let error = ErrorParts::from(parsed);
            let mut buffer = [0_u8; 4];
            let character = match error.character {
                Some(character) => &*character.0.encode_utf8(&mut buffer),
                None => NO_CHARACTER,
            };
            if matches!(parsed, Some(FormatParseResult::Unavailable)) {
                whole = ryo_language::SyntaxCompleteness::Incomplete;
            }
            rows.write(ryo_language::FormatParseRow {
                id: self.nodes.node_cell(syntax, id),
                dialect: ModelNamesService.fixed_word(
                    words,
                    memo,
                    ryo_language::NameText::from(PERCENT_STRING),
                ),
                representation: ModelNamesService.fixed_word(
                    words,
                    memo,
                    ryo_language::NameText::from(DECODED_PERCENT_STRING),
                ),
                outcome: ModelNamesService.fixed_word(words, memo, summary.outcome),
                error_category: ModelNamesService.fixed_word(words, memo, error.category),
                error_character: self
                    .nodes
                    .word(words, ryo_language::NameText::from(character)),
                error_index: error.index,
                positional_consumption: ryo_language::Integer::from(
                    i64::try_from(summary.summary.positional_consumption.0).unwrap_or(i64::MAX),
                ),
                mapping_present: ryo_language::Flag::from(summary.summary.mapping_present),
                dynamic_width: ryo_language::Flag::from(summary.summary.dynamic_width),
                dynamic_precision: ryo_language::Flag::from(summary.summary.dynamic_precision),
                file: syntax.file,
                span: self.nodes.span_at(syntax, id),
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
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PercentWriter.field_rows)
            )));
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
                let selection = ArgumentSelection::from(&field.argument);
                let conversion = &*field.conversion.0.encode_utf8(&mut buffer);
                rows.write(ryo_language::FormatFieldRow {
                    id: self.nodes.node_cell(syntax, id),
                    ordinal: ryo_language::Integer::from(
                        i64::try_from(field.ordinal.0).unwrap_or(i64::MAX),
                    ),
                    argument_kind: ModelNamesService.fixed_word(words, memo, selection.kind),
                    mapping_key: self.nodes.word(words, selection.key),
                    conversion: self
                        .nodes
                        .word(words, ryo_language::NameText::from(conversion)),
                    width_mode: ModelNamesService.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(field.width),
                    ),
                    precision_mode: ModelNamesService.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(field.precision),
                    ),
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, id),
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
