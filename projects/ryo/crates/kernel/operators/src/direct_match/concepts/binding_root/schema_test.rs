//! Unit proofs for `binding_root::schema` conversions.

use super::schema::{BindingFilterSummaryMask, FilterSortKey, RootKindCheck};
use ryo_language::walk::concepts::syntax_tree::schema::BindingNodeFilter;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_EMPTY;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING;
use ryo_language::{Flag, KindBits};

#[test]
fn root_kind_check_distinguishes_single_and_multi_kinds() {
    assert_eq!(
        RootKindCheck::from([KindBits(7)].as_slice()),
        RootKindCheck::Single(KindBits(7))
    );
    match RootKindCheck::from([KindBits(2), KindBits(9)].as_slice()) {
        RootKindCheck::Mask(mask) => {
            assert_eq!(mask[KindBits(2)], Flag::Raised);
            assert_eq!(mask[KindBits(9)], Flag::Raised);
            assert_eq!(mask[KindBits(3)], Flag::Lowered);
        }
        RootKindCheck::Single(_) => panic!("expected Mask for two kinds"),
    }
}

#[test]
fn filter_sort_key_and_summary_mask_cover_all_filters() {
    assert!(
        FilterSortKey::from(BindingNodeFilter::WriteWithoutRead)
            < FilterSortKey::from(BindingNodeFilter::AllBindings)
    );
    assert_eq!(
        BindingFilterSummaryMask::from(BindingNodeFilter::ZeroRead).0,
        SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING
    );
    assert_eq!(
        BindingFilterSummaryMask::from(BindingNodeFilter::AllBindings).0,
        SEMANTIC_SUMMARY_EMPTY
    );
}
