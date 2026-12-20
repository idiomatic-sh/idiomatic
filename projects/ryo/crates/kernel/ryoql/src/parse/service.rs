//! Batch reader bound to a syntax implementation and a recorder.
use super::errors::MissingRule;
use super::interface::ParseServicePort;
use crate::parse::types::ParsedModules;
use crate::parse::types::RuleProgram;
use crate::parse::types::RulePrograms;
use crate::parse::types::RuleText;
use crate::parse::types::RyoqlCount;
use crate::parse::types::RyoqlOutcome;
use crate::parse::types::RyoqlPoint;
use crate::parse::types::SharedProgram;
use crate::parse::types::UnreadFragment;
use crate::program::types::FragmentProgram;
use crate::program::types::FragmentPrograms;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::QuerySourceId;
use crate::ryo_ql_syntax::schema::CatalogSources;

use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use crate::ryo_ql_syntax::schema::QueryModuleCatalog;
use instrumentation::CountAmount;
use instrumentation::CountName;
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use instrumentation::OutcomeName;
use instrumentation::PointName;
use std::collections::BTreeMap;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::sync::Arc;

impl From<RyoqlPoint> for PointName {
    fn from(point: RyoqlPoint) -> Self {
        match point {
            RyoqlPoint::ParseModules => {
                const { instrumentation::point_literal(super::constants::PARSE_MODULES_NAME) }
            }
            RyoqlPoint::ParseRules => {
                const { instrumentation::point_literal(super::constants::PARSE_RULES_NAME) }
            }
            RyoqlPoint::SyntaxRead => {
                const { instrumentation::point_literal(super::constants::SYNTAX_READ_NAME) }
            }
            RyoqlPoint::SyntaxFragment => {
                const { instrumentation::point_literal(super::constants::SYNTAX_FRAGMENT_NAME) }
            }
            RyoqlPoint::SyntaxBundle => {
                const { instrumentation::point_literal(super::constants::SYNTAX_BUNDLE_NAME) }
            }
            RyoqlPoint::SyntaxRoot => {
                const { instrumentation::point_literal(super::constants::SYNTAX_ROOT_NAME) }
            }
            RyoqlPoint::Check => {
                const { instrumentation::point_literal(super::constants::CHECK_NAME) }
            }
            RyoqlPoint::CheckParsed => {
                const { instrumentation::point_literal(super::constants::CHECK_PARSED_NAME) }
            }
            RyoqlPoint::CheckLink => {
                const { instrumentation::point_literal(super::constants::CHECK_LINK_NAME) }
            }
            RyoqlPoint::CheckInputs => {
                const { instrumentation::point_literal(super::constants::CHECK_INPUTS_NAME) }
            }
            RyoqlPoint::CheckValidate => {
                const { instrumentation::point_literal(super::constants::CHECK_VALIDATE_NAME) }
            }
            RyoqlPoint::Locate => {
                const { instrumentation::point_literal(super::constants::CHECK_LOCATE_NAME) }
            }
            RyoqlPoint::CheckSummary => {
                const { instrumentation::point_literal(super::constants::CHECK_SUMMARY_NAME) }
            }
        }
    }
}

impl From<RyoqlCount> for CountName {
    fn from(count: RyoqlCount) -> Self {
        match count {
            RyoqlCount::RowsIn => {
                const { instrumentation::count_literal(super::constants::ROWS_IN_NAME) }
            }
            RyoqlCount::RowsOut => {
                const { instrumentation::count_literal(super::constants::ROWS_OUT_NAME) }
            }
        }
    }
}

impl From<RyoqlOutcome> for OutcomeName {
    fn from(outcome: RyoqlOutcome) -> Self {
        match outcome {
            RyoqlOutcome::Accepted => {
                const { instrumentation::outcome_literal(crate::check::constants::ACCEPTED_NAME) }
            }
            RyoqlOutcome::Refused => {
                const { instrumentation::outcome_literal(crate::check::constants::REFUSED_NAME) }
            }
            RyoqlOutcome::Parsed => {
                const { instrumentation::outcome_literal(super::constants::PARSED_NAME) }
            }
            RyoqlOutcome::Unread => {
                const { instrumentation::outcome_literal(super::constants::UNREAD_NAME) }
            }
        }
    }
}
/// Parser and recorder selected by the edge.
#[derive(Debug)]
pub(super) struct ParseService<S, I> {
    /// Reader supplied at composition.
    syntax: S,
    /// Recorder supplied when constructing this service.
    instruments: I,
}
impl<S: RyoQlSyntaxServicePort, I: Instruments> ParseService<S, I> {
    /// Bind the services used for the full admission batch.
    #[must_use = "use the constructed parser to read this batch"]
    pub(super) const fn new(syntax: S, instruments: I) -> Self {
        Self {
            syntax,
            instruments,
        }
    }
}
/// Count supplied roots or modules and their successfully parsed outputs.
fn counts(input: CountAmount, output: CountAmount) -> [MeasurementCount; 2] {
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
impl<S: RyoQlSyntaxServicePort, I: Instruments> ParseServicePort for ParseService<S, I> {
    fn modules(&self, catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment> {
        let point = PointName::from(RyoqlPoint::ParseModules);
        let start = self.instruments.enter(point);
        let result = CatalogSources::from(catalog)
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
                u64::try_from(catalog.index.modules.len())
                    .unwrap_or(u64::MAX)
                    .into(),
                u64::try_from(result.as_ref().map_or(0, BTreeMap::len))
                    .unwrap_or(u64::MAX)
                    .into(),
            ),
        );
        result.map(Into::into)
    }
    fn rules(&self, rules: &[&RuleText]) -> RulePrograms {
        let point = PointName::from(RyoqlPoint::ParseRules);
        let start = self.instruments.enter(point);
        let mut parsed = 0_u64;
        let mut results = Vec::with_capacity(rules.len());
        for &rule in rules {
            let result = match rule {
                RuleText::Missing => Err(MissingRule.to_string()),
                RuleText::Written(text) => self
                    .syntax
                    .read(text.as_ref().into())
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
        RulePrograms(results)
    }
}

impl Display for UnreadFragment {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "module {}: {}", self.id, self.error)
    }
}

impl From<WrittenProgram> for SharedProgram {
    fn from(value: WrittenProgram) -> Self {
        Self(Arc::new(value))
    }
}

impl From<BTreeMap<QuerySourceId, FragmentProgram>> for ParsedModules {
    fn from(value: BTreeMap<QuerySourceId, FragmentProgram>) -> Self {
        Self(Arc::new(FragmentPrograms(value)))
    }
}
