//! Form regression cases.
use crate::{Catalog as _, CatalogService, Expansions, NodeExtent, Relation, TreeCoverage};

#[test]
fn embedded_coverage_depends_on_language_expansions() {
    assert_eq!(
        CatalogService.effective_extent(NodeExtent::Embedded, Expansions::Excluded),
        NodeExtent::Own
    );
    assert_eq!(
        CatalogService.covers_own_tree_for(Relation::SemanticSyntax, Expansions::Excluded),
        TreeCoverage::OwnTree
    );
    assert_eq!(
        CatalogService.covers_own_tree_for(Relation::SemanticSyntax, Expansions::Included),
        TreeCoverage::NotOwnTree
    );
    assert_eq!(
        CatalogService.covers_own_tree_for(Relation::Function, Expansions::Excluded),
        TreeCoverage::NotOwnTree
    );
}

#[test]
fn optionality_changes_only_the_stored_flag() {
    use super::service::optionality_flag;
    use crate::{Flag, Optionality};
    assert_eq!(optionality_flag(Optionality::Optional), Flag::Raised);
    assert_eq!(optionality_flag(Optionality::Required), Flag::Lowered);
}

/// Each item's declared form determines its two effective coverage answers.
#[test]
fn own_tree_coverage_matches_every_declared_form_and_expansion() {
    use crate::{Catalog as _, CatalogService, Expansions, FactForm, NodeExtent, TreeCoverage};
    for &relation in CatalogService.all() {
        for expansions in [Expansions::Included, Expansions::Excluded] {
            let expected = match CatalogService.fact_form(relation) {
                FactForm::NodeTable(extent)
                    if CatalogService.effective_extent(extent, expansions) == NodeExtent::Own =>
                {
                    TreeCoverage::OwnTree
                }
                FactForm::NodeTable(_) | FactForm::Filled { .. } => TreeCoverage::NotOwnTree,
            };
            assert_eq!(
                CatalogService.covers_own_tree_for(relation, expansions),
                expected
            );
        }
    }
}

#[test]
fn relation_row_checks_reject_reordering_extra_cells_and_short_rows() {
    let expected = [1_u64, 2].map(ryo_table::CellWord::from);
    crate::cases::words(&expected, &expected);
    for invalid in [vec![2_u64, 1], vec![1, 2, 3], vec![1]] {
        let observed = invalid
            .into_iter()
            .map(ryo_table::CellWord::from)
            .collect::<Vec<_>>();
        let _failure = std::panic::catch_unwind(|| crate::cases::words(&observed, &expected))
            .expect_err("must reject a different cell sequence");
    }
}
