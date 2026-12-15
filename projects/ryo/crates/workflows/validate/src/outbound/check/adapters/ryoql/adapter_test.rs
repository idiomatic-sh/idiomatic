//! Contract and forwarding proofs for the bound adapter.
use crate::outbound::check::fixtures::fake;
use crate::outbound::check::fixtures::fake::NoopInstruments;
use crate::outbound::check::interface::CheckOutboundPort as _;
use ryo_operators::OperatorName;
use ryo_relations::description::types::RelationName;
use ryo_replay::PointProbe;
use ryo_ryoql::{
    Attribution, ByteOffset, Check, CheckError, CheckedQuery, NamedRelationSchema, ParsedModules,
    QueryOrigin, QueryRequest, QuerySourceId, QuerySpan, QuerySummary, QueryTrace, QueryView,
    RefusalMessage, RyoQlQuery,
};
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Local mock of `ryo_ryoql::Check` capturing forwarded requests and returning scripted results.
struct MockCheck {
    /// Scripted responses to `check`.
    answers: Mutex<VecDeque<Result<CheckedQuery, CheckError>>>,
    /// Captured `QueryRequest` values passed to `check`.
    asked: Arc<Mutex<Vec<QueryRequest>>>,
    /// Scripted summary returned by `summary`.
    summary: Mutex<VecDeque<QuerySummary>>,
    /// Captured words passed to `locate`.
    located_words: Arc<Mutex<Vec<String>>>,
    /// Scripted attribution responses returned by `locate`.
    attributions: Mutex<VecDeque<Attribution>>,
}

impl Check for MockCheck {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .expect("scripted check response available")
    }

    fn check_parsed(
        &self,
        _request: QueryRequest,
        _modules: &ParsedModules,
    ) -> Result<CheckedQuery, CheckError> {
        panic!("validate check adapter must call check, not check_parsed")
    }

    fn locate(&self, _checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        self.located_words
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(<&str>::from(word).to_owned());
        self.attributions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .expect("scripted attribution available")
    }

    fn summary(&self, _checked: &CheckedQuery) -> QuerySummary {
        self.summary
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .expect("scripted summary available")
    }
}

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

#[test]
fn passes_contract() {
    let adapter = super::factory::new(fake::real_check_service(), NoopInstruments);
    crate::outbound::check::fixtures::contract::check(&adapter);
    let built = crate::outbound::check::adapters::ryoql::factory::new(
        fake::real_check_service(),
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
    let adapter = super::factory::new(
        MockCheck {
            answers: Mutex::new(
                vec![Ok(checked_fixture.clone()), Err(expected_refusal.clone())].into(),
            ),
            asked: Arc::clone(&asked),
            summary: Mutex::new(
                vec![QuerySummary {
                    relations: vec![
                        RelationName::from(String::from("declared")),
                        RelationName::from(String::from("syntax-tree")),
                    ],
                    operators: vec![OperatorName::Select, OperatorName::Project],
                }]
                .into(),
            ),
            located_words: Arc::clone(&located_words),
            attributions: Mutex::new(vec![expected_origin.clone(), Attribution::Unlocated].into()),
        },
        point.worker(),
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
