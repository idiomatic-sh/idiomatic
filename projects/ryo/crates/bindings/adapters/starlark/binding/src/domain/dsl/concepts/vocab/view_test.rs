//! Behavioral proof for `VocabView` and `SyntaxDomainView`.

use super::super::ir_ids::types::StarAttr;
use super::types::{ScalarDomainKind, VocabLookup};
use super::view::{SyntaxDomainView, VocabView};
use ryo::query::select::{Property, SyntaxProperty};

#[test]
fn resolves_known_and_unknown_vocabulary_items() {
    assert_eq!(
        VocabView(StarAttr("static_name")).parse_fact_property(),
        Ok(Property::Fact(SyntaxProperty::StaticName))
    );
    assert_eq!(
        VocabView(StarAttr("nonexistent_prop")).lookup_fact_property(),
        VocabLookup::Unknown
    );
    assert_eq!(
        SyntaxDomainView(SyntaxProperty::ScopeId).domain(),
        ScalarDomainKind::Number
    );
}
