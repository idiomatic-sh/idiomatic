//! Batch reader bound to a syntax implementation and a recorder.
use super::{
    interface::Parse,
    types::{
        ParsedModules, RuleProgram, RuleText, RyoqlPoint, SharedProgram, UnreadFragment,
        UnreadQuery,
    },
};
use crate::program::service::indexed;
use crate::program::types::{FragmentProgram, WrittenProgram};
use crate::query_tokens::types::{QuerySourceId, QueryView};
use crate::syntax::interface::Syntax;
use crate::syntax::service::{query_text_text, sources};
use crate::syntax::types::QueryModuleCatalog;
use instrumentation::{Instruments, MeasurementCount, PointName, point_literal};
use std::collections::BTreeMap;

impl From<RyoqlPoint> for PointName {
    fn from(point: RyoqlPoint) -> Self {
        match point {
            RyoqlPoint::ParseModules => point_literal(super::constants::PARSE_MODULES_NAME),
            RyoqlPoint::ParseRules => point_literal(super::constants::PARSE_RULES_NAME),
            RyoqlPoint::SyntaxRead => point_literal(super::constants::SYNTAX_READ_NAME),
            RyoqlPoint::SyntaxFragment => point_literal(super::constants::SYNTAX_FRAGMENT_NAME),
            RyoqlPoint::SyntaxBundle => point_literal(super::constants::SYNTAX_BUNDLE_NAME),
            RyoqlPoint::SyntaxRoot => point_literal(super::constants::SYNTAX_ROOT_NAME),
            RyoqlPoint::Check => point_literal(super::constants::CHECK_NAME),
            RyoqlPoint::CheckParsed => point_literal(super::constants::CHECK_PARSED_NAME),
            RyoqlPoint::CheckLink => point_literal(super::constants::CHECK_LINK_NAME),
            RyoqlPoint::CheckInputs => point_literal(super::constants::CHECK_INPUTS_NAME),
            RyoqlPoint::CheckValidate => point_literal(super::constants::CHECK_VALIDATE_NAME),
            RyoqlPoint::Locate => point_literal(super::constants::CHECK_LOCATE_NAME),
            RyoqlPoint::CheckSummary => point_literal(super::constants::CHECK_SUMMARY_NAME),
        }
    }
}
/// Parser and recorder selected by the edge.
#[derive(Debug)]
pub struct ParseService<S, I> {
    /// Reader supplied at composition.
    syntax: S,
    /// Recorder supplied when constructing this service.
    instruments: I,
}
impl<S: Syntax, I: Instruments> ParseService<S, I> {
    /// Bind the services used for the full admission batch.
    #[must_use = "use the constructed parser to read this batch"]
    pub const fn new(syntax: S, instruments: I) -> Self {
        Self {
            syntax,
            instruments,
        }
    }
}
/// Borrow the modules by their original source id.
#[must_use = "use the returned source information in the calling operation"]
pub fn fragments(parsed: &ParsedModules) -> &BTreeMap<QuerySourceId, FragmentProgram> {
    &parsed.as_ref().0
}
/// Borrow one shared parsed root.
#[must_use = "use the returned source information in the calling operation"]
pub fn program(parsed: &SharedProgram) -> &WrittenProgram {
    &parsed.as_ref().0
}
/// Borrow the original refusal message.
#[must_use = "use the returned source information in the calling operation"]
pub fn text(unread: &UnreadQuery) -> QueryView<'_> {
    UnreadReason::from(unread).0.into()
}
/// Count supplied roots or modules and their successfully parsed outputs.
fn counts(
    input: instrumentation::CountAmount,
    output: instrumentation::CountAmount,
) -> [MeasurementCount; 2] {
    [
        MeasurementCount {
            name: super::constants::ROWS_IN_COUNT,
            value: input,
        },
        MeasurementCount {
            name: super::constants::ROWS_OUT_COUNT,
            value: output,
        },
    ]
}
impl<S: Syntax, I: Instruments> Parse for ParseService<S, I> {
    fn modules(&self, catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment> {
        let point = PointName::from(RyoqlPoint::ParseModules);
        let start = self.instruments.enter(point);
        let result = sources(catalog)
            .map(|source| {
                self.syntax
                    .read_fragment(source.id, source.text)
                    .map(|fragment| (source.id.clone(), fragment))
                    .map_err(|error| UnreadFragment {
                        id: source.id.clone(),
                        error,
                    })
            })
            .collect::<Result<BTreeMap<_, _>, _>>();
        self.instruments.outcome(
            point,
            if result.is_ok() {
                super::constants::PARSED_OUTCOME
            } else {
                super::constants::UNREAD_OUTCOME
            },
        );
        self.instruments.leave(
            start,
            &counts(
                u64::try_from(indexed(catalog).len())
                    .unwrap_or(u64::MAX)
                    .into(),
                u64::try_from(result.as_ref().map_or(0, BTreeMap::len))
                    .unwrap_or(u64::MAX)
                    .into(),
            ),
        );
        result.map(Into::into)
    }
    fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram> {
        let point = PointName::from(RyoqlPoint::ParseRules);
        let start = self.instruments.enter(point);
        let mut parsed = 0_u64;
        let mut results = Vec::with_capacity(rules.len());
        for &rule in rules {
            let result = match rule {
                RuleText::Missing => Err(super::errors::MissingRule.to_string()),
                RuleText::Written(text) => self
                    .syntax
                    .read(query_text_text(text))
                    .map_err(|error| error.to_string()),
            };
            let outcome = match result {
                Ok(program) => {
                    parsed += 1;
                    self.instruments
                        .outcome(point, super::constants::PARSED_OUTCOME);
                    RuleProgram::Parsed(program.into())
                }
                Err(message) => {
                    self.instruments
                        .outcome(point, super::constants::UNREAD_OUTCOME);
                    RuleProgram::Unread(message.into())
                }
            };
            results.push(outcome);
        }
        self.instruments.leave(
            start,
            &counts(
                u64::try_from(rules.len()).unwrap_or(u64::MAX).into(),
                parsed.into(),
            ),
        );
        results
    }
}

impl From<BTreeMap<QuerySourceId, FragmentProgram>> for ParsedModules {
    fn from(value: BTreeMap<QuerySourceId, FragmentProgram>) -> Self {
        ModulePrograms(std::sync::Arc::new(value)).into()
    }
}
impl From<WrittenProgram> for SharedProgram {
    fn from(value: WrittenProgram) -> Self {
        RootProgram(std::sync::Arc::new(value)).into()
    }
}
impl std::fmt::Display for UnreadFragment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "module {}: {}", self.id, self.error)
    }
}
use super::types::{ModulePrograms, RootProgram, UnreadReason};
