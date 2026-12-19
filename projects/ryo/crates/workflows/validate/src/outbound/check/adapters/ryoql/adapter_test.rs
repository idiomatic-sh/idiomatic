//! Contract and forwarding proofs for the bound adapter.
use crate::outbound::check::fixtures::fake;
use crate::outbound::check::fixtures::fake::NoopInstruments;
use crate::outbound::check::interface::CheckOutboundPort;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_relations::description::types::RelationName;
use ryo_replay::PointProbe;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort as _;
use ryo_ryoql::check::types::{CheckedQuery, NamedRelationSchema, QueryRequest, QuerySummary};
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryTrace, QueryView,
    RefusalMessage,
};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Builds two unequal named declarations sharing the same relation name.
fn duplicate_named_declarations() -> Vec<NamedRelationSchema> {
    let first = NamedRelationSchema {
        name: RelationName::from(String::from("declared")),
        columns: vec![
            ShapeColumn {
                name: ColumnName::from(String::from("site")),
                kind: CellKind::Span,
            },
            ShapeColumn {
                name: ColumnName::from(String::from("file")),
                kind: CellKind::File,
            },
        ],
    };
    let second = NamedRelationSchema {
        name: RelationName::from(String::from("declared")),
        columns: vec![ShapeColumn {
            name: ColumnName::from(String::from("count")),
            kind: CellKind::Number,
        }],
    };
    vec![first, second]
}

/// Builds a scripted check adapter capturing requests and located words.
fn scripted_adapter(
    point: &PointProbe,
    answers: VecDeque<Result<CheckedQuery, CheckError>>,
    summaries: VecDeque<QuerySummary>,
    attributions: VecDeque<Attribution>,
    asked: &Arc<Mutex<Vec<QueryRequest>>>,
    located_words: &Arc<Mutex<Vec<String>>>,
) -> impl CheckOutboundPort {
    let answers = Mutex::new(answers);
    let summaries = Mutex::new(summaries);
    let attributions = Mutex::new(attributions);
    let check_asked = Arc::clone(asked);
    let recorded_words = Arc::clone(located_words);
    super::factory::new(
        move |request| {
            check_asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            answers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front()
                .expect("scripted check response available")
        },
        move |_| {
            summaries
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front()
                .expect("scripted summary available")
        },
        move |_, word| {
            recorded_words
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(<&str>::from(word).to_owned());
            attributions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front()
                .expect("scripted attribution available")
        },
        point.worker(),
    )
}

#[test]
fn passes_contract() {
    let adapter = super::factory::new(
        fake::real_check_run(),
        fake::real_check_summary(),
        fake::real_check_locate(),
        NoopInstruments,
    );
    crate::outbound::check::fixtures::contract::check(&adapter);
    let built = crate::outbound::check::adapters::ryoql::factory::new(
        fake::real_check_run(),
        fake::real_check_summary(),
        fake::real_check_locate(),
        NoopInstruments,
    );
    crate::outbound::check::fixtures::contract::check(&built);
}

#[test]
fn check_adapter_forwards_request_and_attribution() {
    let valid_text = RyoQlQuery::try_from(QueryView::from(
        "let nodes = select id, kind from \"syntax-tree\";\nemit nodes subject id key(id);",
    ))
    .expect("valid query text");
    let checked_fixture = fake::real_check_service()
        .check(QueryRequest {
            text: valid_text.clone(),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("real check builds CheckedQuery");
    let expected_refusal = CheckError::ObservationInputs {
        message: RefusalMessage::from(String::from("duplicate observation")),
    };
    let expected_origin = Attribution::Located(QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from("rules/check.ryoql")),
        span: QuerySpan {
            start: ByteOffset::from(10_usize),
            end: ByteOffset::from(24_usize),
        },
        trace: QueryTrace::from(Vec::new()),
    });

    let asked = Arc::new(Mutex::new(Vec::new()));
    let located_words = Arc::new(Mutex::new(Vec::new()));
    let point = PointProbe::new("validate.check.ryoql");
    let adapter = scripted_adapter(
        &point,
        VecDeque::from([Ok(checked_fixture.clone()), Err(expected_refusal.clone())]),
        VecDeque::from([QuerySummary {
            relations: vec![
                RelationName::from(String::from("declared")),
                RelationName::from(String::from("syntax-tree")),
            ],
            operators: vec![OperatorName::Select, OperatorName::Project],
        }]),
        VecDeque::from([expected_origin.clone(), Attribution::Unlocated]),
        &asked,
        &located_words,
    );

    let named = duplicate_named_declarations();
    let request = QueryRequest {
        text: valid_text,
        hosted: Vec::new(),
        observations: Vec::new(),
        named: named.clone(),
    };

    let checked = point
        .verify_once(|| adapter.check(request.clone()))
        .expect("one measured check on the selected recorder")
        .expect("adapter forwards check success");
    assert_eq!(checked, checked_fixture);
    assert_eq!(
        adapter
            .check(request)
            .expect_err("adapter forwards check refusal"),
        expected_refusal
    );

    let captured = asked.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(captured.len(), 2);
    assert_eq!(captured[0].named, named);
    drop(captured);

    let summary = adapter.summary(&checked);
    assert_eq!(
        summary.relations,
        vec![
            RelationName::from(String::from("declared")),
            RelationName::from(String::from("syntax-tree")),
        ]
    );
    assert_eq!(
        summary.operators,
        vec![OperatorName::Select, OperatorName::Project]
    );

    assert_eq!(
        adapter.locate(&checked, QueryView::from("bogus_kind")),
        expected_origin
    );
    assert_eq!(
        adapter.locate(&checked, QueryView::from("other_kind")),
        Attribution::Unlocated
    );
    assert_eq!(
        *located_words.lock().unwrap_or_else(PoisonError::into_inner),
        vec![String::from("bogus_kind"), String::from("other_kind")]
    );
}
