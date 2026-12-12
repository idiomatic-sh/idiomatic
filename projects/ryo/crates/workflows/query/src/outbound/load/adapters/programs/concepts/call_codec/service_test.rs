//! Both pools preserve the number and order of calls.
use super::super::super::types::CallPool;
use super::super::pack_wire::types::WireWriter;
use super::service::CallEncoder;
use ryo_operators::OperatorCall;
#[test]
fn preserves_the_call_pool_and_distinguishes_logical_and_prepared_spans() {
    let kit = instrumentation::recording::Recorder::default();
    let encoder = CallEncoder::new(kit.clone());
    let calls = [
        OperatorCall::Base(3_u32.into()),
        OperatorCall::Base(1_u32.into()),
    ];
    for pool in [CallPool::Prepared, CallPool::Catalog] {
        let mut writer = WireWriter::default();
        encoder.enc_calls(&mut writer, pool, &calls);
        assert_eq!(writer.bytes.0, [2, 3, 3, 3, 1]);
    }
    let snapshot = kit.snapshot().expect("closed pool spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    for name in [
        "ryo_query::outbound::load::adapters::programs::concepts::call_codec::service::enc_prepared_calls",
        "ryo_query::outbound::load::adapters::programs::concepts::call_codec::service::enc_catalog_calls",
    ] {
        assert_eq!(points[name].calls, 1);
    }
}
