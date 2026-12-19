//! Expected fixture rows for every Rust relation fixture under `tests/fixtures/relations/`.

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

fixture_module!(annotates, "../fixtures/relations/annotates/expected.rs");
fixture_module!(assigns, "../fixtures/relations/assigns/expected.rs");
fixture_module!(
    attribute_path,
    "../fixtures/relations/attribute_path/expected.rs"
);
fixture_module!(
    call_argument,
    "../fixtures/relations/call_argument/expected.rs"
);
fixture_module!(comment, "../fixtures/relations/comment/expected.rs");
fixture_module!(decorates, "../fixtures/relations/decorates/expected.rs");
fixture_module!(
    extern_crate,
    "../fixtures/relations/extern_crate/expected.rs"
);
fixture_module!(defines, "../fixtures/relations/defines/expected.rs");
fixture_module!(
    expression_shape,
    "../fixtures/relations/expression_shape/expected.rs"
);
fixture_module!(function, "../fixtures/relations/function/expected.rs");
fixture_module!(inherits, "../fixtures/relations/inherits/expected.rs");
fixture_module!(mention, "../fixtures/relations/mention/expected.rs");
fixture_module!(
    numeric_literal,
    "../fixtures/relations/numeric_literal/expected.rs"
);
fixture_module!(parameter, "../fixtures/relations/parameter/expected.rs");
fixture_module!(reference, "../fixtures/relations/reference/expected.rs");
fixture_module!(resolves, "../fixtures/relations/resolves/expected.rs");
fixture_module!(scope, "../fixtures/relations/scope/expected.rs");
fixture_module!(
    semantic_child,
    "../fixtures/relations/semantic_child/expected.rs"
);
fixture_module!(
    semantic_syntax,
    "../fixtures/relations/semantic_syntax/expected.rs"
);
fixture_module!(
    source_location,
    "../fixtures/relations/source_location/expected.rs"
);
fixture_module!(static_call, "../fixtures/relations/static_call/expected.rs");
fixture_module!(
    static_import,
    "../fixtures/relations/static_import/expected.rs"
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
fixture_module!(visibility, "../fixtures/relations/visibility/expected.rs");

/// One catalog relation fixture: its `Relation` and decoded expected rows.
pub(crate) struct RelationFixture {
    /// Catalog relation variant.
    pub(crate) relation: Relation,
    /// Expected rows with relation folder name.
    pub(crate) expected: Expected,
}

/// Builds one `RelationFixture` entry.
fn fixture(relation: Relation, expected: Expected) -> RelationFixture {
    RelationFixture { relation, expected }
}

/// Typed reference fixtures for the collection's production items.
pub(crate) fn item_fixtures() -> Vec<RelationFixture> {
    Vec::from([
        fixture(Relation::Annotates, annotates::expected()),
        fixture(Relation::Assigns, assigns::expected()),
        fixture(Relation::AttributePath, attribute_path::expected()),
        fixture(Relation::CallArgument, call_argument::expected()),
        fixture(Relation::Comment, comment::expected()),
        fixture(Relation::Decorates, decorates::expected()),
        fixture(Relation::Defines, defines::expected()),
        fixture(Relation::ExpressionShape, expression_shape::expected()),
        fixture(Relation::Function, function::expected()),
        fixture(Relation::Inherits, inherits::expected()),
        fixture(Relation::NumericLiteral, numeric_literal::expected()),
        fixture(Relation::Parameter, parameter::expected()),
        fixture(Relation::Reference, reference::expected()),
        fixture(Relation::Resolves, resolves::expected()),
        fixture(Relation::Scope, scope::expected()),
        fixture(Relation::StaticCall, static_call::expected()),
        fixture(Relation::SourceLocation, source_location::expected()),
        fixture(Relation::StaticImport, static_import::expected()),
        fixture(Relation::StringLiteral, string_literal::expected()),
        fixture(Relation::SyntaxError, syntax_error::expected()),
        fixture(Relation::Visibility, visibility::expected()),
    ])
}

/// Returns all catalog fixtures, including native tree projections and the source-location reader.
pub(crate) fn catalog_fixtures() -> Vec<RelationFixture> {
    let mut fixtures = item_fixtures();
    fixtures.extend([
        fixture(Relation::SemanticChild, semantic_child::expected()),
        fixture(Relation::SemanticSyntax, semantic_syntax::expected()),
        fixture(Relation::SyntaxChild, syntax_child::expected()),
        fixture(Relation::SyntaxTree, syntax_tree::expected()),
    ]);
    fixtures
}

/// Returns expected decoded rows for Rust's named `mention` relation fixture.
#[must_use = "returns expected rows for the mention named relation fixture"]
pub(crate) fn mention_expected() -> Expected {
    mention::expected()
}

/// One declaration with different shared and Rust names.
pub(crate) fn extern_crate_expected() -> Expected {
    extern_crate::expected()
}
