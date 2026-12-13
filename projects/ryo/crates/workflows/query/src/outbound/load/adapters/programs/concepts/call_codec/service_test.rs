//! Both pools preserve the number and order of calls.
use super::super::super::types::CallPool;
use super::super::super::types::CodecPrimitives;
use super::super::call_args_codec::service::CallArgsCodecService;
use super::super::operator_codec::service::OperatorCodecService;
use super::super::pack_wire::service::{PackWire as _, PackWireService};
use super::super::pack_wire::types::{WireBytes, WireWriter};
use super::service::{CallCodec as _, CallCodecService};
use ryo_operators::OperatorCall;

#[test]
fn preserves_the_call_pool_and_distinguishes_logical_and_prepared_spans() {
    let kit = instrumentation::recording::Recorder::default();
    let wire = PackWireService::new(kit.clone());
    let operators =
        OperatorCodecService::new(wire.clone(), ryo_relations::CatalogService, kit.clone());
    let arguments = CallArgsCodecService::new(
        CodecPrimitives {
            wire: wire.clone(),
            operators: operators.clone(),
        },
        kit.clone(),
    );
    let encoder = CallCodecService::new(wire.clone(), operators, arguments, kit.clone());
    let calls = [
        OperatorCall::Base(3_u32.into()),
        OperatorCall::Base(1_u32.into()),
    ];
    for pool in [CallPool::Prepared, CallPool::Catalog] {
        let mut writer = WireWriter::default();
        encoder.enc_calls(&mut writer, pool, &calls);
        assert_eq!(writer.bytes.0, [2, 3, 3, 3, 1]);
        let mut reader = wire.reader_new(WireBytes(&writer.bytes.0));
        let actual = wire
            .read_vec(&mut reader, |cur| encoder.dec_call(cur))
            .expect("operator calls");
        assert_eq!(actual, calls);
        assert_eq!(wire.finish_reader(&reader), Ok(()));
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
