//! Unit tests for `SourceWords` and `IdentifierTest`.
use super::interface::SourceWordsServicePort as IdentifierTest;
use super::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{DeclaredColumn, Spelling, WordForm};
use ryo_relations::catalog::types::NameRef;
use ryo_table::table::types::NameText;

struct AlphaIdentifier;

impl IdentifierTest for AlphaIdentifier {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            let spelling: &str = (*text).into();
            *slot = if spelling.bytes().all(|byte| byte.is_ascii_alphabetic())
                && !spelling.is_empty()
            {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

#[test]
fn source_words_formats_and_classifies() {
    static TESTER: AlphaIdentifier = AlphaIdentifier;
    static COLUMNS: &[DeclaredColumn] = &[DeclaredColumn {
        relation: NameRef::literal("defines"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    }];

    let declared = SourceWords::Declared {
        identifier: |texts, out| TESTER.classify(texts, out),
        columns: COLUMNS,
    };
    let undeclared = SourceWords::Undeclared;

    assert!(
        format!("{declared:?}").contains("Declared"),
        "Declared debug includes variant name"
    );
    assert_eq!(
        format!("{undeclared:?}"),
        "Undeclared",
        "Undeclared debug prints variant name"
    );

    if let SourceWords::Declared {
        identifier,
        columns,
    } = declared
    {
        assert_eq!(columns.len(), 1_usize, "preserves declared columns");
        let mut forms = [WordForm::NotIdentifier; 2];
        identifier(
            &[NameText::from("alpha"), NameText::from("123")],
            &mut forms,
        );
        assert_eq!(
            forms,
            [WordForm::Identifier, WordForm::NotIdentifier],
            "IdentifierTest classifies identifiers and non-identifiers"
        );
    }
}
