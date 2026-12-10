//! Contract and instrumentation proofs for [`QueryHeadingsEmptyAdapter`].

use super::adapter::QueryHeadingsEmptyAdapter;
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::query_headings::factory::empty as empty_factory;
use crate::outbound::query_headings::fixtures::contract::check;
use crate::outbound::query_headings::interface::QueryHeadingsPort as _;
use crate::outbound::query_headings::types::QueryHeadingsPoint;
use instrumentation::PointName;
use instrumentation::recording::Recorder;
use ryo_ryoql::{QueryView, RyoQlQuery};

#[test]
fn passes_contract_and_records_resolve_point() {
    let adapter = QueryHeadingsEmptyAdapter::new(NoopInstruments);
    check(&adapter);

    let built = empty_factory(NoopInstruments);
    check(&built);

    let recorder = Recorder::default();
    let metered = QueryHeadingsEmptyAdapter::new(recorder.clone());
    let query = RyoQlQuery::try_from(QueryView::from(
        "let nodes = select id, kind from \"syntax-tree\";\nemit nodes subject id key(id);",
    ))
    .expect("valid query parses");
    assert_eq!(
        metered.headings(&query).expect("non-blank query succeeds"),
        Vec::new()
    );

    let snapshot = recorder.snapshot().expect("snapshot succeeds");
    let name: &str = PointName::from(QueryHeadingsPoint::Resolve).into();
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread| thread.points.contains_key(name))
    );
}
