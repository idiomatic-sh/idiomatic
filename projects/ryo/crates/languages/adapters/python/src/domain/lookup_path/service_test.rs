//! The clauses of the lookup path, each from a source and the rows of one reference, rendered by source line: the rows (`paths`) and from the semantic model (`stepped`).
use super::interface::LookupPathServicePort;
use super::interface::{ScopeProjectionServicePort as _, ScopeStepsServicePort as _};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_flow::types::FlowContext;
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexicalServicePort as _;
use crate::domain::model_names::types::FactWords;

use crate::domain::model_view::types::{ModelPart, ModelRead};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{Positions, REBIND, node};
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::{IndexedModel, ModelFixture};
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Position;

/// A source, and the line and text of the reference whose rows are rendered.
type Input = (&'static str, u32, &'static str);
type Value = &'static str;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("P1 the block of the reference, then the module"),
        word: Word::Succeeds,
        input: || ("x = 1\ndef f():\n    return x\n", 3, "x"),
        expect: Expect::Value("d0 value scope=[2:def f():] | d1 value scope=[module]"),
    },
    Case {
        name: CaseName("P1 a lambda is a block of its own"),
        word: Word::Succeeds,
        input: || ("x = 1\nf = lambda: x\n", 2, "x"),
        expect: Expect::Value("d0 value scope=[2:lambda: x] | d1 value scope=[module]"),
    },
    Case {
        name: CaseName("P2 a method skips its class"),
        word: Word::Succeeds,
        input: || {
            (
                "x = 1\nclass A:\n    x = 2\n    def m(self): return x\n",
                4,
                "x",
            )
        },
        expect: Expect::Value("d0 value scope=[4:def m(self): return x] | d1 value scope=[module]"),
    },
    Case {
        name: CaseName("P2 a class body reads its own block first"),
        word: Word::Succeeds,
        input: || ("x = 1\nclass A:\n    x = 2\n    y = x\n", 4, "x"),
        expect: Expect::Value("d0 value scope=[2:class A:] | d1 value scope=[module]"),
    },
    Case {
        name: CaseName("P3 after a block that declares the name global, the module directly"),
        word: Word::Succeeds,
        input: || {
            (
                "x = 0\ndef h():\n    def f():\n        global x\n        def g(): return x\n",
                5,
                "x",
            )
        },
        expect: Expect::Value(
            "d0 value scope=[5:def g(): return x] | d1 value scope=[3:def f():] | d2 value scope=[module]",
        ),
    },
    Case {
        name: CaseName("P3 a deletion under global keeps its own block first"),
        word: Word::Succeeds,
        input: || ("def f():\n    global x\n    x = 1\n    del x\n", 4, "x"),
        expect: Expect::Value("d0 deletion scope=[1:def f():] | d1 deletion scope=[module]"),
    },
    Case {
        name: CaseName("P4 a comprehension's element is looked up in the comprehension first"),
        word: Word::Succeeds,
        input: || ("y = [a for a in b]\n", 1, "a"),
        expect: Expect::Value("d0 value scope=[1:[a for a in b]] | d1 value scope=[module]"),
    },
    Case {
        name: CaseName("P4 a comprehension's first iterable is looked up in the enclosing block"),
        word: Word::Succeeds,
        input: || ("y = [a for a in b]\n", 1, "b"),
        expect: Expect::Value("d0 value scope=[module]"),
    },
    Case {
        name: CaseName("P5 a header sees its owner's type parameter before the enclosing block"),
        word: Word::Succeeds,
        input: || ("T = 1\ndef f[T](a: T): pass\n", 2, "T"),
        expect: Expect::Value("d0 type scope=[2:T] | d1 type scope=[module]"),
    },
    Case {
        name: CaseName("P5 a decorator does not see the type parameters"),
        word: Word::Succeeds,
        input: || ("T = 1\n@d(T)\ndef f[T](a=T): pass\n", 2, "T"),
        expect: Expect::Value("d0 value scope=[module]"),
    },
    Case {
        name: CaseName(
            "P5 a method sees its class's type parameter between the class and the module",
        ),
        word: Word::Succeeds,
        input: || ("class C[T]:\n    def m(self): return T\n", 2, "T"),
        expect: Expect::Value(
            "d0 value scope=[2:def m(self): return T] | d1 value scope=[1:T] | d2 value scope=[module]",
        ),
    },
    Case {
        name: CaseName("P5 a default does not see the type parameters"),
        word: Word::Succeeds,
        input: || ("T = 1\ndef f[T](\n    a=T): pass\n", 3, "T"),
        expect: Expect::Value("d0 value scope=[module]"),
    },
    Case {
        name: CaseName("P5 an alias's value sees its type parameter before the enclosing block"),
        word: Word::Succeeds,
        input: || ("type A[T] = list[T]\n", 1, "T"),
        expect: Expect::Value("d0 value scope=[1:T] | d1 value scope=[module]"),
    },
    Case {
        name: CaseName("P5 a header whose type parameters lack the name keeps their depth"),
        word: Word::Succeeds,
        input: || ("x = 1\ndef f[T](a: x): pass\n", 2, "x"),
        expect: Expect::Value("d1 type scope=[module]"),
    },
];

/// One line of a node of the model's tree: `module`, or its line and the first line of its text.
fn modelled_node(read: ModelRead<'_>, source: &str, at: Position) -> String {
    if at == MODULE {
        return "module".to_owned();
    }
    let span = crate::fixtures::contracts::scopes().span_of(read.tree, at);
    let (start, end) = (
        usize::try_from(u32::from(span.start)).unwrap_or(0),
        usize::try_from(u32::from(span.end)).unwrap_or(0),
    );
    let line = source
        .get(..start)
        .unwrap_or_default()
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        + 1;
    let text = source.get(start..end).unwrap_or_default();
    format!("{line}:{}", text.lines().next().unwrap_or_default())
}

/// The same rows from the semantic model: the path of the read at the line and text, each step as the parse side shows it.
fn subject(input: Input) -> &'static str {
    subject_with(&crate::fixtures::contracts::lookup(), input)
}
/// Read every scope bound to this projection.
fn subject_with<S>(service: &S, (source, line, text): Input) -> &'static str
where
    S: LookupPathServicePort,
{
    let wanted = format!("{line}:{text}");
    let mut rows: Vec<String> = Vec::new();
    model_view::viewed(
        &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
        source,
        FileId::from(0),
        &mut |view| {
            let read = view.semantics(ModelPart::Flow);
            for each in &read.model.flow.reads {
                if modelled_node(read, source, each.at) != wanted {
                    continue;
                }
                let context = match each.context {
                    FlowContext::Value => "value",
                    FlowContext::Type => "type",
                    FlowContext::Deletion => "deletion",
                };
                S::Steps::from((service, |scope, depth| {
                    rows.push(format!(
                        "d{} {context} scope=[{}]",
                        i64::from(depth),
                        modelled_node(read, source, scope)
                    ));
                }))
                .stepped(read, each);
            }
        },
    );
    // A test-only rendering: leaked so the cases table compares it as a static string.
    Box::leak(rows.join(" | ").into_boxed_str())
}

/// The clauses the semantic model alone answers: today's parse keeps the paths it had, until the swap retires it.
const MODELLED: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("P4 a deletion in a function looks only in the function: the name is its own"),
    word: Word::Succeeds,
    input: || ("x = 1\ndef f():\n    del x\n", 3, "x"),
    expect: Expect::Value("d0 deletion scope=[2:def f():]"),
}];

/// Check the second definition, its predecessor and the read following both assignments.
fn check<S>(service: &S)
where
    S: LookupPathServicePort,
{
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let parsed = model_view::module(REBIND, fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut file = indexed.view(&mut fixture, FileId::from(0));
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );

    assert_eq!(
        service.context_word(FlowContext::Deletion),
        ryo_language::NameText::from("deletion")
    );
    let read = file.semantics(ModelPart::Flow);
    let each = read.model.flow.reads.first().expect("one read");
    let mut known = FactWords::default();
    let mut steps = Vec::new();
    S::Steps::from((service, |scope, depth| steps.push((scope, depth)))).stepped(read, each);
    assert_eq!(steps, [(Position::from(0), ryo_language::Integer::from(0))]);

    let expected_paths = Positions(vec![node(0)]);
    let mut paths = Positions::default();
    assert_ne!(paths, expected_paths);
    S::Projection::from((service, &mut paths)).paths(read, &mut words);
    assert_eq!(paths, expected_paths);

    let expected_path_rows = Positions(vec![node(0)]);
    let mut path_rows = Positions::default();
    assert_ne!(path_rows, expected_path_rows);
    S::Projection::from((service, &mut path_rows)).path_rows(read, &mut words, &mut known, each);
    assert_eq!(path_rows, expected_path_rows);
}

#[test]
fn succeeds() {
    let lookups =
        crate::fixtures::contracts::model_lookups(crate::fixtures::contracts::scopes(), QuietKit);
    let facts = crate::fixtures::contracts::lexical_facts(
        crate::fixtures::contracts::spelling(),
        crate::fixtures::contracts::nodes(),
        &lookups,
    );
    check(&super::factory::new(
        crate::fixtures::contracts::spelling(),
        crate::fixtures::contracts::scopes(),
        facts,
        lookups.declarations,
        lookups.definitions,
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    cases::run(MODELLED, Word::Succeeds, |input| Ok(subject(input)));
}
