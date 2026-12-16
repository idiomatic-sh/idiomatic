//! A writer loan attributes every success and refusal to its selected recorder.
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::writers::interface::WritersServicePort;
use crate::run::concepts::writers::service_test;
use crate::test_dispatch;
use crate::test_tables::Store;
use instrumentation::recording::{PointSnapshot, Recorder, Snapshot, ThreadSnapshot};
use std::collections::{BTreeMap, HashMap};

/// Compare a borrowed recorder with all completed calls, including attribution.
#[derive(Debug)]
struct Recording(Snapshot);

impl PartialEq<Recording> for Recorder {
    fn eq(&self, other: &Recording) -> bool {
        self.snapshot().as_ref() == Ok(&other.0)
    }
}

#[test]
fn finish_lazy_discards_only_partial_tables_and_preserves_the_write_fault() {
    let kit = Recorder::default();
    check(&super::super::super::factory::new(kit.clone()), &kit);
}

fn check(service: &impl WritersServicePort<Kit = Recorder>, kit: &Recorder) {
    let mut store = Store::<true>::default();
    let shape = test_dispatch::numeric_shape(1);
    assert_eq!(service.observer(), &Recording(Snapshot::default()));
    for written in [false, true] {
        for outcome in [Ok(()), Err(OperatorFault::DuplicateOrder)] {
            service_test::check_publication(
                service_test::output(service, &mut store, &shape, 1.into()),
                written,
                outcome,
            );
        }
    }
    let publication = PointSnapshot {
        calls: 4,
        counts: BTreeMap::new(),
        outcomes: BTreeMap::from([("Failed", 2), ("Succeeded", 2)]),
    };
    let thread = ThreadSnapshot {
        points: BTreeMap::from([(
            "ryo_operators::run::concepts::writers::service::finish_lazy",
            publication,
        )]),
    };
    let expected = Recording(Snapshot {
        threads: HashMap::from([(std::thread::current().id(), thread)]),
    });
    assert_eq!(service.observer(), &expected);
    assert_eq!(kit.snapshot(), Ok(expected.0));
}
