//! Unit tests for the `visibilities` domain service.

use super::interface::Visibilities as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;

use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use ryo_language::{ByteSlice, ElementReads as _, ElementReadsService, FileId, Tree};

/// Scenarios exercising `Visibilities`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Finds the function declaration owning a `pub` visibility node.
    PublicFunction,
    /// The use item follows trivia omitted from the file-local traversal.
    SparseUse,
}

/// Case table for `visibilities`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("associates_pub_visibility_with_owning_function"),
        word: Word::Succeeds,
        input: || Scenario::PublicFunction,
        expect: Expect::Value("fn"),
    },
    Case {
        name: CaseName("sparse_visits_keep_the_first_public_use_leaf"),
        word: Word::Succeeds,
        input: || Scenario::SparseUse,
        expect: Expect::Value("public import"),
    },
];

/// Runs one `visibilities` test scenario.
fn subject(scenario: Input) -> Value {
    let syntax = crate::fixtures::contracts::reader();
    match scenario {
        Scenario::SparseUse => sparse_use(),
        Scenario::PublicFunction => {
            let piece = crate::scripted_tree!(SourceFile {
                Fn {
                    Visibility { PubKw("pub") },
                    Whitespace(" "),
                    FnKw("fn"),
                    Whitespace(" "),
                    Name { Ident("f") },
                    ParamList { LParen("("), RParen(")") },
                    Whitespace(" "),
                    BlockExpr { StmtList { LCurly("{"), RCurly("}") } }
                }
            });
            let (elements, _symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let found = ElementReadsService
                .positions(&elements)
                .find(|at| syntax.kind(&tree, *at) == Kind::Node(Node::Visibility))
                .and_then(|at| {
                    crate::build_walk(crate::fixtures::contract::QuietKit)
                        .ports
                        .files
                        .writers
                        .visibilities
                        .visible(&tree, at)
                        .next()
                })
                .is_some_and(|decl| syntax.kind(&tree, decl) == Kind::Node(Node::Fn));
            if found { "fn" } else { "none" }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Skip six trivia slots before the use item, keeping the original preorder IDs.
fn sparse_use() -> Value {
    use crate::domain::file_view::interface::FileView as _;
    use crate::domain::file_view::types::RustFile;
    use crate::domain::model::types::ReadIndexes;
    use crate::domain::relations::collections::relations::visibility::item::VisibilityItem;
    use crate::fixtures::{
        contract::{Collect, QuietKit},
        detached::{ScriptedElements, Traversal},
    };
    use ryo_language::{Dictionaries as _, DictionaryFactory, FrozenDictionary, Relation};
    let piece = crate::scripted_tree!(SourceFile {
        Comment("/*a*/"),Whitespace(" "),Comment("/*b*/"),Whitespace(" "),Comment("/*c*/"),Whitespace(" "),
        Use {
            Visibility {PubKw("pub")}, Whitespace(" "), UseKw("use"), Whitespace(" "),
            UseTree { Path { PathSegment {NameRef { Ident("item") } } } }, Semicolon(";")
        }
    });
    let (mut elements, mut symbols, text) = table_of(&piece);
    let walk = crate::walk_with_elements(
        ScriptedElements(ElementReadsService, Traversal::Sparse(6)),
        QuietKit,
    );
    let mut file = RustFile {
        shapes: &walk.ports.shapes,
        elements: &mut elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut words = DictionaryFactory::new(QuietKit).layer(&FrozenDictionary::default());
    let mut rows = Collect::default();
    walk.ports
        .files
        .fill_relation::<VisibilityItem>(&mut file, &mut words, &mut rows);
    let actual = rows
        .by_relation
        .get(&Relation::Visibility)
        .map(Vec::as_slice);
    // Visibility is slot 8 and the only UseTree starts at slot 13.
    assert!(
        matches!(actual,Some([row]) if row.starts_with(&[8,13])),
        "{actual:?}"
    );
    "public import"
}
