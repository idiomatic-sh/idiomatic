//! The `string_annotations` service's cases: which strings of a source stand where the language reads a type expression.
use super::interface::StringAnnotationsServicePort;
use super::types::FormSource;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_view::types::{Built, FormImports, QualifiedPath, SemanticModel};
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::types::HostPositions;
use crate::domain::node::types::{AnnotationSeed, StringSite};
use crate::fixtures as syntax_files;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::{IndexedModel, ModelFixture};
use ruff_python_ast::AnyNodeRef;
use ryo_language::FileId;
use ryo_language::Position;

/// A source, and where its strings stand by their syntax alone.
type Input = (&'static str, AnnotationSeed);
/// The strings of the source the language reads as type expressions, as they are written, joined by `|`.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_string_in_an_annotation_is_a_type_and_an_operand_of_literal_is_not"),
        word: Word::Succeeds,
        input: || {
            (
                "from typing import Literal, List\nx: 'A'\ny: List['B']\nz: Literal['c']\n",
                AnnotationSeed::Annotation,
            )
        },
        expect: Expect::Value("'A'|'B'|model built: true"),
    },
    Case {
        name: CaseName("a_string_argument_is_a_type_only_where_a_typing_form_reads_it_as_one"),
        word: Word::Succeeds,
        input: || {
            (
                "import typing\nfrom typing import cast as c\nc('A', 'b')\ntyping.TypeVar('T', 'C', bound='D')\nprint('e')\n",
                AnnotationSeed::Candidate,
            )
        },
        expect: Expect::Value("'A'|'C'|'D'|model built: true"),
    },
    Case {
        name: CaseName("an_operand_of_a_builtin_generic_class_is_a_type_wherever_it_stands"),
        word: Word::Succeeds,
        input: || {
            (
                "d = list['E']\nlist = g\nh = list['I']\n",
                AnnotationSeed::Candidate,
            )
        },
        expect: Expect::Value("'E'|model built: true"),
    },
    Case {
        name: CaseName("a_name_no_import_brings_is_no_form_and_the_model_is_not_built"),
        word: Word::Succeeds,
        input: || ("cast('A', b)\nf = g['H']\n", AnnotationSeed::Candidate),
        expect: Expect::Value("model built: false"),
    },
];

fn subject(asked: Input) -> &'static str {
    let mut shown: Vec<String> = Vec::new();
    syntax_files::with_file(asked.0, &mut |file| {
        let aliases: Vec<Position> = crate::fixtures::contracts::nodes()
            .typed_nodes(file)
            .filter(|each| matches!(each.node, AnyNodeRef::Alias(_)))
            .map(|each| each.id)
            .collect();
        let mut imports = FormImports::default();
        let lookups = crate::fixtures::contracts::model_lookups(
            crate::fixtures::contracts::scopes(),
            QuietKit,
        );
        let annotations = super::factory::new(
            lookups.builder(),
            crate::fixtures::contracts::scopes(),
            crate::fixtures::contracts::lexical_facts(
                crate::fixtures::contracts::spelling(),
                crate::fixtures::contracts::nodes(),
                &lookups,
            ),
            crate::domain::semantic_syntax::factory::new(
                crate::fixtures::contracts::spelling(),
                crate::fixtures::contracts::nodes(),
                QuietKit,
            ),
            QuietKit,
        );
        annotations.form_imports(file.tree, &aliases, &mut imports);
        let (mut model, mut built) = (SemanticModel::default(), Built::default());
        let mut path = QualifiedPath::default();
        let mut source = FormSource {
            tree: file.tree,
            imports: &imports,
            model: &mut model,
            built: &mut built,
            path: &mut path,
        };
        let sites = crate::fixtures::contracts::nodes()
            .typed_nodes(file)
            .filter(|each| matches!(each.node, AnyNodeRef::ExprStringLiteral(_)))
            .map(|each| StringSite {
                at: each.id,
                seed: asked.1,
            })
            .collect::<Vec<_>>();
        // A reused output must lose the previous batch's host, even for an empty result.
        let mut hosts = HostPositions(vec![Position::from(0_u32)]);
        annotations.type_strings(&mut source, &sites, &mut hosts);
        for host in hosts.0 {
            shown.push(
                <&str>::from(crate::fixtures::contracts::nodes().written(file, host)).to_owned(),
            );
        }
        shown.push(format!("model built: {}", built != Built::default()));
    });
    Box::leak(shown.join("|").into_boxed_str())
}

fn check(service: &impl StringAnnotationsServicePort) {
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let parsed = model_view::module("import typing\nx: 'T'\n", fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let view = indexed.view(&mut fixture, FileId::from(0));
    let site = StringSite {
        at: Position::from(
            u32::try_from(
                view.tree
                    .nodes
                    .iter()
                    .position(|node| matches!(node, AnyNodeRef::ExprStringLiteral(_)))
                    .expect("annotation operand"),
            )
            .expect("small fixture"),
        ),
        seed: AnnotationSeed::Annotation,
    };
    let expected_hosts = HostPositions(vec![Position::from(6)]);
    let alias = Position::from(2);
    let mut imports = FormImports::default();
    let expected = FormImports {
        typing: vec![alias],
        generic: Vec::new(),
    };
    assert_ne!(imports, expected);
    service.form_imports(view.tree, &[alias], &mut imports);
    assert_eq!(imports, expected);
    let mut path = QualifiedPath::default();
    let mut source = FormSource {
        tree: view.tree,
        imports: &imports,
        model: view.model,
        built: &mut Built::default(),
        path: &mut path,
    };
    assert_eq!(
        service.type_position(&mut source, site),
        crate::domain::semantic_syntax::types::TypeContext::Type
    );
    let mut hosts = HostPositions::default();
    assert_ne!(hosts, expected_hosts);
    service.type_strings(&mut source, &[site], &mut hosts);
    assert_eq!(hosts, expected_hosts);
}

#[test]
fn succeeds() {
    let lookups =
        crate::fixtures::contracts::model_lookups(crate::fixtures::contracts::scopes(), QuietKit);
    check(&super::factory::new(
        lookups.builder(),
        crate::fixtures::contracts::scopes(),
        crate::fixtures::contracts::lexical_facts(
            crate::fixtures::contracts::spelling(),
            crate::fixtures::contracts::nodes(),
            &lookups,
        ),
        crate::domain::semantic_syntax::factory::new(
            crate::fixtures::contracts::spelling(),
            crate::fixtures::contracts::nodes(),
            QuietKit,
        ),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
