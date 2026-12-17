//! Expected fixture rows for every TypeScript relation fixture under `tests/fixtures/relations/`.

use super::contract::Expected;
use super::tables_fake::Expected as TypedExpected;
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
    binding_read,
    "../fixtures/relations/binding_read/expected.rs"
);
fixture_module!(binding_use, "../fixtures/relations/binding_use/expected.rs");
fixture_module!(
    call_argument,
    "../fixtures/relations/call_argument/expected.rs"
);
fixture_module!(embedded, "../fixtures/relations/embedded/expected.rs");
fixture_module!(comment, "../fixtures/relations/comment/expected.rs");
fixture_module!(
    compiler_feature,
    "../fixtures/relations/compiler_feature/expected.rs"
);
fixture_module!(decorates, "../fixtures/relations/decorates/expected.rs");
fixture_module!(defines, "../fixtures/relations/defines/expected.rs");
fixture_module!(directive, "../fixtures/relations/directive/expected.rs");
fixture_module!(
    expression_shape,
    "../fixtures/relations/expression_shape/expected.rs"
);
fixture_module!(flow_block, "../fixtures/relations/flow_block/expected.rs");
fixture_module!(flow_edge, "../fixtures/relations/flow_edge/expected.rs");
fixture_module!(flow_member, "../fixtures/relations/flow_member/expected.rs");
fixture_module!(flow_step, "../fixtures/relations/flow_step/expected.rs");
fixture_module!(function, "../fixtures/relations/function/expected.rs");
fixture_module!(inherits, "../fixtures/relations/inherits/expected.rs");
fixture_module!(
    numeric_literal,
    "../fixtures/relations/numeric_literal/expected.rs"
);
fixture_module!(parameter, "../fixtures/relations/parameter/expected.rs");
fixture_module!(
    pattern_child,
    "../fixtures/relations/pattern_child/expected.rs"
);
fixture_module!(
    pattern_parse,
    "../fixtures/relations/pattern_parse/expected.rs"
);
fixture_module!(
    pattern_syntax,
    "../fixtures/relations/pattern_syntax/expected.rs"
);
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
fixture_module!(invocation, "../fixtures/relations/invocation/expected.rs");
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

/// One oracle and its independently selected input folder.
pub(crate) struct RelationFixture {
    /// Relation under test.
    pub(crate) relation: Relation,
    /// Input folder relative to the relation fixtures.
    pub(crate) folder: &'static str,
    /// Independent expected records.
    pub(crate) expected: Expected,
}
/// Pair the typed catalog selector with its independently declared expected rows.
fn fixture(relation: Relation, expected: TypedExpected) -> RelationFixture {
    RelationFixture {
        relation,
        folder: expected.relation,
        expected: Expected::from((expected.relation, expected.rows)),
    }
}

/// Typed expected rows for each member of this provider’s production collection.
pub(crate) fn item_fixtures() -> Vec<RelationFixture> {
    Vec::from([
        fixture(Relation::Annotates, annotates::expected()),
        fixture(Relation::Assigns, assigns::expected()),
        fixture(Relation::BindingRead, binding_read::expected()),
        fixture(Relation::BindingUse, binding_use::expected()),
        fixture(Relation::CallArgument, call_argument::expected()),
        fixture(Relation::Comment, comment::expected()),
        fixture(Relation::CompilerFeature, compiler_feature::expected()),
        fixture(Relation::Decorates, decorates::expected()),
        fixture(Relation::Defines, defines::expected()),
        fixture(Relation::Directive, directive::expected()),
        fixture(Relation::ExpressionShape, expression_shape::expected()),
        fixture(Relation::FlowBlock, flow_block::expected()),
        fixture(Relation::FlowEdge, flow_edge::expected()),
        fixture(Relation::FlowMember, flow_member::expected()),
        fixture(Relation::FlowStep, flow_step::expected()),
        fixture(Relation::Function, function::expected()),
        fixture(Relation::Inherits, inherits::expected()),
        fixture(Relation::NumericLiteral, numeric_literal::expected()),
        fixture(Relation::Parameter, parameter::expected()),
        fixture(Relation::PatternChild, pattern_child::expected()),
        fixture(Relation::PatternParse, pattern_parse::expected()),
        fixture(Relation::PatternSyntax, pattern_syntax::expected()),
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

/// All catalog fixtures, including independently handled projections and readers.
pub(crate) fn catalog_fixtures() -> Vec<RelationFixture> {
    let mut cases = item_fixtures();
    cases.extend([
        RelationFixture {
            relation: Relation::Comment,
            folder: "embedded",
            expected: Expected::from(embedded::expected()),
        },
        fixture(Relation::SemanticChild, semantic_child::expected()),
        fixture(Relation::SemanticSyntax, semantic_syntax::expected()),
        fixture(Relation::SyntaxChild, syntax_child::expected()),
        RelationFixture {
            relation: Relation::SyntaxChild,
            folder: "invocation",
            expected: Expected::from(invocation::expected()),
        },
        fixture(Relation::SyntaxTree, syntax_tree::expected()),
    ]);
    cases
}

impl From<TypedExpected> for Expected {
    fn from(expected: TypedExpected) -> Self {
        Self::from((expected.relation, expected.rows))
    }
}
