//! Contract and instrumentation proofs for `RefusalUnspannedAdapter`.
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::refusal::factory as refusal_factory;
use crate::outbound::refusal::interface::RefusalOutboundPort as _;
use crate::outbound::refusal::types::{Refusal, RefusalPoint};
use instrumentation::PointName;
use instrumentation::recording::Recorder;
use ryo_ryoql::{QueryView, RyoQlQuery};

#[test]
fn passes_contract_and_records_unspanned_outcome() {
    let adapter = super::factory::new(NoopInstruments);
    crate::outbound::refusal::fixtures::contract::check(&adapter);

    let built = refusal_factory::unspanned(NoopInstruments);
    crate::outbound::refusal::fixtures::contract::check(&built);

    let recorder = Recorder::default();
    let metered = super::factory::new(recorder.clone());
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
