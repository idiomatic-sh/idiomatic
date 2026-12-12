//! Inject the brace grammar into a language fact reader, independently of lint call policy.
use super::constants::{DYNAMIC, INVALID_TYPE, OTHER_ERROR, PARTIAL_CAUSE, RECOGNIZED};
use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::spec_facts::interface::SpecFacts as _;
use crate::domain::spec_facts::service::SpecFactsService;
use crate::domain::standard_format_spec::interface::StandardFormatSpec as _;
use crate::domain::standard_format_spec::service::StandardFormatSpecService;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::raw_format::types::BraceFieldContext;
use crate::domain::relations::types::PythonFile;
use crate::domain::spec_facts::constants::{BRACE_STRING, FSTRING, NO_TEXT};

use crate::domain::format_syntax::types::FormatCharacter;

use crate::domain::literal_facts::types::StringValue;

use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::standard_format_spec::types::{FormatSpecText, StandardFormatTarget};
use crate::domain::syntax::service::kind_of;
use crate::domain::{
    nodes::types::Node, raw_format::types::BraceFormatResult,
    standard_format_spec::types::StandardSpecOutcome, syntax::types::Kind,
};
use crate::inbound::use_cases::walk::readers::brace_format::composition::{
    BraceFormatReader, parent_ordinal,
};
use crate::outbound::brace_format::interface::BraceFormatPort;

use ruff_python_ast::AnyNodeRef;
use ryo_language::TreeRead as _;

/// Reads the standard format specifications of whole string carriers through an injected brace port.
pub(crate) struct FormatSpecificationReader<'p, B, I> {
    /// File-level interpolation analysis linked to this worker.
    pub(crate) facts: SpecFactsService<'p, I>,
    /// Injected brace-format parser port.
    pub(crate) port: &'p B,
}

/// The label of an outcome, as the relation names it.
fn label(outcome: StandardSpecOutcome) -> ryo_language::NameText<'static> {
    ryo_language::NameText::from(match outcome {
        StandardSpecOutcome::Recognized => RECOGNIZED,
        StandardSpecOutcome::Dynamic => DYNAMIC,
        StandardSpecOutcome::InvalidType(_) => INVALID_TYPE,
        StandardSpecOutcome::OtherError => OTHER_ERROR,
    })
}

/// A conversion as a word of the file; the word of no text for none.
fn conversion_word(
    words: &mut ryo_language::Dictionary,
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

/// The presentation type an invalid specification names, as a word of the file; the word of no text for any other outcome.
fn invalid_type_word(
    words: &mut ryo_language::Dictionary,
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

impl<B, I: ryo_language::Instruments> FormatSpecificationReader<'_, B, I>
where
    B: BraceFormatPort,
{
    /// Writes f-string format specification rows for `file` into `rows`.
    fn fill_fstring_specs(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        target: StandardFormatTarget,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatSpecificationRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let owned = &mut file.buffers.owned;
        self.facts.owned_fields(&syntax, owned);
        for group in owned.chunk_by(|left, right| left.owner == right.owner) {
            for (ordinal, each) in group.iter().enumerate() {
                let Some(AnyNodeRef::InterpolatedElement(interpolation)) =
                    NodeService.node_at(&syntax, each.field)
                else {
                    continue;
                };
                let Some(spec) = &interpolation.format_spec else {
                    continue;
                };
                let Some(origin) = NodeService.id_of(&**spec) else {
                    continue;
                };
                let (value, outcome) = match LiteralFactsService
                    .format_spec_value(AnyNodeRef::from(&**spec), &mut file.buffers.text)
                {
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
                let parent = self.facts.parent_place(&syntax, group, *each);
                rows.write(ryo_language::FormatSpecificationRow {
                    id: NodeService.node_cell(&syntax, each.owner),
                    ordinal: ryo_language::Integer::from(
                        i64::try_from(ordinal).unwrap_or(i64::MAX),
                    ),
                    parent_ordinal: ryo_language::Integer::from(
                        parent.map_or(-1, |place| i64::try_from(place.0).unwrap_or(i64::MAX)),
                    ),
                    origin: NodeService.node_cell(&syntax, origin),
                    source_kind: ModelNamesService.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(FSTRING),
                    ),
                    value,
                    outcome: ModelNamesService.fixed_word(words, memo, label(outcome)),
                    invalid_type: invalid_type_word(words, outcome),
                    selector: ModelNamesService.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(NO_TEXT),
                    ),
                    conversion: conversion_word(
                        words,
                        interpolation.conversion.to_char().map(FormatCharacter),
                    ),
                    file: syntax.file,
                    span: NodeService.span_at(&syntax, origin),
                });
            }
        }
    }

    /// Writes `format-specification` rows for `file` into `rows`.
    pub(crate) fn fill_spec(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatSpecificationRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let target = StandardFormatTarget::from(file.target);
        let whole = ryo_language::SyntaxCompleteness::Complete;
        let brace = BraceFormatReader { port: self.port };
        brace.parsed_strings(&syntax, &mut file.buffers.text, &mut |id, parsed, _unknown| {
            if kind_of((syntax.table).kind_of(id)) != Kind::Node(Node::Constant) {
                return;
            }
            let Some(BraceFormatResult::Parsed(parsed)) = parsed else {
                return;
            };
            for field in &parsed.fields {
                let Some(spec) = &field.format_spec else {
                    continue;
                };
                let nested = parsed.fields.iter().any(|each| {
                    matches!(each.context, BraceFieldContext::FormatSpec { parent_ordinal } if parent_ordinal == field.ordinal)
                });
                let outcome = StandardFormatSpecService.recognize(FormatSpecText(&spec.0), nested.into(), target);
                rows.write(ryo_language::FormatSpecificationRow {
                    id: NodeService.node_cell(&syntax, id),
                    ordinal: ryo_language::Integer::from(i64::try_from(field.ordinal.0).unwrap_or(i64::MAX)),
                    parent_ordinal: parent_ordinal(&field.context),
                    origin: NodeService.node_cell(&syntax, id),
                    source_kind: ModelNamesService.fixed_word(words, memo, ryo_language::NameText::from(BRACE_STRING)),
                    value: NodeService.word(words, ryo_language::NameText::from(spec.0.as_ref())),
                    outcome: ModelNamesService.fixed_word(words, memo, label(outcome)),
                    invalid_type: invalid_type_word(words, outcome),
                    selector: NodeService.word(words, ryo_language::NameText::from(field.selector_text.0.as_ref())),
                    conversion: conversion_word(words, field.conversion),
                    file: syntax.file,
                    span: NodeService.span_at(&syntax, id),
                });
            }
        });
        self.fill_fstring_specs(file, target, words, rows);
        if whole == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(
                ryo_language::ReportText::from(PARTIAL_CAUSE),
                ryo_language::Missing::Any,
            );
        }
    }
}
