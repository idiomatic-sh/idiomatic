//! Expected fixture rows for every Go relation fixture under `tests/fixtures/relations/`.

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
    call_argument,
    "../fixtures/relations/call_argument/expected.rs"
);
fixture_module!(comment, "../fixtures/relations/comment/expected.rs");
fixture_module!(defines, "../fixtures/relations/defines/expected.rs");
fixture_module!(directive, "../fixtures/relations/directive/expected.rs");
fixture_module!(entry, "../fixtures/relations/entry/expected.rs");
fixture_module!(function, "../fixtures/relations/function/expected.rs");
fixture_module!(inherits, "../fixtures/relations/inherits/expected.rs");
fixture_module!(mapping, "../fixtures/relations/mapping/expected.rs");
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

fixture_module!(fields, "../fixtures/relations/fields/expected.rs");
fixture_module!(
    scope_lookup,
    "../fixtures/relations/scope_lookup/expected.rs"
);
fixture_module!(
    signature_lookup,
    "../fixtures/relations/signature_lookup/expected.rs"
);
fixture_module!(spec_lookup, "../fixtures/relations/spec_lookup/expected.rs");
fixture_module!(
    string_token,
    "../fixtures/relations/string_token/expected.rs"
);

/// The independent answer for each single-lookup input.
pub(super) fn lookup_expected(relation: Relation, file: &str) -> Option<Expected> {
    match (relation, file) {
        (Relation::Defines, "fields/input.go") => Some(fields::expected()),
        (Relation::Scope, "scope_lookup/input.go") => Some(scope_lookup::expected()),
        (Relation::Function, "signature_lookup/input.go") => Some(signature_lookup::expected()),
        (Relation::Resolves, "spec_lookup/input.go") => Some(spec_lookup::expected()),
        (Relation::StringLiteral, "string_token/input.go") => Some(string_token::expected()),
        _ => None,
    }
}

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

/// Typed expected rows for each member of this provider’s production collection.
pub(crate) fn item_fixtures() -> Vec<RelationFixture> {
    Vec::from([
        fixture(Relation::Annotates, annotates::expected()),
        fixture(Relation::Assigns, assigns::expected()),
        fixture(Relation::CallArgument, call_argument::expected()),
        fixture(Relation::Comment, comment::expected()),
        fixture(Relation::Defines, defines::expected()),
        fixture(Relation::Directive, directive::expected()),
        fixture(Relation::Entry, entry::expected()),
        fixture(Relation::Function, function::expected()),
        fixture(Relation::Inherits, inherits::expected()),
        fixture(Relation::Mapping, mapping::expected()),
        fixture(Relation::Parameter, parameter::expected()),
        fixture(Relation::Reference, reference::expected()),
        fixture(Relation::Resolves, resolves::expected()),
        fixture(Relation::Scope, scope::expected()),
        fixture(Relation::SourceLocation, source_location::expected()),
        fixture(Relation::StaticCall, static_call::expected()),
        fixture(Relation::StaticImport, static_import::expected()),
        fixture(Relation::StringLiteral, string_literal::expected()),
        fixture(Relation::SyntaxError, syntax_error::expected()),
    ])
}

/// All catalog fixtures, including independently handled projections and readers.
pub(crate) fn catalog_fixtures() -> Vec<RelationFixture> {
    let mut cases = item_fixtures();
    cases.extend([
        fixture(Relation::SemanticChild, semantic_child::expected()),
        fixture(Relation::SemanticSyntax, semantic_syntax::expected()),
        fixture(Relation::SyntaxChild, syntax_child::expected()),
        fixture(Relation::SyntaxTree, syntax_tree::expected()),
    ]);
    cases
}
