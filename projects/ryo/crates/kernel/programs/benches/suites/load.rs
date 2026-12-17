//! Replay and growth benchmarks for [`ryo_programs::load::interface::LoadServicePort`].
use crate::composition::LoadParts;
use crate::fixtures;
use crate::fixtures::CorpusInputs;
use crate::fixtures::format_cut;
use divan::Bencher;
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::Plan;
use ryo_programs::load::concepts::admission::interface::AdmissionServicePort;
use ryo_programs::load::concepts::admission::types::ClassifiedCandidates;
use ryo_programs::load::concepts::catalog_parse::types::RuleOrderEntry;
use ryo_programs::load::concepts::{admission, assembly, catalog_parse};
use ryo_programs::load::errors::RuleRefusal;
use ryo_programs::load::types::Admission;
use ryo_programs::load::types::CompactCatalog;
use ryo_programs::load::types::CompactPlannedRule;
use ryo_programs::load::types::ProgramAbsentWordView;
use ryo_programs::load::types::ProgramAdmissionView;
use ryo_programs::load::types::ProgramBasesView;
use ryo_programs::load::types::ProgramCoverageView;
use ryo_programs::load::types::ProgramCutView;
use ryo_programs::load::types::ProgramEmitView;
use ryo_programs::load::types::ProgramHostedView;
use ryo_programs::load::types::ProgramPlanView;
use ryo_programs::load::types::RuleCoverage;
use ryo_relations::description::types::HostedRelation;
use std::collections::HashMap;

use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::HostFiles;
use ryo_programs::load::types::HostSlicing;
use ryo_programs::load::types::InventoryNeed;
use ryo_programs::load::types::LayoutUse;
use ryo_programs::load::types::LoadedRules;

use ryo_replay::Capture;
use ryo_replay::Counterexample;
use ryo_replay::OperationId;
use ryo_replay::OracleChecks;
use ryo_replay::Preparation;
use ryo_replay::RecordingKit;
use ryo_replay::ReplayCase;
use ryo_replay::ReplayError;
use std::marker::PhantomData;

/// Base rule count `N` for two-size growth measurements (`N = 64`, `4N = 256`).
pub(crate) const BASE_RULES: u32 = 64;

/// Benchmark `LoadServicePort::load` at `size` rules.
pub(crate) fn load_rules(bencher: Bencher<'_, '_>, size: u32) -> Result<(), ReplayError> {
    let generated = fixtures::generate_rules(size)?;
    let service = fixtures::build_loader(Off);
    bencher.bench_local(|| divan::black_box(fixtures::run_corpus_load(&service, &generated)));
    Ok(())
}

/// Replay case measuring `programs.load` across the four-corpus matrix.
pub(crate) struct LoadReplay<I>(PhantomData<I>);

/// Prepared state for one [`LoadReplay`] invocation.
pub(crate) struct LoadState<L> {
    /// Service under replay bound to the active measuring kit.
    loader: L,
    /// Restored corpus inputs.
    inputs: CorpusInputs,
}

/// Expected oracle rows and rule names for [`LoadReplay`].
#[derive(Eq, PartialEq)]
pub(crate) struct LoadExpected {
    /// Expected `LOAD_SUMMARY` lines.
    summary: Vec<String>,
    /// Expected `LOAD_RULE` lines.
    rules: Vec<String>,
    /// Rule names in ordinal order.
    pub(super) rule_names: Vec<String>,
}

impl<Owner: ?Sized> Counterexample<Owner> for LoadExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        fixtures::change_rule_cut(&mut self.rules)
    }
}

impl<L: LoadServicePort + 'static> ReplayCase<RecordingKit, L> for LoadReplay<L> {
    const OPERATION: OperationId = OperationId::new("programs.load");
    type Prepared = LoadState<L>;
    type Expected = LoadExpected;
    type Output<'a>
        = LoadedRules
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (inputs, expected) = load_case(capture, Self::OPERATION)?;
        Ok(Preparation {
            prepared: LoadState {
                loader: kit,
                inputs,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        fixtures::run_corpus_load(&state.loader, &state.inputs)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_load(expected, &actual, checks);
    }
}

/// Verify loaded rows against the captured rule oracle.
pub(super) fn verify_load(
    expected: &LoadExpected,
    actual: &LoadedRules,
    checks: &mut OracleChecks,
) {
    let admitted = expected
        .rule_names
        .len()
        .saturating_sub(actual.refused.len());
    let summary_found = vec![format!(
        "LOAD_SUMMARY\tadmitted={admitted}\trefused={}\tabsent={}",
        actual.refused.len(),
        u32::from(ProgramAbsentWordView::from(&actual.programs).0),
    )];
    let mut rules_found = Vec::with_capacity(expected.rule_names.len());
    for (index, name) in expected.rule_names.iter().enumerate() {
        let ordinal = RuleOrdinal::from(u32::try_from(index).unwrap_or(u32::MAX));
        if let Some(refused) = actual.refused.iter().find(|item| item.rule == ordinal) {
            rules_found.push(format!(
                "LOAD_RULE\t{index}\t{name}\trefused={}",
                refused.refusal
            ));
            continue;
        }
        let adm = ProgramAdmissionView::from((&actual.programs, ordinal)).0;
        let em = ProgramEmitView::from((&actual.programs, ordinal)).0;
        let reads = ProgramCoverageView::from((&actual.programs, ordinal, BindingSlice::Ordinary))
            .0
            .reads
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join(",");
        let fc = if adm.file_cells == HostFiles::Keyed {
            "keyed"
        } else {
            "unkeyed"
        };
        let sh = if adm.sliced_host == HostSlicing::Sliced {
            "sliced"
        } else {
            "unsliced"
        };
        let inv = if adm.file_inventory == InventoryNeed::Needed {
            "needed"
        } else {
            "unneeded"
        };
        let lay = if adm.layout == LayoutUse::Proved {
            "proved"
        } else {
            "unproved"
        };
        let Ok(step) = u32::try_from(usize::from(em.step)) else {
            checks.check(
                "load-emit-target",
                Err(ReplayError::new(format!(
                    "{name}: emit step exceeds the prepared node range"
                ))),
            );
            return;
        };
        let plan = ProgramPlanView::from((&actual.programs, ordinal)).0;
        let shape = PreparedNode::from((plan, PlanNodeId::from(step))).shape;
        let columns = shape
            .as_ref()
            .iter()
            .map(|column| format!("{}={:?}", column.name.as_ref(), column.kind))
            .collect::<Vec<_>>()
            .join(",");
        let keys = em
            .key
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<&str>>()
            .join(",");
        rules_found.push(format!(
                "LOAD_RULE\t{index}\t{name}\tbases={}\thosted={}\tcut={}\tfile_cells={fc}\tsliced_host={sh}\tinventory={inv}\tlayout={lay}\temit_step={step}\temit_column={}\temit_key={keys}\temit_shape={columns}\temit_subject={}\treads={reads}",
                ProgramBasesView::from((&actual.programs, ordinal)).0.len(),
                ProgramHostedView::from((&actual.programs, ordinal)).0.len(),
                format_cut(ProgramCutView::from((&actual.programs, ordinal)).0),
                u32::from(em.subject_column),
                em.subject.as_ref(),
            ));
    }
    fixtures::matches_rows(checks, "load-summary", &expected.summary, &summary_found);
    fixtures::matches_rows(checks, "load-admitted-rules", &expected.rules, &rules_found);
}

/// Restore the captured inputs and independent expected rule rows.
pub(super) fn load_case(
    capture: &Capture,
    operation: OperationId,
) -> Result<(CorpusInputs, LoadExpected), ReplayError> {
    let inputs = fixtures::load_inputs(capture)?;
    if inputs.rule_ids.len() != inputs.ordinals.len()
        || inputs.rule_texts.len() != inputs.ordinals.len()
    {
        return Err(ReplayError::new(
            "every captured ordinal must have a rule id and text",
        ));
    }
    if capture.operation_count(operation)? != 1_u64 {
        return Err(ReplayError::new("expected one program operation"));
    }
    let expected = LoadExpected {
        summary: fixtures::expected_lines(capture, "LOAD_SUMMARY\t")?,
        rules: fixtures::expected_lines(capture, "LOAD_RULE\t")?,
        rule_names: inputs.rule_names.clone(),
    };
    Ok((inputs, expected))
}

/// Independently priced loader stages reuse the full rule oracle.
pub(crate) trait LoadTarget {
    /// Manifest operation to select.
    const OPERATION: OperationId;
    /// Entry measured by the loader's recorder.
    const POINT: &'static str;
}

/// Run the production load with one selected entry.
pub(crate) struct LoadStageReplay<T, L>(PhantomData<(T, L)>);
impl<T: LoadTarget, L: LoadServicePort + 'static> ReplayCase<RecordingKit, L>
    for LoadStageReplay<T, L>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = LoadState<L>;
    type Expected = LoadExpected;
    type Output<'a> = LoadedRules;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (inputs, expected) = load_case(capture, Self::OPERATION)?;
        Ok(Preparation {
            prepared: LoadState {
                loader: kit,
                inputs,
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        fixtures::run_corpus_load(&state.loader, &state.inputs)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_load(expected, &actual, checks);
    }
}

/// Select the catalog parse stage of the real loader.
pub(crate) struct ParsePacks;
impl LoadTarget for ParsePacks {
    const OPERATION: OperationId = OperationId::new("programs.parse-packs");
    const POINT: &'static str = "programs.load.parse";
}

/// Select the assembly stage of the real loader.
pub(crate) struct Assemble;
impl LoadTarget for Assemble {
    const OPERATION: OperationId = OperationId::new("programs.assemble");
    const POINT: &'static str = "programs.load.assemble";
}

/// Select the admission stage of the real loader.
pub(crate) struct AdmitCandidates;
impl LoadTarget for AdmitCandidates {
    const OPERATION: OperationId = OperationId::new("programs.admit-candidates");
    const POINT: &'static str =
        "ryo_programs::load::concepts::admission::service::classify_load_candidates";
}

/// Time both decisions per admitted rule while preserving the real candidate classification clock.
struct MeasuredAdmission<A, I> {
    /// Selected production classifier.
    inner: A,
    /// Recorder selected for the complete load.
    kit: I,
}
impl<A: AdmissionServicePort, I: Instruments> AdmissionServicePort for MeasuredAdmission<A, I> {
    fn classify_load_candidates(
        &self,
        plan: &Plan,
        order: &[RuleOrderEntry],
        pre_refused: &HashMap<RuleOrdinal, RuleRefusal>,
    ) -> ClassifiedCandidates {
        self.inner
            .classify_load_candidates(plan, order, pre_refused)
    }
    fn compute_admission(
        &self,
        catalog: &CompactCatalog,
        planned: &CompactPlannedRule,
        referenced_hosts: &[HostedNumber],
        hosted: &[HostedRelation],
    ) -> Admission {
        self.kit.measure("programs.load.admission".into(), || {
            self.inner
                .compute_admission(catalog, planned, referenced_hosts, hosted)
        })
    }
    fn compute_coverage(
        &self,
        catalog: &CompactCatalog,
        planned: &CompactPlannedRule,
        emit_info: &PlanEmit,
        scopes: &[StepScope],
    ) -> RuleCoverage {
        self.kit.measure("programs.load.coverage".into(), || {
            self.inner
                .compute_coverage(catalog, planned, emit_info, scopes)
        })
    }
}
/// Select a full load with separate clocks for admission and reachability.
pub(crate) fn measured_loader(kit: RecordingKit) -> impl LoadServicePort {
    let LoadParts {
        parse,
        lower,
        prepare,
        terms,
        catalog,
        dictionaries,
        instruments,
    } = fixtures::loader_parts(kit);
    let parser = catalog_parse::factory::new(parse, instruments.clone());
    let decisions = MeasuredAdmission {
        inner: admission::factory::new(catalog, instruments.clone()),
        kit: instruments.clone(),
    };
    let logical =
        ryo_operators::prepare::concepts::logical_program::factory::new(instruments.clone());
    let assemble = assembly::factory::new(
        lower,
        logical,
        prepare,
        terms,
        dictionaries,
        decisions,
        instruments.clone(),
    );
    ryo_programs::load::factory::new(parser, assemble, instruments)
}
