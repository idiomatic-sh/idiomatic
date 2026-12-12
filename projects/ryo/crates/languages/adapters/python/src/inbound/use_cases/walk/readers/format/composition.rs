//! Static binding from the Python composition to its percent-format grammar adapter.

use super::constants::{
    DECODED_PERCENT_STRING, DOT_QUANTITY, FIXED_QUANTITY, INCOMPLETE_FORMAT, MAPPING, NO_CHARACTER,
    NO_ERROR_CATEGORY, NO_KEY, NO_QUANTITY, PERCENT_MALFORMED, PERCENT_PARSED, PERCENT_STRING,
    PERCENT_UNAVAILABLE, PERCENT_UNKNOWN_INPUT, POSITIONAL, STAR_QUANTITY,
    UNMATCHED_KEY_PARENTHESES, UNSUPPORTED_FORMAT_CHARACTER, WIDTH_OR_PRECISION_TOO_LARGE,
};
use super::types::{ErrorParts, Summarized};
use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use crate::domain::format_syntax::constants::INCOMPLETE;
use crate::domain::model_view::types::PythonFile;

use crate::domain::format_syntax::types::{
    DynamicInput, FormatArgument, FormatErrorKind, FormatParseResult, FormatProperty,
    FormatQuantityMode, FormatSummary,
};
use crate::domain::format_syntax::types::{FormatDialect, FormatInput};

use crate::domain::literal_facts::types::StringValue;
use crate::domain::model::types::TextBuffer;

use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::{nodes::types::Node, syntax::types::Kind};
use crate::outbound::format_syntax::interface::FormatSyntaxPort;

/// Fills `format-parse` and `format-field` rows through an injected `FormatSyntaxPort`.
pub(crate) struct FormatReader<'p, F> {
    /// Injected percent-format parser port.
    pub(crate) port: &'p F,
}

/// Returns the parse summary and its stable outcome label.
pub(crate) fn summary_of(result: Option<&FormatParseResult>, unknown: DynamicInput) -> Summarized {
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

/// Returns the error category, character and scalar index, or empty defaults.
pub(crate) fn error_parts(result: Option<&FormatParseResult>) -> ErrorParts {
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

/// Converts a format property to the relation's typed flag.
pub(crate) fn property_flag(property: FormatProperty) -> ryo_language::Flag {
    if bool::from(property) {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    }
}

/// Names how a field obtains its width or precision.
pub(crate) fn quantity_mode(value: FormatQuantityMode) -> ryo_language::NameText<'static> {
    ryo_language::NameText::from(match value {
        FormatQuantityMode::None => NO_QUANTITY,
        FormatQuantityMode::Fixed => FIXED_QUANTITY,
        FormatQuantityMode::Star => STAR_QUANTITY,
        FormatQuantityMode::Dot => DOT_QUANTITY,
    })
}

/// Names how a field selects its argument.
pub(crate) fn argument_kind(argument: &FormatArgument) -> ryo_language::NameText<'static> {
    ryo_language::NameText::from(match argument {
        FormatArgument::Positional => POSITIONAL,
        FormatArgument::Mapping(_) => MAPPING,
    })
}

/// Returns the mapping key a field selects, or none.
pub(crate) fn mapping_key(argument: &FormatArgument) -> ryo_language::NameText<'_> {
    ryo_language::NameText::from(match argument {
        FormatArgument::Positional => NO_KEY,
        FormatArgument::Mapping(key) => key.0.as_str(),
    })
}

/// Whether the file was read whole: a percent-format reading of a file the parser or the lexer refused a part of is partial.
fn read_whole(file: &SyntaxFile<'_>) -> ryo_language::SyntaxCompleteness {
    if file.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
        ryo_language::SyntaxCompleteness::Incomplete
    } else {
        file.completeness.lexical
    }
}

impl<P> FormatReader<'_, P>
where
    P: FormatSyntaxPort,
{
    /// Hands `each` every string occurrence of a walked file with its percent-format parse.
    fn parsed_strings<F>(&self, file: &SyntaxFile<'_>, joined: &mut TextBuffer, each: &mut F)
    where
        F: FnMut(ryo_language::Position, Option<&FormatParseResult>, DynamicInput),
    {
        for kind in [Node::Constant, Node::JoinedStr] {
            for Numbered { id, node } in NodeService.semantic_nodes_of_kind(file, Kind::Node(kind))
            {
                match LiteralFactsService.string_value(node, joined) {
                    Some(StringValue::Known(text)) => {
                        let parsed = self.port.parse(
                            FormatInput(<&str>::from(text)),
                            FormatDialect::PercentString,
                        );
                        each(id, Some(&parsed), DynamicInput::NotObserved);
                    }
                    Some(StringValue::Interpolated) => each(id, None, DynamicInput::Observed),
                    None => {}
                }
            }
        }
    }

    /// Writes `format-parse` rows for `file` into `rows`.
    pub(crate) fn fill_parse(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatParseRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let mut whole = read_whole(&syntax);
        self.parsed_strings(
            &syntax,
            &mut file.buffers.text,
            &mut |id, parsed, unknown| {
                let summary = summary_of(parsed, unknown);
                let error = error_parts(parsed);
                let mut buffer = [0_u8; 4];
                let character = match error.character {
                    Some(character) => &*character.0.encode_utf8(&mut buffer),
                    None => NO_CHARACTER,
                };
                if matches!(parsed, Some(FormatParseResult::Unavailable)) {
                    whole = ryo_language::SyntaxCompleteness::Incomplete;
                }
                rows.write(ryo_language::FormatParseRow {
                    id: NodeService.node_cell(&syntax, id),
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
                    error_character: NodeService
                        .word(words, ryo_language::NameText::from(character)),
                    error_index: error.index,
                    positional_consumption: ryo_language::Integer::from(
                        i64::try_from(summary.summary.positional_consumption.0).unwrap_or(i64::MAX),
                    ),
                    mapping_present: property_flag(summary.summary.mapping_present),
                    dynamic_width: property_flag(summary.summary.dynamic_width),
                    dynamic_precision: property_flag(summary.summary.dynamic_precision),
                    file: syntax.file,
                    span: NodeService.span_at(&syntax, id),
                });
            },
        );
        if whole == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(
                ryo_language::ReportText::from(INCOMPLETE),
                ryo_language::Missing::Any,
            );
        }
    }

    /// Writes `format-field` rows for `file` into `rows`.
    pub(crate) fn fill_field(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatFieldRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let mut whole = read_whole(&syntax);
        self.parsed_strings(
            &syntax,
            &mut file.buffers.text,
            &mut |id, parsed, _unknown| {
                if matches!(parsed, Some(FormatParseResult::Unavailable)) {
                    whole = ryo_language::SyntaxCompleteness::Incomplete;
                }
                let Some(FormatParseResult::Parsed(parsed)) = parsed else {
                    return;
                };
                for field in &parsed.fields {
                    let mut buffer = [0_u8; 4];
                    let conversion = &*field.conversion.0.encode_utf8(&mut buffer);
                    rows.write(ryo_language::FormatFieldRow {
                        id: NodeService.node_cell(&syntax, id),
                        ordinal: ryo_language::Integer::from(
                            i64::try_from(field.ordinal.0).unwrap_or(i64::MAX),
                        ),
                        argument_kind: ModelNamesService.fixed_word(
                            words,
                            memo,
                            argument_kind(&field.argument),
                        ),
                        mapping_key: NodeService.word(words, mapping_key(&field.argument)),
                        conversion: NodeService
                            .word(words, ryo_language::NameText::from(conversion)),
                        width_mode: ModelNamesService.fixed_word(
                            words,
                            memo,
                            quantity_mode(field.width),
                        ),
                        precision_mode: ModelNamesService.fixed_word(
                            words,
                            memo,
                            quantity_mode(field.precision),
                        ),
                        file: syntax.file,
                        span: NodeService.span_at(&syntax, id),
                    });
                }
            },
        );
        if whole == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(
                ryo_language::ReportText::from(INCOMPLETE),
                ryo_language::Missing::Any,
            );
        }
    }
}
