//! Replay and growth benchmarks for [`ryo_programs::LoadService`].

use crate::fixtures::{
    BenchLoadEnv, CorpusInputs, build_loader, expected_lines, format_cut, generate_rules,
    load_inputs, matches_rows, run_corpus_load,
};
use instrumentation::{Instruments, Off};
use ryo_operators::RuleOrdinal;
use ryo_plan::lower::types::BindingSlice;
use ryo_programs::ProgramSnapshots as _;
use ryo_programs::load::service::{
    LoadService, absent_word, admission, bases, coverage, cut as load_cut, emit as load_emit,
    hosted,
};
use ryo_programs::{HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadedRules};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Base rule count `N` for two-size growth measurements (`N = 64`, `4N = 256`).
pub(crate) const BASE_RULES: u32 = 64;

/// Benchmark `LoadService::load` at `size` rules.
pub(crate) fn load_rules(bencher: divan::Bencher<'_, '_>, size: u32) -> Result<(), ReplayError> {
    let generated = generate_rules(size)?;
    let service = build_loader(Off);
    bencher.bench_local(|| divan::black_box(run_corpus_load(&service, &generated)));
    Ok(())
}

/// Replay case measuring `programs.load` across the four-corpus matrix.
pub(crate) struct LoadReplay<I>(PhantomData<I>);

/// Prepared state for one [`LoadReplay`] invocation.
pub(crate) struct LoadState<I: Instruments> {
    /// Service under replay bound to the active measuring kit.
    loader: LoadService<BenchLoadEnv<I>>,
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

impl<I: Instruments> ReplayCase<I> for LoadReplay<I> {
    const OPERATION: OperationId = OperationId::new("programs.load");
    type Prepared = LoadState<I>;
    type Expected = LoadExpected;
    type Output<'a>
        = LoadedRules
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (inputs, expected) = load_case(capture, Self::OPERATION)?;
        Ok(Preparation {
            prepared: LoadState {
                loader: build_loader(kit),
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
            let plan = ryo_programs::load::service::plan(&actual.programs, ordinal);
            let shape =
                ryo_operators::prepare::service::shape(plan, ryo_operators::PlanNodeId::from(step));
            let columns = ryo_table::table::service::columns(shape)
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

/// The same format checks the captured plan outside the measured operation.
type ReplaySnapshots<I> = ryo_programs::ProgramSnapshotService<PreparedSnapshotGraph<I>, I>;
/// Extract the refusal-free program pool and verify the restored rule projections.
pub(crate) struct SnapshotReplay;

impl ReplayCase<ryo_replay::RecordingKit> for SnapshotReplay {
    const OPERATION: OperationId = OperationId::new("programs.snapshot");
    type Prepared = (
        ryo_programs::Programs,
        ReplaySnapshots<ryo_replay::ComponentKit>,
        ReplaySnapshots<Off>,
    );
    type Expected = LoadExpected;
    type Output<'a> = (
        Result<ryo_programs::ProgramsSnapshot, ryo_programs::ProgramsSnapshotFault>,
        &'a ReplaySnapshots<Off>,
    );
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (inputs, expected) = load_case(capture, Self::OPERATION)?;
        let loaded = run_corpus_load(&build_loader(Off), &inputs);
        if !loaded.refused.is_empty() {
            return Err(ReplayError::new(
                "captured rules must all load before snapshot",
            ));
        }
        let kit =
            kit.at_point("ryo_programs::load::concepts::snapshot::service::snapshot_programs");
        let service =
            ryo_programs::ProgramSnapshotService::new(prepared_snapshots(kit.clone()), kit);
        Ok(Preparation {
            prepared: (
                loaded.programs,
                service,
                ryo_programs::ProgramSnapshotService::new(prepared_snapshots(Off), Off),
            ),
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
        LoadReplay::<Off>::verify(
            expected,
            LoadedRules {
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
pub(crate) struct LoadStageReplay<T>(PhantomData<T>);
impl<T: LoadTarget> ReplayCase<ryo_replay::RecordingKit> for LoadStageReplay<T> {
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = LoadState<ryo_replay::ComponentKit>;
    type Expected = LoadExpected;
    type Output<'a> = LoadedRules;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (inputs, expected) = load_case(capture, Self::OPERATION)?;
        Ok(Preparation {
            prepared: LoadState {
                loader: build_loader(kit.at_point(T::POINT)),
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
        LoadReplay::<Off>::verify(expected, actual, checks);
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

/// Bind node and prefix conversion to the same format and recorder.
#[must_use = "keep the configured graph"]
fn prepared_snapshots<I>(kit: I) -> PreparedSnapshotGraph<I>
where
    I: Instruments,
{
    let steps = ryo_operators::StepSnapshotService::new(kit.clone());
    let patterns = ryo_operators::PatternSnapshotService::new(kit.clone());
    let prefixes = ryo_operators::PrefixSnapshotService::new(steps.clone(), patterns, kit.clone());
    ryo_operators::PreparedSnapshotService::new(steps, prefixes, kit)
}

/// Concrete graph retained by roots that use the standard format.
type PreparedSnapshotGraph<I> = ryo_operators::PreparedSnapshotService<
    ryo_operators::StepSnapshotService<I>,
    ryo_operators::PrefixSnapshotService<
        ryo_operators::StepSnapshotService<I>,
        ryo_operators::PatternSnapshotService<I>,
        I,
    >,
    I,
>;
