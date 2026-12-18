//! Classify the captured cross-file emit step by its operator identity.
use crate::{corpus, programs, screening, worker};
use instrumentation::Off;
use ryo_engine::completeness::interface::CompletenessServicePort;
use ryo_engine::completeness::types::NamedPartial;
use ryo_engine::scan::errors::PartialCause;
use ryo_engine::scan::types::{PartialRead, PartialRelation};
use ryo_operators::completeness::interface::CompletenessServicePort as OperatorCompleteness;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, WorkerRule};
use ryo_programs::bind::interface::BindServicePort as _;
use ryo_programs::bind::types::{BindLanguage, BindRequest};
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::types::Count;

/// Verifies `CompletenessServicePort::collect_rule_partials` preserves layout partials and filters
/// declared named partials using an unmeasured policy instance.
fn verify_rule_partial_collection(word: &str) -> Result<(), ReplayError> {
    let programs = programs::build_engine_programs(word);
    let dict_svc = worker::dictionaries(Off);
    let mut words = dict_svc.seeded(ProgramSymbolsView::from(&programs).0);
    let linked = screening::bench_linked_language();
    let workers = [WorkerRule {
        rule: RuleOrdinal::from(0_u32),
        given: Vec::new(),
        binding: BindingNumber(Count::from(0_usize)),
        slice: BindingSlice::Ordinary,
    }];
    let bound = screening::build_binder(dict_svc.clone(), dict_svc).bind(
        &programs,
        BindRequest {
            language: BindLanguage::Claimed(&linked),
            bindings: &workers,
            kind_words: &[],
        },
        &mut words,
    );
    let layout_partial = PartialRead {
        relation: PartialRelation::Named(RelationName::from("layout".to_owned())),
        cause: PartialCause::from("layout partial".to_owned()),
        lacking: Missing::Any,
    };
    let unmatched_named = NamedPartial {
        relation: &RelationName::from("unrelated_named".to_owned()),
        partial: &PartialRead {
            relation: PartialRelation::Named(RelationName::from("unrelated_named".to_owned())),
            cause: PartialCause::from("unrelated".to_owned()),
            lacking: Missing::Any,
        },
    };
    let policy = ryo_engine::completeness::factory::new(Off);
    let collected = CompletenessServicePort::collect_rule_partials(
        &policy,
        &bound,
        BindingNumber(Count::from(0_usize)),
        std::slice::from_ref(&layout_partial),
        std::iter::once(unmatched_named),
    );
    if collected != [layout_partial] {
        return Err(ReplayError::new(
            "rule partial collection did not filter undeclared named partials",
        ));
    }
    Ok(())
}

/// Measure just the classification of the captured positive join.
pub(crate) struct CompletenessReplay;

impl CompletenessReplay {
    /// Bind the worker catalog and record only classification at the selected point.
    pub(crate) fn bind(
        kit: &RecordingKit,
    ) -> (
        impl OperatorCompleteness + use<>,
        impl OperatorCatalog + use<>,
    ) {
        let instruments = kit.at_point("engine.completeness.sensitivity_of");
        let policy = ryo_engine::completeness::factory::new(instruments);
        let operators = crate::graph::operators(kit.clone());
        (policy, operators)
    }
}

impl<P, O> ReplayCase<RecordingKit, (P, O)> for CompletenessReplay
where
    P: OperatorCompleteness + 'static,
    O: OperatorCatalog + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.completeness.sensitivity_of");
    type Prepared = (P, OperatorName);
    type Expected = bool;
    type Output<'a>
        = AbsenceSensitivity
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (policy, operators): (P, O),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        corpus::check_ops(
            capture,
            <Self as ReplayCase<RecordingKit, (P, O)>>::OPERATION,
            1,
        )?;
        let fixture = corpus::decode_capture(capture)?;
        let programs = programs::build_engine_programs(&fixture.present_word);
        let name = super::cross_file::closed_emit(&programs, &operators)?;
        verify_rule_partial_collection(&fixture.present_word)?;
        // The captured rule joins positive evidence only, so missing inputs cannot remove answers.
        Ok(Preparation {
            prepared: (policy, name),
            expected: true,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.sensitivity_of(state.1)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "completeness-positive-join",
            ((*expected) == (actual == AbsenceSensitivity::Monotonic))
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "expected monotonic={expected}, observed {actual:?}"
                    ))
                }),
        );
    }
}
