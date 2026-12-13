//! Static binding from the Python composition to the independent brace-format parser.
use super::super::BraceRows;
use super::constants::{
    AUTOMATIC, BRACE_MALFORMED, BRACE_PARSED, BRACE_UNAVAILABLE, DECODED_STRING, EMPTY_ATTRIBUTE,
    FORMAT_SPEC, INDEX, INVALID_CHARACTER_AFTER_RIGHT_BRACKET, KEYWORD, LITERAL,
    MISSING_RIGHT_BRACKET, MISSING_START_BRACKET, NO_ERROR, NO_NAME, NO_PARENT,
    PLACEHOLDER_RECURSION_EXCEEDED, UNKNOWN_CONVERSION, UNKNOWN_INPUT, UNMATCHED_BRACKET,
};
use super::types::{FieldCounts, OutcomeLabels};
use crate::domain::literal_facts::interface::LiteralValues;

use crate::domain::model_names::interface::ModelNames;
use crate::domain::node_projection::interface::{NodeRows, NodeWords, SemanticNodes};

use crate::domain::raw_format::constants::BRACE_INCOMPLETE as INCOMPLETE;
use crate::domain::relations::types::PythonFile;

use crate::domain::format_syntax::types::DynamicInput;
use crate::domain::format_syntax::types::FormatInput;
use crate::domain::raw_format::types::{
    BraceFieldContext, BraceFormatError, BraceFormatResult, BraceSelector, SelectorRange,
};

use crate::domain::literal_facts::types::StringValue;
use crate::domain::model::types::TextBuffer;

use crate::domain::node_projection::types::{Numbered, SyntaxFile};
use crate::domain::{nodes::types::Node, syntax::types::Kind};
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;

/// Parse each decoded string using the same grammar as the brace relations.
pub(crate) trait BraceStrings {
    /// Hands `each` every string occurrence of a walked file with its brace-format parse.
    fn parsed_strings<F>(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        joined: &mut TextBuffer,
        each: &mut F,
    ) where
        F: FnMut(ryo_language::Position, Option<&BraceFormatResult>, DynamicInput);
}

/// Fills `brace-format-parse` and `brace-format-field` rows through an injected `BraceFormatOutboundPort`.
pub(crate) struct BraceFormatReader<B, T, R, W> {
    /// Syntax projections for the provider.
    nodes: R,
    /// Fixed relation names.
    names: W,
    /// Selected string decoder.
    literals: std::sync::Arc<T>,
    /// Injected brace-format parser port.
    port: B,
}

/// Converts a selector range to the relation's typed flag.
fn range_flag(range: SelectorRange) -> ryo_language::Flag {
    if bool::from(range) {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    }
}

/// Returns stable outcome and error labels for one source string.
fn outcome(result: Option<&BraceFormatResult>, unknown: DynamicInput) -> OutcomeLabels {
    let labels = |outcome, error| OutcomeLabels {
        outcome: ryo_language::NameText::from(outcome),
        error,
    };
    match result {
        Some(BraceFormatResult::Parsed(_)) => {
            labels(BRACE_PARSED, ryo_language::NameText::from(NO_ERROR))
        }
        Some(BraceFormatResult::Malformed(error)) => labels(BRACE_MALFORMED, error_name(*error)),
        None if unknown == DynamicInput::Observed => {
            labels(UNKNOWN_INPUT, ryo_language::NameText::from(NO_ERROR))
        }
        None => labels(BRACE_UNAVAILABLE, ryo_language::NameText::from(NO_ERROR)),
    }
}

/// Names a malformed brace-format error for relation rows.
fn error_name(error: BraceFormatError) -> ryo_language::NameText<'static> {
    ryo_language::NameText::from(match error {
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
            automatic: ryo_language::Integer::from(0),
            indexed: ryo_language::Integer::from(0),
            keyword: ryo_language::Integer::from(0),
            nested: ryo_language::Integer::from(0),
        };
    };
    FieldCounts {
        automatic: ryo_language::Integer::from(
            i64::try_from(parsed.automatic_count.0).unwrap_or(i64::MAX),
        ),
        indexed: ryo_language::Integer::from(
            i64::try_from(parsed.indexed_count.0).unwrap_or(i64::MAX),
        ),
        keyword: ryo_language::Integer::from(
            i64::try_from(parsed.keyword_count.0).unwrap_or(i64::MAX),
        ),
        nested: ryo_language::Integer::from(
            i64::try_from(parsed.nested_field_count.0).unwrap_or(i64::MAX),
        ),
    }
}

/// Names where a field is written.
fn context_name(context: &BraceFieldContext) -> ryo_language::NameText<'static> {
    ryo_language::NameText::from(match context {
        BraceFieldContext::Literal => LITERAL,
        BraceFieldContext::FormatSpec { .. } => FORMAT_SPEC,
    })
}

/// Returns the ordinal of the field a nested field belongs to, or none.
pub(crate) fn parent_ordinal(context: &BraceFieldContext) -> ryo_language::Integer {
    match context {
        BraceFieldContext::Literal => ryo_language::Integer::from(NO_PARENT),
        BraceFieldContext::FormatSpec { parent_ordinal } => {
            ryo_language::Integer::from(i64::try_from(parent_ordinal.0).unwrap_or(i64::MAX))
        }
    }
}

/// Names the kind of a field's selector.
fn selector_kind(selector: &BraceSelector) -> ryo_language::NameText<'static> {
    ryo_language::NameText::from(match selector {
        BraceSelector::Automatic { .. } => AUTOMATIC,
        BraceSelector::Index { .. } => INDEX,
        BraceSelector::Keyword(_) => KEYWORD,
    })
}

/// Returns the index a selector gives, or zero for a keyword.
fn selector_index(selector: &BraceSelector) -> ryo_language::Integer {
    match selector {
        BraceSelector::Automatic { index, .. } | BraceSelector::Index { index, .. } => {
            ryo_language::Integer::from(i64::try_from(index.0).unwrap_or(0))
        }
        BraceSelector::Keyword(_) => ryo_language::Integer::from(0),
    }
}

/// Returns whether a selector's index overflows the relation's integer.
fn selector_overflow(selector: &BraceSelector) -> ryo_language::Flag {
    match selector {
        BraceSelector::Automatic { overflow, .. } | BraceSelector::Index { overflow, .. } => {
            range_flag(*overflow)
        }
        BraceSelector::Keyword(_) => range_flag(SelectorRange::Representable),
    }
}

/// Returns the name a selector writes, or none.
fn selector_name(selector: &BraceSelector) -> ryo_language::NameText<'_> {
    ryo_language::NameText::from(match selector {
        BraceSelector::Automatic { .. } => NO_NAME,
        BraceSelector::Index { text, .. } => text.0.as_str(),
        BraceSelector::Keyword(name) => name.0.as_str(),
    })
}

impl<B, T: LiteralValues, R: SemanticNodes + NodeWords + NodeRows, W: ModelNames>
    BraceFormatReader<B, T, R, W>
where
    B: BraceFormatOutboundPort,
{
    /// Bind the brace parser to its projections.
    pub(crate) const fn new(nodes: R, names: W, literals: std::sync::Arc<T>, port: B) -> Self {
        Self {
            nodes,
            names,
            literals,
            port,
        }
    }
}
impl<B, T: LiteralValues, R: SemanticNodes + NodeWords + NodeRows, W: ModelNames> BraceStrings
    for BraceFormatReader<B, T, R, W>
where
    B: BraceFormatOutboundPort,
{
    /// Hands `each` every string occurrence of a walked file with its brace-format parse.
    fn parsed_strings<F>(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        joined: &mut TextBuffer,
        each: &mut F,
    ) where
        F: FnMut(ryo_language::Position, Option<&BraceFormatResult>, DynamicInput),
    {
        for kind in [Node::Constant, Node::JoinedStr] {
            for Numbered { id, node } in self.nodes.semantic_nodes_of_kind(file, Kind::Node(kind)) {
                let value = match self.literals.format_spec_value(node, joined) {
                    Some(spec) => Some(spec),
                    None => self.literals.string_value(node, joined),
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
}

impl<B, T: LiteralValues, R: SemanticNodes + NodeWords + NodeRows, W: ModelNames> BraceRows
    for BraceFormatReader<B, T, R, W>
where
    B: BraceFormatOutboundPort,
{
    /// Writes `brace-format-parse` rows for `file` into `rows`.
    fn fill_parse(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::BraceFormatParseRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let whole = ryo_language::SyntaxCompleteness::Complete;
        self.parsed_strings(
            &syntax,
            &mut file.buffers.text,
            &mut |id, parsed, unknown| {
                let labels = outcome(parsed, unknown);
                let found = counts(parsed);
                rows.write(ryo_language::BraceFormatParseRow {
                    id: self.nodes.node_cell(&syntax, id),
                    representation: self.names.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(DECODED_STRING),
                    ),
                    outcome: self.names.fixed_word(words, memo, labels.outcome),
                    error_category: self.names.fixed_word(words, memo, labels.error),
                    automatic_count: found.automatic,
                    indexed_count: found.indexed,
                    keyword_count: found.keyword,
                    nested_field_count: found.nested,
                    file: syntax.file,
                    span: self.nodes.span_at(&syntax, id),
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

    /// Writes `brace-format-field` rows for `file` into `rows`.
    fn fill_field(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::BraceFormatFieldRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let whole = ryo_language::SyntaxCompleteness::Complete;
        self.parsed_strings(
            &syntax,
            &mut file.buffers.text,
            &mut |id, parsed, _unknown| {
                let Some(BraceFormatResult::Parsed(parsed)) = parsed else {
                    return;
                };
                for field in &parsed.fields {
                    rows.write(ryo_language::BraceFormatFieldRow {
                        id: self.nodes.node_cell(&syntax, id),
                        ordinal: ryo_language::Integer::from(
                            i64::try_from(field.ordinal.0).unwrap_or(i64::MAX),
                        ),
                        context: self
                            .names
                            .fixed_word(words, memo, context_name(&field.context)),
                        parent_ordinal: parent_ordinal(&field.context),
                        selector_kind: self.names.fixed_word(
                            words,
                            memo,
                            selector_kind(&field.selector),
                        ),
                        selector_index: selector_index(&field.selector),
                        index_overflow: selector_overflow(&field.selector),
                        selector_name: self.nodes.word(words, selector_name(&field.selector)),
                        file: syntax.file,
                        span: self.nodes.span_at(&syntax, id),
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
