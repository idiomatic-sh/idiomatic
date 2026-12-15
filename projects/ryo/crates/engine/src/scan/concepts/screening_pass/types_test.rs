//! Unit tests for `ScreenedFile` and `ScreenedRule`.

use super::types::{ScreenedFile, ScreenedRule};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::screen::types::Verdict;
use ryo_table::table::types::Count;

#[test]
fn screened_file_preserves_input_order() {
    let items = vec![
        ScreenedRule {
            binding: BindingPlace(Count::from(2_usize)),
            verdict: Verdict::Skip,
        },
        ScreenedRule {
            binding: BindingPlace(Count::from(0_usize)),
            verdict: Verdict::Run,
        },
    ];
    let screened = ScreenedFile::from(items.clone());
    assert_eq!(screened.as_ref(), items.as_slice());
}
