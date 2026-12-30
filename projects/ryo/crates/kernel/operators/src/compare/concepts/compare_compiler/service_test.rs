//! Contract and unit tests for `CompareCompilerServicePort`.

use super::super::super::errors::CompareCompileError;
use super::factory;
use super::interface::CompareCompilerServicePort;
use instrumentation::Off;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource,
};
use ryo_plan::compare_plan::types::{
    CompareCellType, CompareClause, CompareColumnRef, CompareEmitAnchor, ComparePlan,
    ComparePredicate, ExtractPlan, RelationColumnSchema, RelationSchema,
};
use ryo_relations::description::types::{MultiValuedFields, SyntaxPropertyMask};
use ryo_relations::table::types::Count;
use ryo_ryoql::query_tokens::types::WordText;

fn check(service: &impl CompareCompilerServicePort) {
    let prog = service.compile_program(&[]).expect("empty plan compiles");
    assert!(prog.clauses.is_empty());
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::ScopedAttributes,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    let empty_extract = ExtractPlan {
        schemas: Vec::new(),
        clauses: Vec::new(),
    };
    let prepared = service
        .prepare_extract_pack(&empty_extract, caps)
        .expect("empty extract prepares");
    assert!(prepared.relations.is_empty());
}

#[test]
fn compare_compiler_contract_smoke() {
    let lower = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
        ryo_plan::pattern_lower::factory::new(
            ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
            Off,
        ),
        Off,
    );
    check(&factory::new(lower, Off));
}

#[test]
fn empty_bindings_and_reserved_extract_relation_are_rejected() {
    let lower = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
        ryo_plan::pattern_lower::factory::new(
            ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
            Off,
        ),
        Off,
    );
    let svc = factory::new(lower, Off);
    let empty_clause = ComparePlan {
        clauses: vec![CompareClause {
            bindings: Vec::new(),
            predicate: ComparePredicate::True,
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::File,
            }),
            fields: Vec::new(),
        }],
    };
    assert!(matches!(
        svc.compile_program(&[empty_clause]),
        Err(CompareCompileError::EmptyBindings)
    ));

    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::ScopedAttributes,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    let reserved = ExtractPlan {
        schemas: vec![RelationSchema {
            name: WordText::from("files"),
            columns: vec![RelationColumnSchema {
                name: WordText::from("path"),
                cell_type: CompareCellType::File,
            }],
        }],
        clauses: Vec::new(),
    };
    assert!(matches!(
        svc.prepare_extract_pack(&reserved, caps),
        Err(CompareCompileError::ReservedRelation)
    ));
}
