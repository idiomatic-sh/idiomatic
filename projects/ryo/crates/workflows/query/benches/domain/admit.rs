//! Replay the `admit` domain service across all four corpora.

use crate::outbound::corpus::memory::{
    CorpusFixture, expected_lines, load_corpus, make_query, matches_rows,
};
use instrumentation::Instruments;
use ryo_language::FilePath;
use ryo_plan::lower::types::{RuleId, WrittenText};
use ryo_programs::RuleRefusal;
use ryo_query::domain::admit::service::{
    assign_rule_ordinals, classify_rule_refusal, parameter_value_to_constant,
    partition_compatible_groups, resolve_source_language, validate_host_relations,
};
use ryo_query::domain::admit::types::{
    AdmittedRuleSpec, HostCell, HostNumber, HostRelation, HostRow, ParameterNumber, ParameterValue,
    QueryApplicability, SlotHosted, SlotIndex, SourceLanguage,
};
use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, RelationName,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::collections::BTreeMap;
use std::marker::PhantomData;

/// Prepared state for [`AdmitReplay`].
pub(crate) struct AdmitState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
}

/// Replay case for the `admit` domain service.
pub(crate) struct AdmitReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for AdmitReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.admit");
    type Prepared = AdmitState;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.admit\t")?;
        Ok(Preparation {
            prepared: AdmitState { fixture },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let rows: Vec<HostRow> = state
            .fixture
            .files
            .iter()
            .map(|file| HostRow {
                cells: vec![
                    HostCell::File(FilePath::from(file.path.clone())),
                    HostCell::Number(HostNumber::from(
                        i64::try_from(file.lines).unwrap_or(i64::MAX),
                    )),
                ],
            })
            .collect();
        let host = HostRelation {
            name: HostRelationName::from("corpus.lines".to_owned()),
            columns: vec![
                HostedColumn {
                    name: HostColumnName::from("file".to_owned()),
                    kind: HostKind::File,
                },
                HostedColumn {
                    name: HostColumnName::from("lines".to_owned()),
                    kind: HostKind::Number,
                },
            ],
            rows,
        };
        let hosted =
            validate_host_relations(&[host]).map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let groups = partition_compatible_groups(&[SlotHosted {
            slot: SlotIndex::from(0_usize),
            hosted: hosted.clone(),
        }]);
        let unlinked: &[ryo_language::LanguageConnection<instrumentation::Off>] = &[];
        let lang = resolve_source_language(&SourceLanguage::Recognized, unlinked)
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut specs = Vec::new();
        for rule in &state.fixture.rules {
            let id = RuleId::try_from(WrittenText::from(rule.id.clone()))
                .map_err(|err| ReplayError::new(format!("{err:?}")))?;
            specs.push(AdmittedRuleSpec {
                id,
                query: make_query(&rule.query),
                applicability: QueryApplicability::Always,
                parameters: BTreeMap::new(),
                observations: Vec::new(),
                include_patterns: Vec::new(),
                exclude_patterns: Vec::new(),
            });
        }
        let ordinals = assign_rule_ordinals(&specs);
        let constant = parameter_value_to_constant(&ParameterValue::Number(ParameterNumber::from(
            i64::try_from(state.fixture.files.len()).unwrap_or(0_i64),
        )));
        let disposition = classify_rule_refusal(&RuleRefusal::UnknownRelation {
            name: RelationName::from("broken".to_owned()),
        });
        Ok(vec![format!(
            "query.admit\thosted={}\tgroups={}\tlang={lang:?}\tordinals={}\tconst={constant:?}\tdisp={disposition:?}",
            hosted.len(),
            groups.len(),
            ordinals.ids.len(),
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.admit summary", expected, &rows),
            Err(err) => checks.check("query.admit summary", Err(err)),
        }
    }
}
