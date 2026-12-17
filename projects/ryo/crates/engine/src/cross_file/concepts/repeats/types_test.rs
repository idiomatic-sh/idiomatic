//! Unit tests for `EvaluatedMemo` and `NodeReuseMemo` state initialization.

use super::types::{EvaluatedMemo, NodeReuseMemo, ReuseDeps, ReuseDisposition, ReuseToggle};
use crate::scan::service_test::fake_store::Store;
use ryo_table::table::types::Count;

type TestStore = Store;

#[test]
fn node_reuse_memo_enables_only_for_multiple_requests() {
    let single = NodeReuseMemo::<TestStore>::from(Count::from(1_usize));
    assert_eq!(single.toggle, ReuseToggle::Disabled);
    let multi = NodeReuseMemo::<TestStore>::from(Count::from(2_usize));
    assert_eq!(multi.toggle, ReuseToggle::Enabled);

    let evaluated = EvaluatedMemo::<TestStore>::default();
    assert_eq!(evaluated.cells, Count::from(0_usize));
    assert_eq!(evaluated.hits, Count::from(0_usize));
    assert_eq!(
        ReuseDisposition::from(ReuseDeps::NONE),
        ReuseDisposition::Constant
    );
    assert_eq!(
        ReuseDisposition::from(ReuseDeps::INVENTORY),
        ReuseDisposition::InventoryOnly
    );
    let combined = ReuseDeps::HOST | ReuseDeps::INVENTORY;
    assert_eq!(
        ReuseDisposition::from(combined),
        ReuseDisposition::HostScoped
    );
    assert_eq!(
        ReuseDisposition::from(combined | ReuseDeps::VARIABLE),
        ReuseDisposition::Unreusable
    );
    assert_eq!(
        ReuseDisposition::from(combined | ReuseDeps::RESTORED),
        ReuseDisposition::Unreusable
    );
}
