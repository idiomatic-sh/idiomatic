//! Declaration kinds and the decimal names assigned to positional tuple fields.
use super::interface::DeclarationsServicePort;
use super::types::FoundDeclaration;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::navigation::interface::NavigationServicePort as _;
use crate::domain::nodes::types::Node;
use crate::domain::refinements::types::Declared;
use crate::fixtures::contract::QuietKit;

use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script;
use ryo_language::DeclarationKind;
use ryo_language::FileId;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;

/// What Rust declares.
type Input = Declared;
/// The kind it is answered as.
type Value = DeclarationKind;
type Failure = ();

/// The rows of this part's cases: one for each thing Rust declares.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("function_is_declared_as_a_function"),
        word: Word::Succeeds,
        input: || Declared::Function,
        expect: Expect::Value(DeclarationKind::Function),
    },
    Case {
        name: CaseName("struct_is_declared_as_a_struct"),
        word: Word::Succeeds,
        input: || Declared::Struct,
        expect: Expect::Value(DeclarationKind::Struct),
    },
    Case {
        name: CaseName("union_is_declared_as_a_struct"),
        word: Word::Succeeds,
        input: || Declared::Union,
        expect: Expect::Value(DeclarationKind::Struct),
    },
    Case {
        name: CaseName("enum_is_declared_as_a_enum"),
        word: Word::Succeeds,
        input: || Declared::Enum,
        expect: Expect::Value(DeclarationKind::Enum),
    },
    Case {
        name: CaseName("trait_is_declared_as_a_trait"),
        word: Word::Succeeds,
        input: || Declared::Trait,
        expect: Expect::Value(DeclarationKind::Trait),
    },
    Case {
        name: CaseName("variable_is_declared_as_a_variable"),
        word: Word::Succeeds,
        input: || Declared::Variable,
        expect: Expect::Value(DeclarationKind::Variable),
    },
    Case {
        name: CaseName("static_is_declared_as_a_variable"),
        word: Word::Succeeds,
        input: || Declared::Static,
        expect: Expect::Value(DeclarationKind::Variable),
    },
    Case {
        name: CaseName("const_is_declared_as_a_constant"),
        word: Word::Succeeds,
        input: || Declared::Const,
        expect: Expect::Value(DeclarationKind::Constant),
    },
    Case {
        name: CaseName("module_is_declared_as_a_namespace"),
        word: Word::Succeeds,
        input: || Declared::Module,
        expect: Expect::Value(DeclarationKind::Namespace),
    },
    Case {
        name: CaseName("type_alias_is_declared_as_a_type_alias"),
        word: Word::Succeeds,
        input: || Declared::TypeAlias,
        expect: Expect::Value(DeclarationKind::TypeAlias),
    },
    Case {
        name: CaseName("macro_rules_is_declared_as_a_macro"),
        word: Word::Succeeds,
        input: || Declared::MacroRules,
        expect: Expect::Value(DeclarationKind::Macro),
    },
    Case {
        name: CaseName("macro_is_declared_as_a_macro"),
        word: Word::Succeeds,
        input: || Declared::Macro,
        expect: Expect::Value(DeclarationKind::Macro),
    },
    Case {
        name: CaseName("method_is_declared_as_a_method"),
        word: Word::Succeeds,
        input: || Declared::Method,
        expect: Expect::Value(DeclarationKind::Method),
    },
    Case {
        name: CaseName("associated_function_is_declared_as_a_method"),
        word: Word::Succeeds,
        input: || Declared::AssociatedFunction,
        expect: Expect::Value(DeclarationKind::Method),
    },
    Case {
        name: CaseName("variant_is_declared_as_a_enum_member"),
        word: Word::Succeeds,
        input: || Declared::Variant,
        expect: Expect::Value(DeclarationKind::EnumMember),
    },
    Case {
        name: CaseName("field_is_declared_as_a_property"),
        word: Word::Succeeds,
        input: || Declared::Field,
        expect: Expect::Value(DeclarationKind::Property),
    },
    Case {
        name: CaseName("tuple_field_is_declared_as_a_property"),
        word: Word::Succeeds,
        input: || Declared::TupleField,
        expect: Expect::Value(DeclarationKind::Property),
    },
    Case {
        name: CaseName("type_parameter_is_declared_as_a_type_parameter"),
        word: Word::Succeeds,
        input: || Declared::TypeParameter,
        expect: Expect::Value(DeclarationKind::TypeParameter),
    },
    Case {
        name: CaseName("lifetime_parameter_is_declared_as_a_type_parameter"),
        word: Word::Succeeds,
        input: || Declared::LifetimeParameter,
        expect: Expect::Value(DeclarationKind::TypeParameter),
    },
    Case {
        name: CaseName("const_parameter_is_declared_as_a_type_parameter"),
        word: Word::Succeeds,
        input: || Declared::ConstParameter,
        expect: Expect::Value(DeclarationKind::TypeParameter),
    },
    Case {
        name: CaseName("use_is_declared_as_a_import"),
        word: Word::Succeeds,
        input: || Declared::Use,
        expect: Expect::Value(DeclarationKind::Import),
    },
    Case {
        name: CaseName("extern_crate_is_declared_as_a_import"),
        word: Word::Succeeds,
        input: || Declared::ExternCrate,
        expect: Expect::Value(DeclarationKind::Import),
    },
];

fn subject(service: &impl DeclarationsServicePort, declared: Input) -> Value {
    service.declaration_kind(declared)
}

#[test]
fn succeeds() {
    let service = crate::fixtures::contracts::declarations(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}
fn check(service: &impl DeclarationsServicePort) {
    tuple_field_names(service);
}

fn tuple_field_names(service: &impl DeclarationsServicePort) {
    let children = std::iter::repeat_with(|| crate::scripted_tree!(TupleField { Ident("u8") }))
        .take(11)
        .collect();
    let (elements, mut symbols, source) =
        script::table_of(&script::node(Kind::Node(Node::TupleFieldList), children));
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    let reads = ryo_language::author::concepts::element_reads::factory::new(QuietKit);
    let fields = reads.positions(&elements).filter(|at| {
        crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *at)
            == Kind::Node(Node::TupleField)
    });
    let names = fields
        .map(|at| {
            let FoundDeclaration::Declared(field) = service.declaration(&tree, &mut symbols, at)
            else {
                panic!("tuple field");
            };
            let SymbolText::Text(text) =
                crate::lib_test::wiring::table(QuietKit).text_of(&symbols, tree.source, field.name)
            else {
                panic!("expected a decimal field name")
            };
            <&str>::from(text).to_owned()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]
    );
}
