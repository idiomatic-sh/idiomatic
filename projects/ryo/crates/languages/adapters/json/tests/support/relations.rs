//! Expected fixture rows for every JSON relation fixture under `tests/fixtures/relations/`.

use super::contract::Expected;
use ryo_language::Relation;

/// Declares one fixture module by including its `expected.rs` file without `#[path]`.
macro_rules! fixture_module {
    ($name:ident, $rel_path:literal) => {
        pub(super) mod $name {
            include!($rel_path);
        }
    };
}

fixture_module!(comment, "../fixtures/relations/comment/expected.rs");
fixture_module!(entry, "../fixtures/relations/entry/expected.rs");
fixture_module!(mapping, "../fixtures/relations/mapping/expected.rs");
fixture_module!(
    semantic_child,
    "../fixtures/relations/semantic_child/expected.rs"
);
fixture_module!(
    semantic_syntax,
    "../fixtures/relations/semantic_syntax/expected.rs"
);
fixture_module!(
    sequence_element,
    "../fixtures/relations/sequence_element/expected.rs"
);
fixture_module!(
    source_location,
    "../fixtures/relations/source_location/expected.rs"
);
fixture_module!(
    string_literal,
    "../fixtures/relations/string_literal/expected.rs"
);
fixture_module!(
    syntax_child,
    "../fixtures/relations/syntax_child/expected.rs"
);
fixture_module!(
    syntax_error,
    "../fixtures/relations/syntax_error/expected.rs"
);
fixture_module!(syntax_tree, "../fixtures/relations/syntax_tree/expected.rs");

/// One catalog relation fixture: its `Relation`, input extension, and decoded expected rows.
pub(crate) struct RelationFixture {
    /// Catalog relation variant.
    pub(crate) relation: Relation,
    /// Input filename (`input.json` or `input.jsonc`).
    pub(crate) input_name: &'static str,
    /// Expected rows with relation folder name.
    pub(crate) expected: Expected,
}

/// Builds one `RelationFixture` entry.
fn fixture(relation: Relation, expected: Expected, input_name: &'static str) -> RelationFixture {
    RelationFixture {
        relation,
        input_name,
        expected,
    }
}

/// Typed expected rows for each member of this provider’s production collection.
pub(crate) fn item_fixtures() -> Vec<RelationFixture> {
    Vec::from([
        fixture(Relation::Comment, comment::expected(), "input.jsonc"),
        fixture(Relation::Entry, entry::expected(), "input.json"),
        fixture(Relation::Mapping, mapping::expected(), "input.json"),
        fixture(
            Relation::SequenceElement,
            sequence_element::expected(),
            "input.json",
        ),
        fixture(
            Relation::SourceLocation,
            source_location::expected(),
            "input.json",
        ),
        fixture(
            Relation::StringLiteral,
            string_literal::expected(),
            "input.json",
        ),
        fixture(
            Relation::SyntaxError,
            syntax_error::expected(),
            "input.json",
        ),
    ])
}

/// All catalog fixtures, including independently handled projections and readers.
pub(crate) fn catalog_fixtures() -> Vec<RelationFixture> {
    let mut cases = item_fixtures();
    cases.extend([
        fixture(
            Relation::SemanticChild,
            semantic_child::expected(),
            "input.json",
        ),
        fixture(
            Relation::SemanticSyntax,
            semantic_syntax::expected(),
            "input.json",
        ),
        fixture(
            Relation::SyntaxChild,
            syntax_child::expected(),
            "input.json",
        ),
        fixture(Relation::SyntaxTree, syntax_tree::expected(), "input.json"),
    ]);
    cases
}
