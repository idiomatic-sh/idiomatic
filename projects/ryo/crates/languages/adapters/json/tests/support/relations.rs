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
fn fixture(relation: Relation, input_name: &'static str, expected: Expected) -> RelationFixture {
    RelationFixture {
        relation,
        input_name,
        expected,
    }
}

/// Returns all 11 catalog relation fixtures for JSON.
#[must_use = "returns all 11 catalog relation fixtures for conformance testing"]
pub(crate) fn catalog_fixtures() -> Vec<RelationFixture> {
    vec![
        fixture(Relation::Comment, "input.jsonc", comment::expected()),
        fixture(Relation::Entry, "input.json", entry::expected()),
        fixture(Relation::Mapping, "input.json", mapping::expected()),
        fixture(
            Relation::SemanticChild,
            "input.json",
            semantic_child::expected(),
        ),
        fixture(
            Relation::SemanticSyntax,
            "input.json",
            semantic_syntax::expected(),
        ),
        fixture(
            Relation::SequenceElement,
            "input.json",
            sequence_element::expected(),
        ),
        fixture(
            Relation::SourceLocation,
            "input.json",
            source_location::expected(),
        ),
        fixture(
            Relation::StringLiteral,
            "input.json",
            string_literal::expected(),
        ),
        fixture(
            Relation::SyntaxChild,
            "input.json",
            syntax_child::expected(),
        ),
        fixture(
            Relation::SyntaxError,
            "input.json",
            syntax_error::expected(),
        ),
        fixture(Relation::SyntaxTree, "input.json", syntax_tree::expected()),
    ]
}
