//! Static binding from the Python composition to the independent brace-format parser.
use super::constants::{
    AUTOMATIC, BRACE_MALFORMED, BRACE_PARSED, BRACE_UNAVAILABLE, DECODED_STRING, EMPTY_ATTRIBUTE,
    FORMAT_SPEC, INDEX, INVALID_CHARACTER_AFTER_RIGHT_BRACKET, KEYWORD, LITERAL,
    MISSING_RIGHT_BRACKET, MISSING_START_BRACKET, NO_ERROR, NO_NAME, NO_PARENT,
    PLACEHOLDER_RECURSION_EXCEEDED, UNKNOWN_CONVERSION, UNKNOWN_INPUT, UNMATCHED_BRACKET,
};
use super::types::{BraceOutcome, FieldCounts, OutcomeLabels};
use crate::domain::format_syntax::types::{DynamicInput, FormatInput};
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::literal_facts::types::StringValue;
use crate::domain::model::types::TextBuffer;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::inbound::use_cases::walk::readers::ProjectionReader;

use crate::domain::literal_facts::types::StringValueMatch;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::constants::BRACE_INCOMPLETE as INCOMPLETE;
use crate::domain::raw_format::types::{
    BraceFieldContext, BraceFormatError, BraceFormatResult, BraceSelector, SelectorRange,
};
use crate::domain::syntax::types::Kind;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use ryo_language::BraceFormatFieldRow;
use ryo_language::BraceFormatParseRow;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Integer;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::author::types::SyntaxCompleteness;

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
        automatic: Integer::from(ryo_language::Count::from(parsed.automatic_count.0).integer()),
        indexed: Integer::from(ryo_language::Count::from(parsed.indexed_count.0).integer()),
        keyword: Integer::from(ryo_language::Count::from(parsed.keyword_count.0).integer()),
        nested: Integer::from(ryo_language::Count::from(parsed.nested_field_count.0).integer()),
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
            Integer::from(ryo_language::Count::from(parent_ordinal.0).integer())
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

/// Only representable selectors supply an index. The overflow flag and
/// original spelling identify an oversized explicit selector.
fn selector_index(selector: &BraceSelector) -> Integer {
    match selector {
        BraceSelector::Automatic {
            index,
            overflow: SelectorRange::Representable,
        }
        | BraceSelector::Index {
            index,
            overflow: SelectorRange::Representable,
            ..
        } => Integer::from(ryo_language::Count::from(index.0).integer()),
        BraceSelector::Keyword(_)
        | BraceSelector::Automatic {
            overflow: SelectorRange::Overflow,
            ..
        }
        | BraceSelector::Index {
            overflow: SelectorRange::Overflow,
            ..
        } => Integer::from(0),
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

impl<'p, Voc: NameBatchServicePort, B, G: NodeServicePort, Lit: LiteralFactsServicePort, Extra, Out>
    ProjectionReader<'_, (&'p B, &'p G, &'p Voc, &'p Lit, Extra), Out>
where
    B: BraceFormatOutboundPort,
{
    /// Streams parsed brace-format outcomes across `kinds` without borrowing `self.rows`.
    pub(crate) fn parsed_strings<'s>(
        &self,
        syntax: SyntaxFile<'s>,
        joined: &'s mut TextBuffer,
        kinds: &'static [Node],
    ) -> impl Iterator<Item = BraceOutcome> + use<'p, 's, Voc, B, G, Lit, Extra, Out> {
        let (port, nodes, _, literals, _) = &self.ports;
        let (port, nodes, literals) = (*port, *nodes, *literals);
        let mut candidates = kinds
            .iter()
            .copied()
            .flat_map(move |kind| nodes.semantic_nodes_of_kind(&syntax, Kind::Node(kind)));
        std::iter::from_fn(move || {
            for Numbered { id, node } in candidates.by_ref() {
                let value = match literals.format_spec_value(node, joined) {
                    StringValueMatch::Value(spec) => spec,
                    StringValueMatch::NotString => match literals.string_value(node, joined) {
                        StringValueMatch::Value(text) => text,
                        StringValueMatch::NotString => {
                            continue;
                        }
                    },
                };
                return Some(match value {
                    StringValue::Known(text) => BraceOutcome {
                        id,
                        parsed: Some(port.parse(FormatInput(<&str>::from(text)))),
                        unknown: DynamicInput::NotObserved,
                    },
                    StringValue::Interpolated => BraceOutcome {
                        id,
                        parsed: None,
                        unknown: DynamicInput::Observed,
                    },
                });
            }
            None
        })
    }

    /// Writes `brace-format-parse` rows for `file` into `rows`.
    pub(crate) fn fill_brace_parse(&mut self, file: &mut PythonFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<BraceFormatParseRow>,
    {
        let (_, nodes, spelling, _, _) = &self.ports;
        let (nodes, spelling) = (*nodes, *spelling);
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let whole = SyntaxCompleteness::Complete;
        let outcomes = self.parsed_strings(
            syntax,
            &mut file.buffers.text,
            &[Node::Constant, Node::JoinedStr],
        );
        let rows = &mut *self.rows;
        for BraceOutcome {
            id,
            parsed,
            unknown,
        } in outcomes
        {
            let parsed = parsed.as_ref();
            let labels = outcome(parsed, unknown);
            let found = counts(parsed);
            rows.write(BraceFormatParseRow {
                id: nodes.node_cell(&syntax, id),
                representation: spelling.fixed_word(words, memo, NameText::from(DECODED_STRING)),
                outcome: spelling.fixed_word(words, memo, labels.outcome),
                error_category: spelling.fixed_word(words, memo, labels.error),
                automatic_count: found.automatic,
                indexed_count: found.indexed,
                keyword_count: found.keyword,
                nested_field_count: found.nested,
                file: syntax.file,
                span: nodes.span_at(&syntax, id),
            });
        }
        if whole == SyntaxCompleteness::Incomplete {
            rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
    }

    /// Writes `brace-format-field` rows for `file` into `rows`.
    pub(crate) fn fill_brace_field(&mut self, file: &mut PythonFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<BraceFormatFieldRow>,
    {
        let (_, nodes, spelling, _, _) = &self.ports;
        let (nodes, spelling) = (*nodes, *spelling);
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let whole = SyntaxCompleteness::Complete;
        let outcomes = self.parsed_strings(
            syntax,
            &mut file.buffers.text,
            &[Node::Constant, Node::JoinedStr],
        );
        let rows = &mut *self.rows;
        for BraceOutcome { id, parsed, .. } in outcomes {
            let Some(BraceFormatResult::Parsed(parsed)) = parsed else {
                continue;
            };
            for field in &parsed.fields {
                rows.write(BraceFormatFieldRow {
                    id: nodes.node_cell(&syntax, id),
                    ordinal: Integer::from(ryo_language::Count::from(field.ordinal.0).integer()),
                    context: spelling.fixed_word(words, memo, context_name(&field.context)),
                    parent_ordinal: parent_ordinal(&field.context),
                    selector_kind: spelling.fixed_word(words, memo, selector_kind(&field.selector)),
                    selector_index: selector_index(&field.selector),
                    index_overflow: selector_overflow(&field.selector),
                    selector_name: spelling.word(words, selector_name(&field.selector)),
                    file: syntax.file,
                    span: nodes.span_at(&syntax, id),
                });
            }
        }
        if whole == SyntaxCompleteness::Incomplete {
            rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
    }
}
