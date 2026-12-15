//! Replay program persistence and verify a separate restoration against the load oracle.
use super::load;
use super::load::LoadExpected;
use crate::fixtures;
use instrumentation::{Instruments, Off};
use ryo_operators::SnapshotServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_programs::selection::types::SnapshotParts;
use ryo_programs::{LoadedRules, Programs, ProgramsSnapshot, ProgramsSnapshotFault};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::marker::PhantomData;

/// Extract the refusal-free program pool and verify the restored rule projections.
pub(crate) struct SnapshotReplay<S, V>(PhantomData<(S, V)>);

impl<S: ProgramSnapshotServicePort + 'static, V: ProgramSnapshotServicePort + 'static>
    ReplayCase<RecordingKit, (S, V)> for SnapshotReplay<S, V>
{
    const OPERATION: OperationId = OperationId::new("programs.snapshot");
    type Prepared = (Programs, S, V);
    type Expected = LoadExpected;
    type Output<'a> = (Result<ProgramsSnapshot, ProgramsSnapshotFault>, &'a V);
    fn prepare(
        capture: &Capture,
        (service, verifier): (S, V),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (inputs, expected) = load::load_case(capture, Self::OPERATION)?;
        let loaded = fixtures::run_corpus_load(&fixtures::build_loader(Off), &inputs);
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
        load::verify_load(
            expected,
            &LoadedRules {
                programs,
                refused: Vec::new(),
            },
            checks,
        );
    }
}

/// Bind the measured encoder and an independent verifier before restoring inputs.
pub(crate) fn snapshots(
    kit: &RecordingKit,
) -> (
    impl ProgramSnapshotServicePort + use<>,
    impl ProgramSnapshotServicePort + use<>,
) {
    let kit = kit.at_point("ryo_programs::load::concepts::snapshot::service::snapshot_programs");
    (
        ryo_programs::factory::new(SnapshotParts {
            plan_codec: plan_snapshots(kit.clone()),
            dictionaries: ryo_symbols::factory::new(kit.clone()),
            instruments: kit,
        })
        .snapshots(),
        ryo_programs::factory::new(SnapshotParts {
            plan_codec: plan_snapshots(Off),
            dictionaries: ryo_symbols::factory::new(Off),
            instruments: Off,
        })
        .snapshots(),
    )
}

/// Use the same worker configuration for the graph and both codec directions.
fn plan_snapshots(kit: impl Instruments) -> impl SnapshotServicePort + Clone + Send + Sync {
    let tables = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    let trees = ryo_tree::factory::new(kit.clone(), tables.row_lookup());
    ryo_operators::factory::new(kit, trees.lookup().clone()).snapshots()
}
