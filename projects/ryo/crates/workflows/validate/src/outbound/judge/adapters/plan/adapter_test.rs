//! Contract and forwarding proofs for the bound adapter.
use crate::outbound::check::fixtures::fake::NoopInstruments;
use crate::outbound::judge::fixtures::fake;
use crate::outbound::judge::interface::JudgeOutboundPort as _;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::run::types::StepCount;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::lower::errors::{PlanError, PlanLoweringError, UnknownKind};
use ryo_plan::lower::types::JudgedQuery;
use ryo_relations::description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName};
use ryo_replay::PointProbe;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryTrace, QueryView,
    RefusalMessage,
};
use ryo_table::table::types::ColumnName;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

#[test]
fn passes_contract() {
    let adapter = super::factory::new(fake::real_judge(), NoopInstruments);
    crate::outbound::judge::fixtures::contract::check(&adapter);
    let built =
        crate::outbound::judge::adapters::plan::factory::new(fake::real_judge(), NoopInstruments);
    crate::outbound::judge::fixtures::contract::check(&built);
}

fn demo_kinds() -> KindVocabularies {
    KindVocabularies(vec![KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("demo")),
        kinds: vec![KindWord::from(String::from("function_item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }])
}

fn refusal() -> CheckError {
    CheckError::Invalid {
        span: QuerySpan {
            start: ByteOffset::from(4_usize),
            end: ByteOffset::from(9_usize),
        },
        message: RefusalMessage::from(String::from("incompatible column type")),
    }
}

#[test]
fn judge_adapter_forwards_verdict() {
    let checked = fake::sample_checked_query();
    let kinds = demo_kinds();

    let typed_refusal = refusal();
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
    let point = PointProbe::new("validate.judge.plan");
    let answers = Mutex::new(VecDeque::from([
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
    ]));
    let calls = Arc::clone(&observed);
    let adapter = super::factory::new(
        move |query, vocabulary| {
            calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((query.clone(), vocabulary.clone()));
            answers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front()
                .expect("scripted judge response available")
        },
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
