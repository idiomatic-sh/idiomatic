//! Replay the `load` outbound port adapter across all four corpora.

use crate::application::pipeline::ReplayProgramsLoad;
use crate::outbound::corpus::memory::{CorpusFixture, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_operators::RuleOrdinal;
use ryo_plan::{RuleId, RuleRole, WrittenText};
use ryo_query::outbound::load::factory::programs as programs_load;
use ryo_query::outbound::load::interface::LoadPort as _;
use ryo_query::outbound::load::types::{LoadGroup, LoadGroups, LoadPack, LoadRule};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::syntax::service::query_module_catalog_try_new;
use ryo_ryoql::{QueryText, RuleText};
use std::marker::PhantomData;

/// Prepared state for [`LoadReplay`].
pub(crate) struct LoadState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `LoadPort::load`.
pub(crate) struct LoadReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for LoadReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.load");
    type Prepared = LoadState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.load\t")?;
        Ok(Preparation {
            prepared: LoadState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = programs_load(ReplayProgramsLoad, state.kit.clone());
        let catalog = query_module_catalog_try_new(Vec::new())
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut owned_ids = Vec::with_capacity(state.fixture.rules.len());
        let mut owned_texts = Vec::with_capacity(state.fixture.rules.len());
        for spec in &state.fixture.rules {
            let id = RuleId::try_from(WrittenText::from(spec.id.clone()))
                .map_err(|err| ReplayError::new(format!("{err:?}")))?;
            owned_ids.push(id);
            owned_texts.push(RuleText::Written(QueryText::from(spec.query.clone())));
        }
        let rules: Vec<LoadRule<'_>> = owned_ids
            .iter()
            .zip(owned_texts.iter())
            .enumerate()
            .map(|(ix, (rule, text))| LoadRule {
                rule,
                role: RuleRole::Emits,
                text,
                parameters: &[],
                observes: &[],
                ordinal: RuleOrdinal::from(u32::try_from(ix).unwrap_or(u32::MAX)),
                tables: &[],
            })
            .collect();
        let pack = [LoadPack {
            modules: &catalog,
            rules: &rules,
        }];
        let group = [LoadGroup {
            packs: &pack,
            hosted: &[],
            languages: &[],
        }];
        let loaded = adapter.load(LoadGroups { groups: &group });
        let refused: usize = loaded.iter().map(|item| item.refused.len()).sum();
        Ok(vec![format!(
            "query.load\tgroups={}\trefused={refused}",
            loaded.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.load summary", expected, &rows),
            Err(err) => checks.check("query.load summary", Err(err)),
        }
    }
}
