//! Contract and forwarding proofs for the bound adapter.

use crate::outbound::check::fixtures::fake::NoopInstruments;
use crate::outbound::judge::fixtures::contract::check as check_contract;
use crate::outbound::judge::fixtures::fake::{real_lower_service, sample_checked_query};
use crate::outbound::judge::interface::JudgeOutboundPort as _;
use ryo_operators::{LogicalProgram, OperatorFault, StepCount, StepNumber};
use ryo_plan::{
    lower::errors::PlanError,
    lower::interface::LowerServicePort,
    lower::types::{
        JudgedQuery, LowerRequest, Plan, PlanLoweringError, StepNodes, UnknownKind, WorkerRule,
    },
};
use ryo_relations::description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::{
    Attribution, ByteOffset, CheckError, CheckedQuery, QueryOrigin, QuerySourceId, QuerySpan,
    QueryTrace, QueryView, RefusalMessage,
};
use ryo_table::table::types::ColumnName;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Local mock of `ryo_plan::lower::interface::LowerServicePort` verifying forwarding and refusing `logical`/`lower`.
struct MockLower {
    /// Scripted responses returned by `judge`.
    answers: Mutex<VecDeque<Result<JudgedQuery, PlanError>>>,
    /// Captured `(CheckedQuery, KindVocabularies)` pairs handed to `judge`.
    observed: Arc<Mutex<Vec<(CheckedQuery, KindVocabularies)>>>,
}

impl LowerServicePort for MockLower {
    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((query.clone(), kinds.clone()));
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .expect("scripted judge response available")
    }

    fn logical<T>(
        &self,
        _plan: &Plan,
        _worker_rules: &[WorkerRule],
        _visit: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T,
    ) -> T {
        panic!("validate judge adapter must not build a logical program")
    }

    fn lower(&self, _request: LowerRequest<'_>) -> Plan {
        panic!("validate judge adapter must not lower packs")
    }
}

#[test]
fn passes_contract() {
    let adapter = super::factory::new(
        crate::factory::bind_judge(real_lower_service()),
        NoopInstruments,
    );
    check_contract(&adapter);
    let built = crate::outbound::judge::adapters::plan::factory::new(
        crate::factory::bind_judge(real_lower_service()),
        NoopInstruments,
    );
    check_contract(&built);
}

fn demo_kinds() -> KindVocabularies {
    KindVocabularies(vec![KindVocabulary {
        language: LanguageName::from(String::from("demo")),
        kinds: vec![KindWord::from(String::from("function_item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }])
}

#[test]
fn judge_adapter_forwards_verdict() {
    let checked = sample_checked_query();
    let kinds = demo_kinds();

    let typed_refusal = CheckError::Invalid {
        span: QuerySpan {
            start: ByteOffset::from(4_usize),
            end: ByteOffset::from(9_usize),
        },
        message: RefusalMessage::from(String::from("incompatible column type")),
    };
    let admission_span = QuerySpan {
        start: ByteOffset::from(7_usize),
        end: ByteOffset::from(12_usize),
    };
    let admission_origin = Attribution::Located(QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from("modules/helper.ryoql")),
        span: admission_span,
        trace: QueryTrace::from(Vec::new()),
    });

    let observed = Arc::new(Mutex::new(Vec::new()));
    let point = ryo_replay::PointProbe::new("validate.judge.plan");
    let adapter = super::factory::new(
        crate::factory::bind_judge(MockLower {
            answers: Mutex::new(
                vec![
                    Ok(JudgedQuery {
                        steps: StepCount::from(2_u64),
                        headings: vec![ColumnName::from(String::from("id"))],
                    }),
                    Ok(JudgedQuery {
                        steps: StepCount::from(7_u64),
                        headings: vec![
                            ColumnName::from(String::from("id")),
                            ColumnName::from(String::from("kind")),
                        ],
                    }),
                    Err(PlanError::Refused(typed_refusal.clone())),
                    Err(PlanError::Admission {
                        step: StepNumber::from(3_usize),
                        origin: admission_origin.clone(),
                        span: admission_span,
                        fault: OperatorFault::MissingInput,
                    }),
                    Err(PlanError::UnknownKind(UnknownKind {
                        word: KindWord::from(String::from("mystery_kind")),
                        languages: vec![LanguageName::from(String::from("demo"))],
                    })),
                    Err(PlanError::Unplanned(PlanLoweringError::UnnamedColumn)),
                    Err(PlanError::MissingEmit),
                ]
                .into(),
            ),
            observed: Arc::clone(&observed),
        }),
        point.worker(),
    );

    let first = point
        .verify_once(|| adapter.judge(&checked, &kinds))
        .expect("one measured judgment on the selected recorder")
        .expect("first verdict succeeds");
    assert_eq!(first.steps, StepCount::from(2_u64));
    assert_eq!(first.headings, vec![ColumnName::from(String::from("id"))]);

    let second = adapter
        .judge(&checked, &kinds)
        .expect("second verdict succeeds");
    assert_eq!(second.steps, StepCount::from(7_u64));
    assert_eq!(second.headings.len(), 2);

    let third = adapter.judge(&checked, &kinds);
    assert!(matches!(&third, Err(PlanError::Refused(error)) if *error == typed_refusal));

    let fourth = adapter.judge(&checked, &kinds);
    assert!(matches!(
        &fourth,
        Err(PlanError::Admission {
            step,
            origin,
            span,
            fault: OperatorFault::MissingInput,
        }) if *step == StepNumber::from(3_usize) && *origin == admission_origin && *span == admission_span
    ));

    let fifth = adapter.judge(&checked, &kinds);
    assert!(matches!(
        &fifth,
        Err(PlanError::UnknownKind(unknown)) if unknown.word.as_ref() == "mystery_kind"
    ));

    let sixth = adapter.judge(&checked, &kinds);
    assert!(matches!(
        &sixth,
        Err(PlanError::Unplanned(PlanLoweringError::UnnamedColumn))
    ));

    let seventh = adapter.judge(&checked, &kinds);
    assert!(matches!(&seventh, Err(PlanError::MissingEmit)));

    let seen = observed.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(seen.len(), 7);
    for (seen_checked, seen_kinds) in seen.iter() {
        assert_eq!(*seen_checked, checked);
        assert_eq!(*seen_kinds, kinds);
    }
}
