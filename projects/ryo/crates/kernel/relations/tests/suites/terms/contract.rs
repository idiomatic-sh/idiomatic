//! Wire order and vocabulary ownership through the public query reader.
use instrumentation::Off;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::terms::interface::TermsServicePort as _;
use ryo_relations::terms::types::WordBlock;
use ryo_table::table::types::NameText;

#[test]
fn each_vocabulary_retains_its_wire_order_and_owner() {
    let terms = ryo_relations::factory::new(Off).catalog().terms();
    let blocks = [
        (WordBlock::Declaration, "defines"),
        (WordBlock::Parameter, "parameter"),
        (WordBlock::Value, "entry and sequence-element"),
        (WordBlock::Mapping, "mapping"),
        (WordBlock::Dependency, "package-dependency"),
        (WordBlock::Origin, "package-dependency"),
    ];
    let capture = include_str!("../../fixtures/terms/closed-vocabularies/expected.capture");
    assert_eq!(capture.lines().count(), blocks.len());
    for ((block, owner), line) in blocks.into_iter().zip(capture.lines()) {
        assert_eq!(terms.owner_of(block), NameText::from(owner));
        let expected = line
            .split_ascii_whitespace()
            .map(NameText::from)
            .collect::<Vec<_>>();
        assert_eq!(terms.words_of(block), expected);
    }
    assert_eq!(
        terms.owner_of(WordBlock::Unknown),
        NameText::from("an unknown value")
    );
    assert_eq!(
        terms.words_of(WordBlock::Unknown),
        Vec::<NameText<'_>>::new()
    );
}
