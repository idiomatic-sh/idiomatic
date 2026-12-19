//! Expected fixture rows for every Python relation fixture under `tests/fixtures/relations/`.

use super::contract::{Expected, Reading};
use super::tables_fake::Expected as TypedExpected;
use ryo_language::Relation;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;

/// Declares one fixture module by including its `expected.rs` file without `#[path]`.
macro_rules! fixture_module {
    ($name:ident, $rel_path:literal) => {
        pub(super) mod $name {
            include!($rel_path);
        }
    };
}

fixture_module!(format_specs, "../fixtures/format_specs/expected.rs");
fixture_module!(callee_category, "../fixtures/callee_category/expected.rs");
fixture_module!(terminal_branch, "../fixtures/terminal_branch/expected.rs");
fixture_module!(number_keys, "../fixtures/number_keys/expected.rs");
fixture_module!(percent, "../fixtures/percent/expected.rs");
fixture_module!(mutations, "../fixtures/mutations/expected.rs");
fixture_module!(semantic_diagnostics, "../fixtures/diagnostics/expected.rs");
fixture_module!(python37, "../fixtures/python37/expected.rs");
fixture_module!(annotates, "../fixtures/relations/annotates/expected.rs");
fixture_module!(
    annotation_evaluation,
    "../fixtures/relations/annotation_evaluation/expected.rs"
);
fixture_module!(assigns, "../fixtures/relations/assigns/expected.rs");
fixture_module!(
    binding_event,
    "../fixtures/relations/binding_event/expected.rs"
);
fixture_module!(
    binding_read,
    "../fixtures/relations/binding_read/expected.rs"
);
fixture_module!(
    binding_resolution,
    "../fixtures/relations/binding_resolution/expected.rs"
);
fixture_module!(
    binding_shadow,
    "../fixtures/relations/binding_shadow/expected.rs"
);
fixture_module!(binding_use, "../fixtures/relations/binding_use/expected.rs");
fixture_module!(
    brace_format_field,
    "../fixtures/relations/brace_format_field/expected.rs"
);
fixture_module!(
    brace_format_parse,
    "../fixtures/relations/brace_format_parse/expected.rs"
);
fixture_module!(
    bytes_literal,
    "../fixtures/relations/bytes_literal/expected.rs"
);
fixture_module!(
    call_argument,
    "../fixtures/relations/call_argument/expected.rs"
);
fixture_module!(comment, "../fixtures/relations/comment/expected.rs");
fixture_module!(
    compiler_feature,
    "../fixtures/relations/compiler_feature/expected.rs"
);
fixture_module!(
    constant_key,
    "../fixtures/relations/constant_key/expected.rs"
);
fixture_module!(decorates, "../fixtures/relations/decorates/expected.rs");
fixture_module!(defines, "../fixtures/relations/defines/expected.rs");
fixture_module!(
    embedded_expression,
    "../fixtures/relations/embedded_expression/expected.rs"
);
fixture_module!(
    expression_shape,
    "../fixtures/relations/expression_shape/expected.rs"
);
fixture_module!(
    expression_type,
    "../fixtures/relations/expression_type/expected.rs"
);
fixture_module!(
    format_field,
    "../fixtures/relations/format_field/expected.rs"
);
fixture_module!(
    format_parse,
    "../fixtures/relations/format_parse/expected.rs"
);
fixture_module!(
    format_specification,
    "../fixtures/relations/format_specification/expected.rs"
);
fixture_module!(function, "../fixtures/relations/function/expected.rs");
fixture_module!(
    function_terminal,
    "../fixtures/relations/function_terminal/expected.rs"
);
fixture_module!(identifier, "../fixtures/relations/identifier/expected.rs");
fixture_module!(
    implicit_symbol,
    "../fixtures/relations/implicit_symbol/expected.rs"
);
fixture_module!(
    indent_region,
    "../fixtures/relations/indent_region/expected.rs"
);
fixture_module!(inherits, "../fixtures/relations/inherits/expected.rs");
fixture_module!(
    interpolated_string_literal,
    "../fixtures/relations/interpolated_string_literal/expected.rs"
);
fixture_module!(
    language_target,
    "../fixtures/relations/language_target/expected.rs"
);
fixture_module!(
    literal_expression_parse,
    "../fixtures/relations/literal_expression_parse/expected.rs"
);
fixture_module!(
    literal_properties,
    "../fixtures/relations/literal_properties/expected.rs"
);
fixture_module!(
    lookup_scope,
    "../fixtures/relations/lookup_scope/expected.rs"
);
fixture_module!(
    numeric_literal,
    "../fixtures/relations/numeric_literal/expected.rs"
);
fixture_module!(parameter, "../fixtures/relations/parameter/expected.rs");
fixture_module!(
    qualified_name,
    "../fixtures/relations/qualified_name/expected.rs"
);
fixture_module!(
    raw_format_field,
    "../fixtures/relations/raw_format_field/expected.rs"
);
fixture_module!(
    raw_format_segment,
    "../fixtures/relations/raw_format_segment/expected.rs"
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
fixture_module!(
    standard_library_import,
    "../fixtures/relations/standard_library_import/expected.rs"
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
fixture_module!(token_link, "../fixtures/relations/token_link/expected.rs");

/// One catalog relation fixture: its `Relation` and decoded expected rows.
pub(crate) struct RelationFixture {
    /// Catalog relation variant.
    pub(crate) relation: Relation,
    /// Expected rows with relation folder name.
    pub(crate) expected: Expected,
}

/// Builds one `RelationFixture` entry.
fn fixture(relation: Relation, expected: TypedExpected) -> RelationFixture {
    let answer = if matches!(
        relation,
        Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SyntaxTree
            | Relation::SyntaxChild
    ) {
        None
    } else {
        Some(FactAnswer::Answered(all_columns_extent(relation)))
    };
    RelationFixture {
        relation,
        expected: Expected {
            relation: expected.relation,
            reading: Reading {
                rows: expected.rows,
                answer,
            },
        },
    }
}

/// Typed expected rows for each member of this provider’s production collection.
pub(crate) fn item_fixtures() -> Vec<RelationFixture> {
    Vec::from([
        fixture(Relation::Annotates, annotates::expected()),
        fixture(
            Relation::AnnotationEvaluation,
            annotation_evaluation::expected(),
        ),
        fixture(Relation::Assigns, assigns::expected()),
        fixture(Relation::BindingEvent, binding_event::expected()),
        fixture(Relation::BindingRead, binding_read::expected()),
        fixture(Relation::BindingResolution, binding_resolution::expected()),
        fixture(Relation::BindingShadow, binding_shadow::expected()),
        fixture(Relation::BindingUse, binding_use::expected()),
        fixture(Relation::BytesLiteral, bytes_literal::expected()),
        fixture(Relation::CallArgument, call_argument::expected()),
        fixture(Relation::Comment, comment::expected()),
        fixture(Relation::CompilerFeature, compiler_feature::expected()),
        fixture(Relation::ConstantKey, constant_key::expected()),
        fixture(Relation::Decorates, decorates::expected()),
        fixture(Relation::Defines, defines::expected()),
        fixture(
            Relation::EmbeddedExpression,
            embedded_expression::expected(),
        ),
        fixture(Relation::ExpressionShape, expression_shape::expected()),
        fixture(Relation::ExpressionType, expression_type::expected()),
        fixture(Relation::Function, function::expected()),
        fixture(Relation::FunctionTerminal, function_terminal::expected()),
        fixture(Relation::Identifier, identifier::expected()),
        fixture(Relation::ImplicitSymbol, implicit_symbol::expected()),
        fixture(Relation::Inherits, inherits::expected()),
        fixture(
            Relation::InterpolatedStringLiteral,
            interpolated_string_literal::expected(),
        ),
        fixture(Relation::LanguageTarget, language_target::expected()),
        fixture(Relation::LiteralProperties, literal_properties::expected()),
        fixture(Relation::LookupScope, lookup_scope::expected()),
        fixture(Relation::NumericLiteral, numeric_literal::expected()),
        fixture(Relation::Parameter, parameter::expected()),
        fixture(Relation::QualifiedName, qualified_name::expected()),
        fixture(Relation::Reference, reference::expected()),
        fixture(Relation::Resolves, resolves::expected()),
        fixture(Relation::Scope, scope::expected()),
        fixture(
            Relation::StandardLibraryImport,
            standard_library_import::expected(),
        ),
        fixture(Relation::StaticCall, static_call::expected()),
        fixture(Relation::SourceLocation, source_location::expected()),
        fixture(Relation::StaticImport, static_import::expected()),
        fixture(Relation::StringLiteral, string_literal::expected()),
        fixture(Relation::SyntaxError, syntax_error::expected()),
        fixture(Relation::TokenLink, token_link::expected()),
    ])
}

/// All catalog fixtures, including independently handled projections and readers.
pub(crate) fn catalog_fixtures() -> Vec<RelationFixture> {
    let mut cases = item_fixtures();
    cases.extend([
        fixture(Relation::BraceFormatField, brace_format_field::expected()),
        fixture(Relation::BraceFormatParse, brace_format_parse::expected()),
        fixture(Relation::FormatField, format_field::expected()),
        fixture(Relation::FormatParse, format_parse::expected()),
        fixture(
            Relation::FormatSpecification,
            format_specification::expected(),
        ),
        fixture(
            Relation::LiteralExpressionParse,
            literal_expression_parse::expected(),
        ),
        fixture(Relation::RawFormatField, raw_format_field::expected()),
        fixture(Relation::RawFormatSegment, raw_format_segment::expected()),
        fixture(Relation::SemanticChild, semantic_child::expected()),
        fixture(Relation::SemanticSyntax, semantic_syntax::expected()),
        fixture(Relation::SyntaxChild, syntax_child::expected()),
        fixture(Relation::SyntaxTree, syntax_tree::expected()),
    ]);
    cases
}

/// Returns expected decoded rows for Python's named `indent-region` relation fixture.
#[must_use = "returns expected decoded rows for indent-region"]
pub(crate) fn indent_region_expected() -> TypedExpected {
    indent_region::expected()
}

/// The specification belonging to the interpolated price field.
pub(super) fn format_specs_expected() -> TypedExpected {
    format_specs::expected()
}

/// Returns the diagnostics of the module containing conflicting declarations.
#[must_use = "returns the semantic diagnostic rows"]
pub(super) fn semantic_diagnostics_expected() -> TypedExpected {
    semantic_diagnostics::expected()
}

/// Unsupported type alias on Python 3.7.
pub(super) fn python37_expected() -> TypedExpected {
    python37::expected()
}

/// A loop-carried mutation changes the read on the next iteration.
pub(super) fn mutations_expected() -> TypedExpected {
    mutations::expected()
}

/// Complete scalar grammar answers for the two independent percent-format requests.
pub(super) fn percent_fields_expected() -> TypedExpected {
    percent::fields()
}

/// The adapter must preserve the diagnostic of the malformed conversion.
pub(super) fn percent_error_expected() -> TypedExpected {
    percent::malformed()
}

/// The complete `ConstantKey` answer for the `number_keys` fixture.
pub(super) fn number_keys_expected() -> TypedExpected {
    number_keys::expected()
}

/// The complete `FunctionTerminal` answer for the `terminal_branch` fixture.
pub(super) fn terminal_branch_expected() -> TypedExpected {
    terminal_branch::expected()
}

/// The complete `StaticCall` answer for the `callee_category` fixture.
pub(super) fn callee_category_expected() -> TypedExpected {
    callee_category::expected()
}
/// Exact response promised to an all-column request. The format reader
/// emits a complete batch independent of the requested projection.
pub(super) fn all_columns_extent(relation: Relation) -> FillExtent {
    if matches!(
        relation,
        Relation::FormatSpecification
            | Relation::LiteralExpressionParse
            | Relation::FormatParse
            | Relation::FormatField
            | Relation::RawFormatSegment
            | Relation::RawFormatField
            | Relation::BraceFormatField
            | Relation::BraceFormatParse
    ) {
        FillExtent::Whole
    } else {
        FillExtent::Asked
    }
}
