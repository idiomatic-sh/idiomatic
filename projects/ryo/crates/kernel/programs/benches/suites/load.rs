//! Replay and growth benchmarks for [`ryo_programs::load::interface::LoadServicePort`].

use crate::fixtures::{
    CorpusInputs, build_loader, expected_lines, format_cut, generate_rules, load_inputs,
    matches_rows, run_corpus_load,
};
use instrumentation::Off;
use ryo_operators::RuleOrdinal;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_plan::lower::types::BindingSlice;
use ryo_programs::{HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadedRules};
use ryo_programs::{
    absent_word, admission, bases, coverage, hosted, program_cut as load_cut,
    program_emit as load_emit,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Base rule count `N` for two-size growth measurements (`N = 64`, `4N = 256`).
pub(crate) const BASE_RULES: u32 = 64;

/// Benchmark `LoadServicePort::load` at `size` rules.
pub(crate) fn load_rules(bencher: divan::Bencher<'_, '_>, size: u32) -> Result<(), ReplayError> {
    let generated = generate_rules(size)?;
    let service = build_loader(Off);
    bencher.bench_local(|| divan::black_box(run_corpus_load(&service, &generated)));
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
    rule_names: Vec<String>,
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for LoadExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        crate::fixtures::change_rule_cut(&mut self.rules)
    }
}

impl<L: ryo_programs::load::interface::LoadServicePort + 'static>
    ReplayCase<ryo_replay::RecordingKit, L> for LoadReplay<L>
{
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
        run_corpus_load(&state.loader, &state.inputs)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_load(expected, &actual, checks);
    }
}

/// Verify loaded rows against the captured rule oracle.
fn verify_load(expected: &LoadExpected, actual: &LoadedRules, checks: &mut OracleChecks) {
    let admitted = expected
        .rule_names
        .len()
        .saturating_sub(actual.refused.len());
    let summary_found = vec![format!(
        "LOAD_SUMMARY\tadmitted={admitted}\trefused={}\tabsent={}",
        actual.refused.len(),
        u32::from(absent_word(&actual.programs)),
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
        let adm = admission(&actual.programs, ordinal);
        let em = load_emit(&actual.programs, ordinal);
        let reads = coverage(&actual.programs, ordinal, BindingSlice::Ordinary)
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
        let plan = ryo_programs::program_plan(&actual.programs, ordinal);
        let shape =
            ryo_operators::prepare::service::shape(plan, ryo_operators::PlanNodeId::from(step));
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
                bases(&actual.programs, ordinal).len(),
                hosted(&actual.programs, ordinal).len(),
                format_cut(load_cut(&actual.programs, ordinal)),
                u32::from(em.subject_column),
                em.subject.as_ref(),
            ));
    }
    matches_rows(checks, "load-summary", &expected.summary, &summary_found);
    matches_rows(checks, "load-admitted-rules", &expected.rules, &rules_found);
}

/// Restore the captured inputs and independent expected rule rows.
fn load_case(
    capture: &Capture,
    operation: OperationId,
) -> Result<(CorpusInputs, LoadExpected), ReplayError> {
    let inputs = load_inputs(capture)?;
    if capture.operation_count(operation)? != 1_u64 {
        return Err(ReplayError::new("expected one program operation"));
    }
    let expected = LoadExpected {
        summary: expected_lines(capture, "LOAD_SUMMARY\t")?,
        rules: expected_lines(capture, "LOAD_RULE\t")?,
        rule_names: inputs.rule_names.clone(),
    };
    Ok((inputs, expected))
}

/// Extract the refusal-free program pool and verify the restored rule projections.
pub(crate) struct SnapshotReplay<S, V>(PhantomData<(S, V)>);

impl<S: ryo_programs::ProgramSnapshots + 'static, V: ryo_programs::ProgramSnapshots + 'static>
    ReplayCase<ryo_replay::RecordingKit, (S, V)> for SnapshotReplay<S, V>
{
    const OPERATION: OperationId = OperationId::new("programs.snapshot");
    type Prepared = (ryo_programs::Programs, S, V);
    type Expected = LoadExpected;
    type Output<'a> = (
        Result<ryo_programs::ProgramsSnapshot, ryo_programs::ProgramsSnapshotFault>,
        &'a V,
    );
    fn prepare(
        capture: &Capture,
        (service, verifier): (S, V),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (inputs, expected) = load_case(capture, Self::OPERATION)?;
        let loaded = run_corpus_load(&build_loader(Off), &inputs);
        if !loaded.refused.is_empty() {
            return Err(ReplayError::new(
                "captured rules must all load before snapshot",
            ));
        }
        Ok(Preparation {
            prepared: (loaded.programs, service, verifier),
            expected,
        })
    }

    fn run((programs, encoder, verifier): &mut Self::Prepared) -> Self::Output<'_> {
        (encoder.snapshot_programs(programs), verifier)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (result, snapshots) = actual;
        let snapshot = match result {
            Ok(snapshot) => snapshot,
            Err(fault) => {
                return checks.check(
                    "shared-plan-pool",
                    Err(ReplayError::new(format!("{fault:?}"))),
                );
            }
        };
        let shared = matches!(&snapshot.shared_build,ryo_programs::OptionalSharedPlan::Shared(pool) if pool.shared_plan_id.0==0 && pool.loaded_bindings.len()==expected.rule_names.len());
        if !shared
            || snapshot.plans.len() != 1
            || snapshot.admitted.len() != expected.rule_names.len()
            || snapshot.admitted.iter().any(|entry| entry.plan_id.0 != 0)
        {
            return checks.check(
                "shared-plan-pool",
                Err(ReplayError::new(
                    "expected one shared plan for all admitted rules",
                )),
            );
        }
        let programs = match snapshots.restore_programs(snapshot) {
            Ok(programs) => programs,
            Err(fault) => {
                return checks.check(
                    "shared-plan-pool",
                    Err(ReplayError::new(format!("{fault:?}"))),
                );
            }
        };
        checks.check("shared-plan-pool", Ok(()));
        verify_load(
            expected,
            &LoadedRules {
                programs,
                refused: Vec::new(),
            },
            checks,
        );
    }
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
impl<T: LoadTarget, L: ryo_programs::load::interface::LoadServicePort + 'static>
    ReplayCase<ryo_replay::RecordingKit, L> for LoadStageReplay<T, L>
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
        run_corpus_load(&state.loader, &state.inputs)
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

/// Bind the measured encoder and an independent verifier before restoring inputs.
pub(crate) fn snapshots(
    kit: &ryo_replay::RecordingKit,
) -> (
    impl ryo_programs::ProgramSnapshots + use<>,
    impl ryo_programs::ProgramSnapshots + use<>,
) {
    let kit = kit.at_point("ryo_programs::load::concepts::snapshot::service::snapshot_programs");
    (
        ryo_programs::ProgramSnapshotService::new(
            ryo_operators::factory::new(kit.clone(), {
                use ryo_table::table::interface::TableServicePort as _;
                use ryo_tree::trees::interface::TreesServicePort as _;
                let tables = ryo_table::factory::new(
                    instrumentation::Off,
                    ryo_table::row_lookup::types::IndexSpare::default(),
                );
                ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                    .lookup()
                    .clone()
            })
            .snapshots(),
            ryo_symbols::factory::new(kit.clone()),
            kit,
        ),
        ryo_programs::ProgramSnapshotService::new(
            ryo_operators::factory::new(Off, {
                use ryo_table::table::interface::TableServicePort as _;
                use ryo_tree::trees::interface::TreesServicePort as _;
                let tables = ryo_table::factory::new(
                    instrumentation::Off,
                    ryo_table::row_lookup::types::IndexSpare::default(),
                );
                ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                    .lookup()
                    .clone()
            })
            .snapshots(),
            ryo_symbols::factory::new(Off),
            Off,
        ),
    )
}
