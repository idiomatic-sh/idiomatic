//! Independent component replays for `compare`, `compare_compiler`, and `compare_executor`.

use crate::composition::FixtureProvider;
use instrumentation::Off;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_operators::compare::concepts::compare_compiler::interface::CompareCompilerServicePort;
use ryo_operators::compare::concepts::compare_executor::interface::CompareExecutorServicePort;
use ryo_operators::compare::concepts::{compare_compiler, compare_executor};
use ryo_operators::compare::factory as compare_factory;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::schema::{
    CompareCell, CompareProgram, CompareRow, ExtractedRow, RelationSet,
};
use ryo_operators::direct_match::concepts::compiler;
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareEmitAnchor,
    ComparePlan, ComparePredicate, ExtractPlan,
};
use ryo_relations::table::types::Count;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::query_tokens::types::WordText;

use super::direct_match;

/// Build the sample single-relation `ComparePlan`.
fn sample_plan() -> ComparePlan {
    ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![CompareBindingPlan {
                alias: WordText::from("r0"),
                relation: WordText::from("items"),
            }],
            predicate: ComparePredicate::True,
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count(0),
                column: Count(0),
                cell_type: CompareCellType::File,
            }),
            fields: Vec::new(),
        }],
    }
}

/// Build one `RelationSet` carrying one row for `file_name`.
fn sample_relation(file_name: &str) -> RelationSet {
    RelationSet {
        name: Box::from("items"),
        columns: Box::new([Box::from("file")]),
        rows: vec![CompareRow {
            cells: Box::new([CompareCell::File(Box::from(file_name))]),
        }],
    }
}

/// Replay `CompareServicePort` end-to-end compile and execute.
pub(crate) struct CompareReplay;

/// Prepared inputs for `CompareReplay`.
pub(crate) struct ComparePrepared {
    /// Sample file name loaded from the fixture.
    file_name: String,
    /// Recording instrumentation kit.
    kit: RecordingKit,
}

impl ReplayCase<RecordingKit> for CompareReplay {
    const OPERATION: OperationId = OperationId::new("operators.compare");
    type Prepared = ComparePrepared;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (file_name, expected) = direct_match::load_text_and_count(capture)?;
        Ok(Preparation {
            prepared: ComparePrepared { file_name, kit },
            expected,
        })
    }

    fn run(prepared: &mut Self::Prepared) -> Self::Output<'_> {
        let svc = compare_factory::new(
            compiler::factory::new(Off),
            compare_compiler::factory::new(
                ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
                    ryo_plan::pattern_lower::factory::new(
                        ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                        Off,
                    ),
                    Off,
                ),
                Off,
            ),
            compare_executor::factory::new(Off),
            prepared.kit.clone(),
        );
        let program = CompareServicePort::compile(&svc, &[sample_plan()])
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let rel = sample_relation(&prepared.file_name);
        let hits = CompareServicePort::execute(&svc, &program, &[rel])
            .map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(hits.0.len())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        direct_match::verify_count(checks, "hit-count", *expected, actual);
    }
}

/// Replay `CompareCompilerServicePort::compile_program`.
pub(crate) struct CompareCompilerReplay;

/// Prepared inputs for `CompareCompilerReplay`.
pub(crate) struct CompareCompilerPrepared {
    /// Recording instrumentation kit.
    kit: RecordingKit,
}

impl ReplayCase<RecordingKit> for CompareCompilerReplay {
    const OPERATION: OperationId = OperationId::new("operators.compare.compare_compiler");
    type Prepared = CompareCompilerPrepared;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (_, expected) = direct_match::load_text_and_count(capture)?;
        Ok(Preparation {
            prepared: CompareCompilerPrepared { kit },
            expected,
        })
    }

    fn run(prepared: &mut Self::Prepared) -> Self::Output<'_> {
        let comp = compare_compiler::factory::new(
            ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
                ryo_plan::pattern_lower::factory::new(
                    ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                    Off,
                ),
                Off,
            ),
            prepared.kit.clone(),
        );
        let program = CompareCompilerServicePort::compile_program(&comp, &[sample_plan()])
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let svc = compare_factory::new(
            compiler::factory::new(Off),
            compare_compiler::factory::new(
                ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
                    ryo_plan::pattern_lower::factory::new(
                        ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                        Off,
                    ),
                    Off,
                ),
                Off,
            ),
            compare_executor::factory::new(Off),
            Off,
        );
        Ok(CompareServicePort::clause_count(&svc, &program).0)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        direct_match::verify_count(checks, "clause-count", *expected, actual);
    }
}

/// Replay `CompareExecutorServicePort::execute_program`.
pub(crate) struct CompareExecutorReplay;

/// Prepared inputs for `CompareExecutorReplay`.
pub(crate) struct CompareExecutorPrepared {
    /// Precompiled comparison program.
    program: CompareProgram,
    /// Frozen relation set.
    relation: RelationSet,
    /// Recording instrumentation kit.
    kit: RecordingKit,
}

impl ReplayCase<RecordingKit> for CompareExecutorReplay {
    const OPERATION: OperationId = OperationId::new("operators.compare.compare_executor");
    type Prepared = CompareExecutorPrepared;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (file_name, expected) = direct_match::load_text_and_count(capture)?;
        let comp = compare_compiler::factory::new(
            ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
                ryo_plan::pattern_lower::factory::new(
                    ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                    Off,
                ),
                Off,
            ),
            Off,
        );
        let program = CompareCompilerServicePort::compile_program(&comp, &[sample_plan()])
            .map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(Preparation {
            prepared: CompareExecutorPrepared {
                program,
                relation: sample_relation(&file_name),
                kit,
            },
            expected,
        })
    }

    fn run(prepared: &mut Self::Prepared) -> Self::Output<'_> {
        let exec = compare_executor::factory::new(prepared.kit.clone());
        let hits = CompareExecutorServicePort::execute_program(
            &exec,
            &prepared.program,
            std::slice::from_ref(&prepared.relation),
        )
        .map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(hits.0.len())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        direct_match::verify_count(checks, "hit-count", *expected, actual);
    }
}

/// Exercise all remaining `CompareServicePort` and `CompareCompilerServicePort` contract methods.
pub(crate) fn verify_surface() -> Result<(), ReplayError> {
    let caps = FixtureProvider::for_source(b"").capabilities();
    let empty_plan = ExtractPlan {
        schemas: Vec::new(),
        clauses: Vec::new(),
    };
    let cc = compare_compiler::factory::new(
        ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
            ryo_plan::pattern_lower::factory::new(
                ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                Off,
            ),
            Off,
        ),
        Off,
    );
    let _prepared = CompareCompilerServicePort::prepare_extract_pack(&cc, &empty_plan, caps)
        .map_err(|err| ReplayError::new(err.to_string()))?;
    let svc = compare_factory::new(
        compiler::factory::new(Off),
        compare_compiler::factory::new(
            ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
                ryo_plan::pattern_lower::factory::new(
                    ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                    Off,
                ),
                Off,
            ),
            Off,
        ),
        compare_executor::factory::new(Off),
        Off,
    );
    let extract =
        CompareServicePort::compile_extract_with_capabilities(&svc, &[], caps, &empty_plan)
            .map_err(|err| ReplayError::new(err.to_string()))?;
    if CompareServicePort::extract_is_empty(&svc, &extract) != Flag::Raised {
        return Err(ReplayError::new("expected empty extract program"));
    }
    if !CompareServicePort::extract_relations(&svc, &extract).is_empty() {
        return Err(ReplayError::new("expected zero extract relations"));
    }
    let empty_rows: &[ExtractedRow] = &[];
    let sets = CompareServicePort::build_relation_sets(&svc, &extract, empty_rows)
        .map_err(|err| ReplayError::new(err.to_string()))?;
    if !sets.0.is_empty() {
        return Err(ReplayError::new("expected zero built relation sets"));
    }
    Ok(())
}
