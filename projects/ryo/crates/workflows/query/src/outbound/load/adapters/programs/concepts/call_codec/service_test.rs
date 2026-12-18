//! Both pools preserve the number and order of calls.

use super::super::super::types::CallPool;
use super::super::call_args_codec::factory as call_args_codec_factory;
use super::super::operator_codec::factory as operator_codec_factory;
use super::super::pack_wire::factory as pack_wire_factory;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::factory;
use super::interface::CallCodecServicePort;
use crate::outbound::load::fixtures::fake;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::operator_catalog::types::OperatorCall;

/// Verify the [`CallCodecServicePort`] contract against any conforming implementation.
fn check(codec: &impl CallCodecServicePort, wire: &impl PackWireServicePort) {
    let calls = [
        OperatorCall::Base(3_u32.into()),
        OperatorCall::Base(1_u32.into()),
    ];
    for pool in [CallPool::Prepared, CallPool::Catalog] {
        let mut encoded = WireOwnedBytes::default();
        codec.enc_calls(&mut encoded, pool, &calls);
        assert_eq!(encoded.0, [2, 3, 3, 3, 1]);
        let mut unread = WireBytes(&encoded.0);
        let header = wire.read_vec_header(&mut unread).expect("call count");
        let mut actual = Vec::with_capacity(header.capacity);
        for _ in 0..header.len {
            actual.push(codec.dec_call(&mut unread).expect("operator call"));
        }
        assert_eq!(actual, calls);
        assert_eq!(wire.check_exhausted(unread), Ok(()));
    }
}

#[test]
fn preserves_the_call_pool_and_distinguishes_logical_and_prepared_spans() {
    let kit = Recorder::default();
    let wire = pack_wire_factory::new(kit.clone());
    let operators =
        operator_codec_factory::new(wire.clone(), fake::shared_catalog(Off), kit.clone());
    let arguments = call_args_codec_factory::new(wire.clone(), operators.clone(), kit.clone());
    let codec = factory::new(wire.clone(), operators, arguments, kit.clone());
    check(&codec, &wire);
    let snapshot = kit.snapshot().expect("closed pool spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    for name in [
        "ryo_query::outbound::load::adapters::programs::concepts::call_codec::service::enc_prepared_calls",
        "ryo_query::outbound::load::adapters::programs::concepts::call_codec::service::enc_catalog_calls",
    ] {
        assert_eq!(points[name].calls, 1);
    }
}
