//! Expected fixture rows for every TypeScript relation fixture under `tests/fixtures/relations/`.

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
    binding_read,
    "../fixtures/relations/binding_read/expected.rs"
);
fixture_module!(binding_use, "../fixtures/relations/binding_use/expected.rs");
fixture_module!(
    call_argument,
    "../fixtures/relations/call_argument/expected.rs"
);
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

/// All 35 catalog relations answered by TypeScript's walk paired with their expected fixture rows.
#[must_use = "returns all TypeScript catalog relation expectations"]
pub(super) fn catalog_fixtures() -> Vec<(Relation, &'static str, Expected)> {
    vec![
        (Relation::Annotates, "annotates", annotates::expected()),
        (Relation::Assigns, "assigns", assigns::expected()),
        (
            Relation::BindingRead,
            "binding_read",
            binding_read::expected(),
        ),
        (Relation::BindingUse, "binding_use", binding_use::expected()),
        (
            Relation::CallArgument,
            "call_argument",
            call_argument::expected(),
        ),
        (Relation::Comment, "comment", comment::expected()),
        (
            Relation::CompilerFeature,
            "compiler_feature",
            compiler_feature::expected(),
        ),
        (Relation::Decorates, "decorates", decorates::expected()),
        (Relation::Defines, "defines", defines::expected()),
        (Relation::Directive, "directive", directive::expected()),
        (
            Relation::ExpressionShape,
            "expression_shape",
            expression_shape::expected(),
        ),
        (Relation::FlowBlock, "flow_block", flow_block::expected()),
        (Relation::FlowEdge, "flow_edge", flow_edge::expected()),
        (Relation::FlowMember, "flow_member", flow_member::expected()),
        (Relation::FlowStep, "flow_step", flow_step::expected()),
        (Relation::Function, "function", function::expected()),
        (Relation::Inherits, "inherits", inherits::expected()),
        (
            Relation::NumericLiteral,
            "numeric_literal",
            numeric_literal::expected(),
        ),
        (Relation::Parameter, "parameter", parameter::expected()),
        (
            Relation::PatternChild,
            "pattern_child",
            pattern_child::expected(),
        ),
        (
            Relation::PatternParse,
            "pattern_parse",
            pattern_parse::expected(),
        ),
        (
            Relation::PatternSyntax,
            "pattern_syntax",
            pattern_syntax::expected(),
        ),
        (Relation::Reference, "reference", reference::expected()),
        (Relation::Resolves, "resolves", resolves::expected()),
        (Relation::Scope, "scope", scope::expected()),
        (
            Relation::SemanticChild,
            "semantic_child",
            semantic_child::expected(),
        ),
        (
            Relation::SemanticSyntax,
            "semantic_syntax",
            semantic_syntax::expected(),
        ),
        (
            Relation::SourceLocation,
            "source_location",
            source_location::expected(),
        ),
        (Relation::StaticCall, "static_call", static_call::expected()),
        (
            Relation::StaticImport,
            "static_import",
            static_import::expected(),
        ),
        (
            Relation::StringLiteral,
            "string_literal",
            string_literal::expected(),
        ),
        (
            Relation::SyntaxChild,
            "syntax_child",
            syntax_child::expected(),
        ),
        (
            Relation::SyntaxError,
            "syntax_error",
            syntax_error::expected(),
        ),
        (Relation::SyntaxTree, "syntax_tree", syntax_tree::expected()),
        (Relation::Visibility, "visibility", visibility::expected()),
    ]
}
