//! Exercise failure, retry, cached access, and first acquisition after file reset.
use crate::producer;
use crate::tables::Store;
use instrumentation::{Off, recording::Recorder};
use ryo_operators::fact_reader::{interface::FactReaderServicePort as _, types::FactSource};
use ryo_operators::fact_selection::{factory, interface::FactSelectionServicePort};
use ryo_operators::frame_owner::{self, interface::FrameOwnerServicePort as _};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use std::cell::OnceCell;

#[test]
fn retained_fill_ends_with_the_file() {
    let recorder = Recorder::default();
    check(&factory::new(
        recorder.clone(),
        ryo_operators::write_policy::factory::new,
    ));
    let snapshot = recorder.snapshot().unwrap();
    let fill = &snapshot.threads[&std::thread::current().id()].points["operators.fill"];
    assert_eq!(fill.calls, 3);
    assert_eq!(fill.counts["rows_out"], 4);
}

fn check<F>(selection: &F)
where
    F: FactSelectionServicePort,
{
    let mut work = producer::projection(Off, 4, false);
    let mut frame = frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        ryo_operators::write_policy::factory::new,
    );
    let shape = work.input.tables[0].shape().clone();
    let source = FactSource {
        program: &work.plan,
        relation: 0.into(),
        shape: &shape,
    };
    let refused = OperatorFault::Fill(String::from("relation provider refused").into());
    work.input.fail_next_fill = true;
    let slot = OnceCell::new();
    assert_eq!(
        F::Session::from((selection, frame.lend(), &mut work.input, &mut work.context))
            .read_fact(source, &slot)
            .err(),
        Some(refused.clone())
    );
    assert!(slot.get().is_none());
    for cached in [false, true] {
        work.input.fail_next_fill = cached;
        let fresh = OnceCell::new();
        let reader =
            F::Session::from((selection, frame.lend(), &mut work.input, &mut work.context))
                .read_fact(source, &fresh)
                .unwrap();
        assert_eq!(reader, fresh.get().unwrap().reader());
        assert_eq!(
            fresh.get().unwrap().rows_as_words(),
            [[0, 7], [1, 4], [2, 7], [3, 6]]
        );
        assert_eq!(work.input.fail_next_fill, cached);
        assert_eq!(
            F::Session::from((selection, frame.lend(), &mut work.input, &mut work.context))
                .read_fact(source, &fresh)
                .err(),
            Some(OperatorFault::WrongBinding)
        );
    }
    frame.ended();
    assert_eq!(
        F::Session::from((selection, frame.lend(), &mut work.input, &mut work.context))
            .read_fact(source, &slot)
            .err(),
        Some(refused)
    );
    assert!(slot.get().is_none());
}
