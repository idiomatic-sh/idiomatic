//! Batch reader bound to a syntax implementation and a recorder.
use super::{
    interface::Parse,
    types::{
        ParsedModules, RuleProgram, RuleText, RyoqlCount, RyoqlOutcome, RyoqlPoint, SharedProgram,
        UnreadFragment, UnreadQuery,
    },
};
use crate::program::service::indexed;
use crate::program::types::{FragmentProgram, WrittenProgram};
use crate::query_tokens::types::{QuerySourceId, QueryView};
use crate::ryo_ql_syntax::interface::Syntax;
use crate::ryo_ql_syntax::service::{query_text_text, sources};
use crate::ryo_ql_syntax::types::QueryModuleCatalog;
use instrumentation::{
    CountName, Instruments, MeasurementCount, OutcomeName, PointName, count_literal,
    outcome_literal, point_literal,
};
use std::collections::BTreeMap;

impl From<RyoqlPoint> for PointName {
    fn from(point: RyoqlPoint) -> Self {
        match point {
            RyoqlPoint::ParseModules => {
                const { point_literal(super::constants::PARSE_MODULES_NAME) }
            }
            RyoqlPoint::ParseRules => const { point_literal(super::constants::PARSE_RULES_NAME) },
            RyoqlPoint::SyntaxRead => const { point_literal(super::constants::SYNTAX_READ_NAME) },
            RyoqlPoint::SyntaxFragment => {
                const { point_literal(super::constants::SYNTAX_FRAGMENT_NAME) }
            }
            RyoqlPoint::SyntaxBundle => {
                const { point_literal(super::constants::SYNTAX_BUNDLE_NAME) }
            }
            RyoqlPoint::SyntaxRoot => const { point_literal(super::constants::SYNTAX_ROOT_NAME) },
            RyoqlPoint::Check => const { point_literal(super::constants::CHECK_NAME) },
            RyoqlPoint::CheckParsed => const { point_literal(super::constants::CHECK_PARSED_NAME) },
            RyoqlPoint::CheckLink => const { point_literal(super::constants::CHECK_LINK_NAME) },
            RyoqlPoint::CheckInputs => const { point_literal(super::constants::CHECK_INPUTS_NAME) },
            RyoqlPoint::CheckValidate => {
                const { point_literal(super::constants::CHECK_VALIDATE_NAME) }
            }
            RyoqlPoint::Locate => const { point_literal(super::constants::CHECK_LOCATE_NAME) },
            RyoqlPoint::CheckSummary => {
                const { point_literal(super::constants::CHECK_SUMMARY_NAME) }
            }
        }
    }
}

impl From<RyoqlCount> for CountName {
    fn from(count: RyoqlCount) -> Self {
        match count {
            RyoqlCount::RowsIn => const { count_literal(super::constants::ROWS_IN_NAME) },
            RyoqlCount::RowsOut => const { count_literal(super::constants::ROWS_OUT_NAME) },
        }
    }
}

impl From<RyoqlOutcome> for OutcomeName {
    fn from(outcome: RyoqlOutcome) -> Self {
        match outcome {
            RyoqlOutcome::Accepted => {
                const { outcome_literal(crate::check::constants::ACCEPTED_NAME) }
            }
            RyoqlOutcome::Refused => {
                const { outcome_literal(crate::check::constants::REFUSED_NAME) }
            }
            RyoqlOutcome::Parsed => const { outcome_literal(super::constants::PARSED_NAME) },
            RyoqlOutcome::Unread => const { outcome_literal(super::constants::UNREAD_NAME) },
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
            name: RyoqlCount::RowsIn.into(),
            value: input,
        },
        MeasurementCount {
            name: RyoqlCount::RowsOut.into(),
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
                RyoqlOutcome::Parsed.into()
            } else {
                RyoqlOutcome::Unread.into()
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
                    self.instruments.outcome(point, RyoqlOutcome::Parsed.into());
                    RuleProgram::Parsed(program.into())
                }
                Err(message) => {
                    self.instruments.outcome(point, RyoqlOutcome::Unread.into());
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
