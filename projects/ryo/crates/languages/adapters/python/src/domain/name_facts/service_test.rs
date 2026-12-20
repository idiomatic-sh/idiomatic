//! The `name_facts` service's cases: the names the nodes of a source write.
use super::interface::NameFactsServicePort;
use super::types::{
    ClassBaseOutcome, DecorationMatch, ImportedNameMatch, ParameterPlaceMatch, PassedName,
};

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::TextBuffer;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::types::Numbered;
use crate::fixtures as syntax_files;
use crate::fixtures::contract::QuietKit;
use ruff_python_ast::{AnyNodeRef, ArgOrKeyword};

/// A source.
type Input = &'static str;
/// What each import, decorator, base, argument and parameter of the source answers, in order, joined by `|`.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_import_binds_a_name_and_names_a_dotted_path"),
        word: Word::Succeeds,
        input: || "import a.b\nfrom ..c import d as e\nfrom f import *\n",
        expect: Expect::Value("a=a.b|e=..c.d|*=f"),
    },
    Case {
        name: CaseName("a_decorator_and_a_base_name_what_they_write"),
        word: Word::Succeeds,
        input: || "@first\n@second.third(1, key=2)\nclass Class(Base, Generic[T], *rest):\n    pass\n",
        expect: Expect::Value(
            "base Base|base Generic|base StarBase|@0 first()|@1 second.third(1, key=2)|passes -|passes -",
        ),
    },
    Case {
        name: CaseName("an_argument_hands_on_its_name_and_a_parameter_takes_its_argument_one_way"),
        word: Word::Succeeds,
        input: || "def function(a, /, b, *c, d, **e):\n    call(a, *c, key=d, other=1)\n",
        expect: Expect::Value(
            "positional-only #0|positional-or-keyword #1|var-positional #2|keyword-only #3|var-keyword #4|passes a|passes c|passes d|passes -",
        ),
    },
];

fn subject(writer: &impl NameFactsServicePort, source: Input) -> &'static str {
    let mut shown: Vec<String> = Vec::new();
    syntax_files::with_file(source, &mut |file| {
        let mut names = TextBuffer::default();
        for Numbered { id, node } in crate::fixtures::contracts::nodes().typed_nodes(file) {
            if let ImportedNameMatch::Imported(found) = writer.imported(file, id, &mut names) {
                let binding = found.binding.map_or("*", |name| <&str>::from(name));
                shown.push(format!("{binding}={}", <&str>::from(found.target)));
            }
            if let DecorationMatch::Decorated(found) = writer.decoration(file, id, &mut names) {
                let target = found.target.map_or("?", |name| <&str>::from(name));
                let ordinal = i64::from(writer.decorator_ordinal(file, id));
                shown.push(format!(
                    "@{ordinal} {target}({})",
                    <&str>::from(found.arguments)
                ));
            }
            if let AnyNodeRef::StmtClassDef(class) = node {
                for expression in class.arguments.iter().flat_map(|arguments| &arguments.args) {
                    match writer.base(expression, &mut names) {
                        ClassBaseOutcome::Unresolved(reason) => {
                            shown.push(format!("base {reason:?}"));
                        }
                        ClassBaseOutcome::Resolved => shown.push(format!("base {}", names.0)),
                    }
                }
            }
            if let AnyNodeRef::ExprCall(call) = node {
                for argument in call.arguments.iter_source_order() {
                    let expression = match argument {
                        ArgOrKeyword::Arg(expression) => expression,
                        ArgOrKeyword::Keyword(keyword) => &keyword.value,
                    };
                    let passed = match writer.passed(expression) {
                        PassedName::Named(name) => <&str>::from(name),
                        PassedName::NotSimpleName => "-",
                    };
                    shown.push(format!("passes {passed}"));
                }
            }
            if let ParameterPlaceMatch::Placed(place) = writer.parameter_place(file, id) {
                shown.push(format!("{} #{}", place.word.0, i64::from(place.ordinal)));
            }
        }
    });
    Box::leak(shown.join("|").into_boxed_str())
}

fn check(service: impl NameFactsServicePort) -> impl Fn(Input) -> Result<Value, Failure> {
    move |input| Ok(subject(&service, input))
}
#[test]
fn succeeds() {
    let writer = super::factory::new(
        crate::fixtures::contracts::spelling(),
        crate::fixtures::contracts::nodes(),
        QuietKit,
    );
    let subject = check(writer);
    cases::run(CASES, Word::Succeeds, subject);
}
