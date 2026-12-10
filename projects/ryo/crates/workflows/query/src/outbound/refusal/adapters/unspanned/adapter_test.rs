//! Contract and instrumentation proofs for [`RefusalUnspannedAdapter`].

use super::adapter::RefusalUnspannedAdapter;
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::refusal::factory::unspanned as unspanned_factory;
use crate::outbound::refusal::fixtures::contract::check;
use crate::outbound::refusal::interface::RefusalPort as _;
use crate::outbound::refusal::types::{Refusal, RefusalPoint};
use instrumentation::PointName;
use instrumentation::recording::Recorder;
use ryo_ryoql::{QueryView, RyoQlQuery};

#[test]
fn passes_contract_and_records_unspanned_outcome() {
    let adapter = RefusalUnspannedAdapter::new(NoopInstruments);
    check(&adapter);

    let built = unspanned_factory(NoopInstruments);
    check(&built);

    let recorder = Recorder::default();
    let metered = RefusalUnspannedAdapter::new(recorder.clone());
    let query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select * from \"unknown\";\nemit rows subject id key(id);",
    ))
    .expect("valid query syntax");
    assert_eq!(metered.refusal(&query, &[]), Refusal::Unspanned);

    let snapshot = recorder.snapshot().expect("snapshot succeeds");
    let name: &str = PointName::from(RefusalPoint::Explain).into();
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread| thread.points.contains_key(name))
    );
}
