//! Static binding from the Python composition to the independent brace-format parser.
use super::constants::{
    AUTOMATIC, BRACE_MALFORMED, BRACE_PARSED, BRACE_UNAVAILABLE, DECODED_STRING, EMPTY_ATTRIBUTE,
    FORMAT_SPEC, INDEX, INVALID_CHARACTER_AFTER_RIGHT_BRACKET, KEYWORD, LITERAL,
    MISSING_RIGHT_BRACKET, MISSING_START_BRACKET, NO_ERROR, NO_NAME, NO_PARENT,
    PLACEHOLDER_RECURSION_EXCEEDED, UNKNOWN_CONVERSION, UNKNOWN_INPUT, UNMATCHED_BRACKET,
};
use super::types::{FieldCounts, OutcomeLabels};
use crate::domain::format_syntax::types::{DynamicInput, FormatInput};
use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::literal_facts::types::StringValue;
use crate::domain::model::types::TextBuffer;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::interface::BuildModel;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::constants::BRACE_INCOMPLETE as INCOMPLETE;
use crate::domain::raw_format::types::{
    BraceFieldContext, BraceFormatError, BraceFormatResult, BraceSelector, SelectorRange,
};
use crate::domain::relations::types::PythonFile;
use crate::domain::syntax::types::Kind;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use ryo_language::{
    BraceFormatFieldRow, BraceFormatParseRow, Dictionary, Flag, Integer, Missing, NameText,
    Position, ReportText, Rows, SyntaxCompleteness,
};

/// Fills `brace-format-parse` and `brace-format-field` rows through an injected `BraceFormatOutboundPort`.
pub(crate) struct BraceFormatReader<'p, B, G, Voc> {
    /// Selected syntax reader.
    pub(crate) nodes: &'p G,
    /// Worker name encoder.
    pub(crate) spelling: &'p Voc,

    /// Injected brace-format parser port.
    pub(crate) port: &'p B,
}

/// Converts a selector range to the relation's typed flag.
fn range_flag(range: SelectorRange) -> Flag {
    if bool::from(range) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns stable outcome and error labels for one source string.
fn outcome(result: Option<&BraceFormatResult>, unknown: DynamicInput) -> OutcomeLabels {
    let labels = |outcome, error| OutcomeLabels {
        outcome: NameText::from(outcome),
        error,
    };
    match result {
        Some(BraceFormatResult::Parsed(_)) => labels(BRACE_PARSED, NameText::from(NO_ERROR)),
        Some(BraceFormatResult::Malformed(error)) => labels(BRACE_MALFORMED, error_name(*error)),
        None if unknown == DynamicInput::Observed => {
            labels(UNKNOWN_INPUT, NameText::from(NO_ERROR))
        }
        None => labels(BRACE_UNAVAILABLE, NameText::from(NO_ERROR)),
    }
}

/// Names a malformed brace-format error for relation rows.
fn error_name(error: BraceFormatError) -> NameText<'static> {
    NameText::from(match error {
        BraceFormatError::UnmatchedBracket => UNMATCHED_BRACKET,
        BraceFormatError::MissingStartBracket => MISSING_START_BRACKET,
        BraceFormatError::PlaceholderRecursionExceeded => PLACEHOLDER_RECURSION_EXCEEDED,
        BraceFormatError::UnknownConversion => UNKNOWN_CONVERSION,
        BraceFormatError::EmptyAttribute => EMPTY_ATTRIBUTE,
        BraceFormatError::MissingRightBracket => MISSING_RIGHT_BRACKET,
        BraceFormatError::InvalidCharacterAfterRightBracket => {
            INVALID_CHARACTER_AFTER_RIGHT_BRACKET
        }
    })
}

/// Returns automatic, indexed, keyword and nested-field counts.
fn counts(result: Option<&BraceFormatResult>) -> FieldCounts {
    let Some(BraceFormatResult::Parsed(parsed)) = result else {
        return FieldCounts {
            automatic: Integer::from(0),
            indexed: Integer::from(0),
            keyword: Integer::from(0),
            nested: Integer::from(0),
        };
    };
    FieldCounts {
        automatic: Integer::from(i64::try_from(parsed.automatic_count.0).unwrap_or(i64::MAX)),
        indexed: Integer::from(i64::try_from(parsed.indexed_count.0).unwrap_or(i64::MAX)),
        keyword: Integer::from(i64::try_from(parsed.keyword_count.0).unwrap_or(i64::MAX)),
        nested: Integer::from(i64::try_from(parsed.nested_field_count.0).unwrap_or(i64::MAX)),
    }
}

/// Names where a field is written.
fn context_name(context: &BraceFieldContext) -> NameText<'static> {
    NameText::from(match context {
        BraceFieldContext::Literal => LITERAL,
        BraceFieldContext::FormatSpec { .. } => FORMAT_SPEC,
    })
}

/// Returns the ordinal of the field a nested field belongs to, or none.
pub(crate) fn parent_ordinal(context: &BraceFieldContext) -> Integer {
    match context {
        BraceFieldContext::Literal => Integer::from(NO_PARENT),
        BraceFieldContext::FormatSpec { parent_ordinal } => {
            Integer::from(i64::try_from(parent_ordinal.0).unwrap_or(i64::MAX))
        }
    }
}

/// Names the kind of a field's selector.
fn selector_kind(selector: &BraceSelector) -> NameText<'static> {
    NameText::from(match selector {
        BraceSelector::Automatic { .. } => AUTOMATIC,
        BraceSelector::Index { .. } => INDEX,
        BraceSelector::Keyword(_) => KEYWORD,
    })
}

/// Returns the index a selector gives, or zero for a keyword.
fn selector_index(selector: &BraceSelector) -> Integer {
    match selector {
        BraceSelector::Automatic { index, .. } | BraceSelector::Index { index, .. } => {
            Integer::from(i64::try_from(index.0).unwrap_or(0))
        }
        BraceSelector::Keyword(_) => Integer::from(0),
    }
}

/// Returns whether a selector's index overflows the relation's integer.
fn selector_overflow(selector: &BraceSelector) -> Flag {
    match selector {
        BraceSelector::Automatic { overflow, .. } | BraceSelector::Index { overflow, .. } => {
            range_flag(*overflow)
        }
        BraceSelector::Keyword(_) => range_flag(SelectorRange::Representable),
    }
}

/// Returns the name a selector writes, or none.
fn selector_name(selector: &BraceSelector) -> NameText<'_> {
    NameText::from(match selector {
        BraceSelector::Automatic { .. } => NO_NAME,
        BraceSelector::Index { text, .. } => text.0.as_str(),
        BraceSelector::Keyword(name) => name.0.as_str(),
    })
}

impl<Voc: NameBatchServicePort, B, G: NodeServicePort> BraceFormatReader<'_, B, G, Voc>
where
    B: BraceFormatOutboundPort,
{
    /// Hands `each` every string occurrence of a walked file with its brace-format parse.
    pub(crate) fn parsed_strings<F>(
        &self,
        file: &SyntaxFile<'_>,
        joined: &mut TextBuffer,
        each: &mut F,
    ) where
        F: FnMut(Position, Option<&BraceFormatResult>, DynamicInput),
    {
        for kind in [Node::Constant, Node::JoinedStr] {
            for Numbered { id, node } in self.nodes.semantic_nodes_of_kind(file, Kind::Node(kind)) {
                let value = match LiteralFactsService.format_spec_value(node, joined) {
                    Some(spec) => Some(spec),
                    None => LiteralFactsService.string_value(node, joined),
                };
                match value {
                    Some(StringValue::Known(text)) => {
                        let parsed = self.port.parse(FormatInput(<&str>::from(text)));
                        each(id, Some(&parsed), DynamicInput::NotObserved);
                    }
                    Some(StringValue::Interpolated) => each(id, None, DynamicInput::Observed),
                    None => {}
                }
            }
        }
    }

    /// Writes `brace-format-parse` rows for `file` into `rows`.
    pub(crate) fn fill_parse(
        &self,
        file: &mut PythonFile<'_, impl BuildModel>,
        words: &mut Dictionary,
        rows: &mut impl Rows<BraceFormatParseRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let whole = SyntaxCompleteness::Complete;
        self.parsed_strings(
            &syntax,
            &mut file.buffers.text,
            &mut |id, parsed, unknown| {
                let labels = outcome(parsed, unknown);
                let found = counts(parsed);
                rows.write(BraceFormatParseRow {
                    id: self.nodes.node_cell(&syntax, id),
                    representation: self.spelling.fixed_word(
                        words,
                        memo,
                        NameText::from(DECODED_STRING),
                    ),
                    outcome: self.spelling.fixed_word(words, memo, labels.outcome),
                    error_category: self.spelling.fixed_word(words, memo, labels.error),
                    automatic_count: found.automatic,
                    indexed_count: found.indexed,
                    keyword_count: found.keyword,
                    nested_field_count: found.nested,
                    file: syntax.file,
                    span: self.nodes.span_at(&syntax, id),
                });
            },
        );
        if whole == SyntaxCompleteness::Incomplete {
            rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
    }

    /// Writes `brace-format-field` rows for `file` into `rows`.
    pub(crate) fn fill_field(
        &self,
        file: &mut PythonFile<'_, impl BuildModel>,
        words: &mut Dictionary,
        rows: &mut impl Rows<BraceFormatFieldRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let whole = SyntaxCompleteness::Complete;
        self.parsed_strings(
            &syntax,
            &mut file.buffers.text,
            &mut |id, parsed, _unknown| {
                let Some(BraceFormatResult::Parsed(parsed)) = parsed else {
                    return;
                };
                for field in &parsed.fields {
                    rows.write(BraceFormatFieldRow {
                        id: self.nodes.node_cell(&syntax, id),
                        ordinal: Integer::from(i64::try_from(field.ordinal.0).unwrap_or(i64::MAX)),
                        context: self.spelling.fixed_word(
                            words,
                            memo,
                            context_name(&field.context),
                        ),
                        parent_ordinal: parent_ordinal(&field.context),
                        selector_kind: self.spelling.fixed_word(
                            words,
                            memo,
                            selector_kind(&field.selector),
                        ),
                        selector_index: selector_index(&field.selector),
                        index_overflow: selector_overflow(&field.selector),
                        selector_name: self.spelling.word(words, selector_name(&field.selector)),
                        file: syntax.file,
                        span: self.nodes.span_at(&syntax, id),
                    });
                }
            },
        );
        if whole == SyntaxCompleteness::Incomplete {
            rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
    }
}
