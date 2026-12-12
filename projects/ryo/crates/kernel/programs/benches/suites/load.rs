//! Replay and growth benchmarks for [`ryo_programs::LoadService`].

use super::{
    BenchLoadEnv, CorpusInputs, build_loader, expected_lines, format_cut, generate_rules,
    load_inputs, matches_rows, run_corpus_load,
};
use instrumentation::{Instruments, Off};
use ryo_operators::RuleOrdinal;
use ryo_plan::BindingSlice;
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
pub(crate) struct LoadExpected {
    /// Expected `LOAD_SUMMARY` lines.
    summary: Vec<String>,
    /// Expected `LOAD_RULE` lines.
    rules: Vec<String>,
    /// Rule names in ordinal order.
    rule_names: Vec<String>,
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
        let inputs = load_inputs(capture)?;
        if capture.operation_count(Self::OPERATION)? != 1_u64 {
            return Err(ReplayError::new("expected one programs.load operation"));
        }
        let expected = LoadExpected {
            summary: expected_lines(capture, "LOAD_SUMMARY\t")?,
            rules: expected_lines(capture, "LOAD_RULE\t")?,
            rule_names: inputs.rule_names.clone(),
        };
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
