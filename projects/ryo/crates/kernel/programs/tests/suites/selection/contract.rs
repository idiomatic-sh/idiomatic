//! Public selection behavior.
use crate::fixtures;
use crate::recorder::Event;
use crate::recorder::Recorder;

#[test]
fn only_the_selected_graph_is_built() {
    let recorder = Recorder::default();
    let loader = fixtures::loader(recorder.clone());
    let log = recorder.snapshot();
    assert!(
        matches!(log.as_slice(),[Event::Enter(start),Event::Leave(end,counts)] if start==end && <&str>::from(*start)=="ryo_programs::selection::service::loader" && counts.is_empty())
    );
    let result = fixtures::load(&loader);
    assert_eq!(result.refused.len(), 1);
}
