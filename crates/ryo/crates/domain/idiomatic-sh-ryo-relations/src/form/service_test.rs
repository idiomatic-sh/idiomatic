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
