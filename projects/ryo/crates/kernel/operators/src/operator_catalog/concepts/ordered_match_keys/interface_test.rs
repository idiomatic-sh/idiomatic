//! Verify ordering and duplicate errors of the selected merge.
use crate::operator_catalog::errors::OperatorFault;
#[test]
fn merge_keys_rejects_duplicate_orders_before_emitting_from_either_input() {
    use super::interface::OrderedMerge as _;
    use crate::operator_catalog::collections::operators::ordered_match::types::OrderedKey;
    let kit = instrumentation::recording::Recorder::default();
    let owner = crate::test_worker::kernels(kit.clone());
    let entry = |row: u32, order| OrderedKey {
        key: 7_i64,
        point: (order, row.into()),
    };
    let duplicate = [entry(0, 2), entry(1, 2)];
    let left = [entry(3, 1)];
    let right = [entry(4, 1), entry(5, 3)];
    let mut pairs = Vec::new();
    for (first, second) in [(&duplicate[..], &right[..]), (&left[..], &duplicate[..])] {
        assert_eq!(
            owner.merge_keys(first, second, |one, two| pairs.push((one, two))),
            Err(OperatorFault::DuplicateOrder)
        );
        assert_eq!(pairs, []);
    }
    owner
        .merge_keys(&left, &right, |one, two| pairs.push((one, two)))
        .unwrap();
    assert_eq!(pairs, [(3.into(), 5.into())]);
    let snapshot = kit.snapshot().expect("all three merges completed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::ordered_match_keys::service::merge_keys"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["Failed"], 2);
    assert_eq!(point.outcomes["Succeeded"], 1);
}
