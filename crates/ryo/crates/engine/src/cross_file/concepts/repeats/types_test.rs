//! Unit tests for `EvaluatedMemo` and `NodeReuseMemo` state initialization.

use super::types::{EvaluatedMemo, NodeReuseMemo, ReuseDeps, ReuseDisposition, ReuseToggle};
use instrumentation::Off;
use ryo_store::{ColumnPoolService, Store};
use ryo_table::Count;

type TestStore = Store<ColumnPoolService<Off>, Off>;

#[test]
fn node_reuse_memo_enables_only_for_multiple_requests() {
    let single = NodeReuseMemo::<TestStore>::new(Count::from(1_usize));
    assert_eq!(single.toggle, ReuseToggle::Disabled);
    let multi = NodeReuseMemo::<TestStore>::new(Count::from(2_usize));
    assert_eq!(multi.toggle, ReuseToggle::Enabled);

    let evaluated = EvaluatedMemo::<TestStore>::default();
    assert_eq!(evaluated.cells, Count::from(0_usize));
    assert_eq!(evaluated.hits, Count::from(0_usize));
    assert_eq!(ReuseDeps::NONE.disposition(), ReuseDisposition::Constant);
    assert_eq!(
        ReuseDeps::INVENTORY.disposition(),
        ReuseDisposition::InventoryOnly
    );
    let combined = ReuseDeps::HOST.union(ReuseDeps::INVENTORY);
    assert_eq!(combined.disposition(), ReuseDisposition::HostScoped);
    assert_eq!(
        combined.union(ReuseDeps::VARIABLE).disposition(),
        ReuseDisposition::Unreusable
    );
    assert_eq!(
        combined.union(ReuseDeps::RESTORED).disposition(),
        ReuseDisposition::Unreusable
    );
}
