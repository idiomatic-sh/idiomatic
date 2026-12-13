//! Declaration kinds and the decimal names assigned to positional tuple fields.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::declarations::interface::ReadDeclarations as _;
use crate::domain::refinements::types::Declared;
use crate::domain::rust_syntax::interface::RustSyntax as _;

/// What Rust declares.
type Input = Declared;
/// The kind it is answered as.
type Value = ryo_language::DeclarationKind;
type Failure = ();

/// The rows of this part's cases: one for each thing Rust declares.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("function_is_declared_as_a_function"),
        word: Word::Succeeds,
        input: || Declared::Function,
        expect: Expect::Value(ryo_language::DeclarationKind::Function),
    },
    Case {
        name: CaseName("struct_is_declared_as_a_struct"),
        word: Word::Succeeds,
        input: || Declared::Struct,
        expect: Expect::Value(ryo_language::DeclarationKind::Struct),
    },
    Case {
        name: CaseName("union_is_declared_as_a_struct"),
        word: Word::Succeeds,
        input: || Declared::Union,
        expect: Expect::Value(ryo_language::DeclarationKind::Struct),
    },
    Case {
        name: CaseName("enum_is_declared_as_a_enum"),
        word: Word::Succeeds,
        input: || Declared::Enum,
        expect: Expect::Value(ryo_language::DeclarationKind::Enum),
    },
    Case {
        name: CaseName("trait_is_declared_as_a_trait"),
        word: Word::Succeeds,
        input: || Declared::Trait,
        expect: Expect::Value(ryo_language::DeclarationKind::Trait),
    },
    Case {
        name: CaseName("variable_is_declared_as_a_variable"),
        word: Word::Succeeds,
        input: || Declared::Variable,
        expect: Expect::Value(ryo_language::DeclarationKind::Variable),
    },
    Case {
        name: CaseName("static_is_declared_as_a_variable"),
        word: Word::Succeeds,
        input: || Declared::Static,
        expect: Expect::Value(ryo_language::DeclarationKind::Variable),
    },
    Case {
        name: CaseName("const_is_declared_as_a_constant"),
        word: Word::Succeeds,
        input: || Declared::Const,
        expect: Expect::Value(ryo_language::DeclarationKind::Constant),
    },
    Case {
        name: CaseName("module_is_declared_as_a_namespace"),
        word: Word::Succeeds,
        input: || Declared::Module,
        expect: Expect::Value(ryo_language::DeclarationKind::Namespace),
    },
    Case {
        name: CaseName("type_alias_is_declared_as_a_type_alias"),
        word: Word::Succeeds,
        input: || Declared::TypeAlias,
        expect: Expect::Value(ryo_language::DeclarationKind::TypeAlias),
    },
    Case {
        name: CaseName("macro_rules_is_declared_as_a_macro"),
        word: Word::Succeeds,
        input: || Declared::MacroRules,
        expect: Expect::Value(ryo_language::DeclarationKind::Macro),
    },
    Case {
        name: CaseName("macro_is_declared_as_a_macro"),
        word: Word::Succeeds,
        input: || Declared::Macro,
        expect: Expect::Value(ryo_language::DeclarationKind::Macro),
    },
    Case {
        name: CaseName("method_is_declared_as_a_method"),
        word: Word::Succeeds,
        input: || Declared::Method,
        expect: Expect::Value(ryo_language::DeclarationKind::Method),
    },
    Case {
        name: CaseName("associated_function_is_declared_as_a_method"),
        word: Word::Succeeds,
        input: || Declared::AssociatedFunction,
        expect: Expect::Value(ryo_language::DeclarationKind::Method),
    },
    Case {
        name: CaseName("variant_is_declared_as_a_enum_member"),
        word: Word::Succeeds,
        input: || Declared::Variant,
        expect: Expect::Value(ryo_language::DeclarationKind::EnumMember),
    },
    Case {
        name: CaseName("field_is_declared_as_a_property"),
        word: Word::Succeeds,
        input: || Declared::Field,
        expect: Expect::Value(ryo_language::DeclarationKind::Property),
    },
    Case {
        name: CaseName("tuple_field_is_declared_as_a_property"),
        word: Word::Succeeds,
        input: || Declared::TupleField,
        expect: Expect::Value(ryo_language::DeclarationKind::Property),
    },
    Case {
        name: CaseName("type_parameter_is_declared_as_a_type_parameter"),
        word: Word::Succeeds,
        input: || Declared::TypeParameter,
        expect: Expect::Value(ryo_language::DeclarationKind::TypeParameter),
    },
    Case {
        name: CaseName("lifetime_parameter_is_declared_as_a_type_parameter"),
        word: Word::Succeeds,
        input: || Declared::LifetimeParameter,
        expect: Expect::Value(ryo_language::DeclarationKind::TypeParameter),
    },
    Case {
        name: CaseName("const_parameter_is_declared_as_a_type_parameter"),
        word: Word::Succeeds,
        input: || Declared::ConstParameter,
        expect: Expect::Value(ryo_language::DeclarationKind::TypeParameter),
    },
    Case {
        name: CaseName("use_is_declared_as_a_import"),
        word: Word::Succeeds,
        input: || Declared::Use,
        expect: Expect::Value(ryo_language::DeclarationKind::Import),
    },
    Case {
        name: CaseName("extern_crate_is_declared_as_a_import"),
        word: Word::Succeeds,
        input: || Declared::ExternCrate,
        expect: Expect::Value(ryo_language::DeclarationKind::Import),
    },
];

fn subject(declared: Input) -> Value {
    crate::build_walk(crate::fixtures::contract::QuietKit)
        .ports
        .files
        .writers
        .declarations
        .declaration_kind(declared)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    tuple_field_names();
}

fn tuple_field_names() {
    use crate::domain::{nodes::types::Node, syntax::types::Kind};
    use crate::outbound::syntax::fixtures::script::{node, table_of};
    use ryo_language::{
        ByteSlice, ElementReads as _, ElementReadsService, FileId, SymbolTable as _,
        SymbolTableService, SymbolText, Tree,
    };
    let children = std::iter::repeat_with(|| crate::scripted_tree!(TupleField { Ident("u8") }))
        .take(11)
        .collect();
    let (elements, mut symbols, source) =
        table_of(&node(Kind::Node(Node::TupleFieldList), children));
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    let fields = ElementReadsService.positions(&elements).filter(|at| {
        crate::rust_syntax(crate::fixtures::contract::QuietKit).kind(&tree, *at)
            == Kind::Node(Node::TupleField)
    });
    let names = fields
        .map(|at| {
            let field = crate::build_walk(crate::fixtures::contract::QuietKit)
                .ports
                .files
                .writers
                .declarations
                .declaration(&tree, &mut symbols, at)
                .expect("tuple field");
            let SymbolText::Text(text) =
                SymbolTableService.text_of(&symbols, tree.source, field.name)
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
