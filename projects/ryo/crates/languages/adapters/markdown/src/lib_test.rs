//! Crate-level smoke tests for `ryo_markdown::linked`, `ryo_markdown::register`, `MarkdownPoint`,
//! and `ProjectUseCase` absence behavior.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use crate::types::MarkdownPoint;
use crate::{linked, register};
use ryo_language::Connected as _;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, Coverage, EntryObservation, FilePath, FixedNamesError, GivenProjectInventory,
    Instruments, LanguageBuild, LanguageName, LanguageRegistration, NumberedWalk, ObservedEntries,
    ObservedEntryState, PointName, ProjectContext as _, ProjectContextService, ProjectEngine,
    ProjectRequest, ProjectSearchScope, Relation, Repository, RootPath,
};

/// Test registrar verifying that `register` passes concrete walk and project implementations.
struct CaptureRegistrar;

impl<I: Instruments> LanguageRegistration<I> for CaptureRegistrar {
    type Registered = LanguageName;

    fn register<W, P, D>(
        &mut self,
        name: LanguageName,
        _build: LanguageBuild,
        _walk: NumberedWalk<W, I, D>,
        _project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase<Instruments = I>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static,
    {
        name
    }
}

/// Scenarios exercising the crate's public boundary and project absence behavior.
#[derive(Clone, Copy)]
enum Scenario {
    /// Links the language via `linked(QuietKit)` and confirms its fixed vocabulary succeeds.
    Linked,
    /// Registers the concrete walk and project with the selected dictionary factory.
    Registered,
    /// Maps every `MarkdownPoint` variant into its exact `PointName`.
    Points,
    /// Builds the crate's typed fixtures set.
    Fixtures,
    /// Exercises `ProjectUseCase` directly for empty requests, preserved entries, and exact absence reasons.
    ProjectBehavior,
}

/// Crate boundary test table.
const CASES: &[Case<Scenario, &'static str, FixedNamesError>] = &[
    Case {
        name: CaseName("linked_links_the_language"),
        word: Word::Succeeds,
        input: || Scenario::Linked,
        expect: Expect::Value("markdown"),
    },
    Case {
        name: CaseName("register_binds_concrete_walk_and_project"),
        word: Word::Succeeds,
        input: || Scenario::Registered,
        expect: Expect::Value("markdown"),
    },
    Case {
        name: CaseName("markdown_point_names_match_contract"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value("markdown.walk.syntax,markdown.walk.finished"),
    },
    Case {
        name: CaseName("expected_fixtures_cover_all_12_relations"),
        word: Word::Succeeds,
        input: || Scenario::Fixtures,
        expect: Expect::Value("12"),
    },
    Case {
        name: CaseName("project_behavior"),
        word: Word::Succeeds,
        input: || Scenario::ProjectBehavior,
        expect: Expect::Value("ok"),
    },
];

/// Verifies `ProjectContract` empty-request resolution, preserved observed entries, and exact manifest absence reasons.
fn check_project_behavior() {
    let contract = crate::build_project(QuietKit);
    assert!(
        contract.manifests().is_empty(),
        "markdown declares no manifests"
    );
    let observed = ObservedEntries::new(vec![
        EntryObservation {
            path: FilePath::from("README.md".to_owned()),
            state: ObservedEntryState::File,
        },
        EntryObservation {
            path: FilePath::from("docs/guide.md".to_owned()),
            state: ObservedEntryState::Missing,
        },
    ]);
    let root = RootPath::from(String::new());
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let request = ProjectRequest {
        root: &root,
        repository: Repository::Disk,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
    };
    let resolved = contract
        .resolve(&request)
        .unwrap_or_else(|err| panic!("empty project resolution failed: {err}"));
    assert!(resolved.refused.is_empty(), "empty request refuses nothing");
    assert!(
        resolved.consulted.is_empty(),
        "markdown consults no manifests"
    );
    assert!(
        resolved.unlisted.is_empty(),
        "markdown produces no unlisted paths"
    );
    assert_eq!(
        resolved.observed_entries,
        ProjectContextService.receipt(&observed),
        "observed entries must be preserved in order"
    );
    let connection =
        linked(QuietKit).unwrap_or_else(|err| panic!("linking markdown failed: {err}"));
    assert_eq!(
        connection.project().coverage(Relation::ModuleIdentity),
        Coverage::Absent(AbsenceCause::NotYetRead),
        "module_identity must report NotYetRead"
    );
    for relation in [
        Relation::PackageDependency,
        Relation::WorkspaceMember,
        Relation::SourceDependency,
        Relation::ManifestDiagnostic,
        Relation::ProjectNamespaceMembership,
        Relation::FilePackage,
        Relation::AnalyzedSource,
    ] {
        assert_eq!(
            connection.project().coverage(relation),
            Coverage::Absent(AbsenceCause::NoManifests),
            "{relation:?} must report NoManifests"
        );
    }
}

/// Runs one crate-boundary scenario.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = linked(QuietKit)?;
            Ok(if connection.name().as_ref() == "markdown" {
                "markdown"
            } else {
                "other"
            })
        }
        Scenario::Registered => {
            let mut registrar = CaptureRegistrar;
            let name = register(
                QuietKit,
                ryo_language::DictionaryFactory::new(QuietKit),
                &mut registrar,
            )?;
            Ok(if name.as_ref() == "markdown" {
                "markdown"
            } else {
                "other"
            })
        }
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(MarkdownPoint::WalkSyntax))
                == "markdown.walk.syntax"
                && <&str>::from(PointName::from(MarkdownPoint::WalkFinished))
                    == "markdown.walk.finished";
            Ok(if exact {
                "markdown.walk.syntax,markdown.walk.finished"
            } else {
                "mismatch"
            })
        }
        Scenario::Fixtures => {
            let fixtures = crate::fixtures::expected();
            let shape_ok = match fixtures.shape {
                Some(crate::fixtures::contract::Shape::Walk(walk)) => {
                    !walk("# Title\n\nBody.\n").children.is_empty()
                }
                None => false,
            };
            let oracle_ok = fixtures.oracle.is_some_and(|oracle| {
                oracle(
                    "# Title\n",
                    &crate::fixtures::contract::OracleRows(Vec::new()),
                )
                .is_empty()
            });
            assert!(shape_ok, "library walk shape fixture must parse # Title");
            assert!(oracle_ok, "oracle fixture must agree on empty rows");
            assert!(!fixtures.kinds.is_empty(), "kind samples must be present");
            assert!(
                !fixtures.unfilled.is_empty(),
                "unfilled explanations must be present"
            );
            let _proj = crate::fixtures::contracts::project();
            let answer = crate::fixtures::reading::reading::<
                crate::domain::relations::collections::relations::comment::item::CommentItem<
                    QuietKit,
                >,
            >("<!-- a -->\n");
            crate::domain::relations::collections::relations::fixtures::contract::check::<
                crate::domain::relations::collections::relations::comment::item::CommentItem<
                    QuietKit,
                >,
            >(&answer);
            Ok(if fixtures.relations.len() == 12 {
                "12"
            } else {
                "other"
            })
        }
        Scenario::ProjectBehavior => {
            check_project_behavior();
            Ok("ok")
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

/// Recognizes an additional anchor attribute for the provider substitution test.
struct DataLabels;

impl crate::domain::labels::interface::Labels for DataLabels {
    fn visit_anchors<'a>(
        &self,
        spans: impl Iterator<Item = crate::domain::labels::types::HtmlSpan<'a>>,
        mut visit: impl FnMut(ryo_language::Position, crate::domain::labels::types::AnchorText<'a>),
    ) {
        for span in spans {
            if let Some((_, suffix)) = span.html.0.split_once("data-label=\"")
                && let Some((anchor, _)) = suffix.split_once('"')
            {
                visit(span.id, crate::domain::labels::types::AnchorText(anchor));
            }
        }
    }
}

#[test]
fn defines_dispatch_uses_the_bound_html_label_reader() -> Result<(), ryo_language::WalkError> {
    use crate::inbound::use_cases::walk::fixtures::{all_columns, fill_with};
    use crate::outbound::syntax::types::SyntaxSource;
    use ryo_language::{Count, Defines, RelationsItem as _, SourcePath};

    let demand = all_columns(Count::from(Defines::columns().len()));
    let source = b"# Intro\n\n<div data-label=\"example\">text</div>\n";
    let normal = fill_with(
        &crate::build_walk(QuietKit),
        SourcePath::from("page.md"),
        SyntaxSource(source),
        Relation::Defines,
        &demand,
    )?;
    let custom = fill_with(
        &crate::bind_walk(QuietKit, DataLabels, crate::SyntaxService::new(QuietKit)),
        SourcePath::from("page.md"),
        SyntaxSource(source),
        Relation::Defines,
        &demand,
    )?;
    assert_eq!(usize::from(normal.rows), 1);
    assert_eq!(usize::from(custom.rows), 2);
    Ok(())
}

/// Records requests for the exact project observation receipt.
#[derive(Clone, Default)]
struct ObservedReceipts(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl ryo_language::ProjectContext for ObservedReceipts {
    fn entries<'o>(&self, entries: &'o ObservedEntries) -> &'o [EntryObservation] {
        ProjectContextService.entries(entries)
    }

    fn receipt(&self, entries: &ObservedEntries) -> Vec<EntryObservation> {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
        self.entries(entries).to_vec()
    }

    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> ObservedEntryState {
        ProjectContextService.state(entries, path)
    }
}

#[test]
fn project_resolution_uses_the_bound_receipt_reader() -> Result<(), ryo_language::ProjectError> {
    let receipts = ObservedReceipts::default();
    let project = crate::inbound::use_cases::project::use_case::ProjectContract::new(
        QuietKit,
        ryo_language::FilesService::new(QuietKit),
        receipts.clone(),
    );
    let expected = vec![EntryObservation {
        path: FilePath::from("guide.md".to_owned()),
        state: ObservedEntryState::File,
    }];
    let resolved = project.resolve(&ProjectRequest {
        root: &RootPath::from(String::new()),
        repository: Repository::Disk,
        search_scope: &ProjectSearchScope::default(),
        given_inventory: &GivenProjectInventory::default(),
        observed_entries: &ObservedEntries::new(expected.clone()),
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
    })?;
    assert!(receipts.0.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(resolved.observed_entries, expected);
    Ok(())
}

use crate::domain::syntax::interface::Syntax;
use crate::domain::syntax::types::{Field, Kind};

/// Marks the selected field vocabulary and counts classifications on a real walk.
#[derive(Clone)]
struct GrammarProbe {
    /// Production grammar for kind names and field classification.
    grammar: crate::SyntaxService<QuietKit>,
    /// Shared across the vocabulary and parser bindings.
    visits: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Syntax for GrammarProbe {
    fn names(&self) -> ryo_language::WalkKinds {
        self.grammar.names()
    }
    fn field_name(&self, field: Field) -> ryo_language::NameText<'static> {
        if field == Field::Value {
            ryo_language::NameText::from("selected-value")
        } else {
            self.grammar.field_name(field)
        }
    }
    fn field_bits(&self, field: Field) -> ryo_language::FieldCode {
        // Give every role a distinct replacement code, including the document root.
        let code = match field {
            Field::Checked => 0_u16,
            Field::Value => 1_u16,
            Field::Children => 2_u16,
            Field::None => 3_u16,
        };
        ryo_language::field_code_from_le_bytes(code.to_le_bytes())
    }

    fn field_between(&self, parent: Kind, element: Kind) -> Field {
        if element == Kind::Node(crate::domain::nodes::types::Node::Heading) {
            let _previous = self
                .visits
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        self.grammar.field_between(parent, element)
    }
}

#[test]
fn selected_grammar_reaches_the_vocabulary_and_walk() -> Result<(), ryo_language::WalkError> {
    use crate::domain::extras::types::Extra;
    use crate::domain::nodes::types::Node;
    use crate::domain::syntax::service::{kind_bits, kind_name, kind_of, kinds};
    use crate::inbound::use_cases::walk::fixtures::{all_columns, fill_with};
    use crate::outbound::syntax::fixtures::contract::with_table;
    use crate::outbound::syntax::types::SyntaxSource;
    use ryo_language::Fillers as _;
    use ryo_language::Position;
    use ryo_language::TreeRead as _;
    use ryo_language::{Count, Defines, RelationsItem as _, SourcePath};

    let visits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let grammar = GrammarProbe {
        grammar: crate::SyntaxService::new(QuietKit),
        visits: std::sync::Arc::clone(&visits),
    };
    let walk = crate::bind_walk(
        QuietKit,
        crate::LabelsService::new(QuietKit),
        grammar.clone(),
    );
    let names = walk.vocabulary();
    crate::fixtures::contracts::check_field_codes(&grammar, &names.fields);
    assert_eq!(names.kinds.0.len(), kinds().count());
    for kind in kinds() {
        let code = usize::from(u16::from(kind_bits(kind)));
        assert_eq!(names.kinds.0.get(code), Some(&kind_name(kind)));
    }
    assert_eq!(
        names.fields.0,
        ["checked", "selected-value", "children", "none"].map(ryo_language::NameText::from),
        "the walk must use the selected field names in numeric order"
    );
    assert_eq!(names.fixed.0.len(), 0, "no fixed names");
    let result = fill_with(
        &walk,
        SourcePath::from("page.md"),
        SyntaxSource(b"# Heading"),
        Defines::relation(),
        &all_columns(Count::from(Defines::columns().len())),
    )?;
    assert_eq!(usize::from(result.rows), 1, "one populated relation row");
    assert_eq!(
        visits.load(std::sync::atomic::Ordering::Relaxed),
        1,
        "the parser assigns one heading role"
    );

    // Inspect the stored codes from the document root through each child.
    with_table(&walk.ports.syntax, "# Heading", |tree| {
        let expected = [
            (Kind::Node(Node::Root), 3_u16),
            (Kind::Extra(Extra::Section), 3_u16),
            (Kind::Node(Node::Heading), 2_u16),
            (Kind::Extra(Extra::Markup), 3_u16),
            (Kind::Node(Node::Text), 2_u16),
        ];
        assert_eq!(usize::from(tree.element_count()), expected.len());
        for (raw, (kind, code)) in (0_u32..).zip(expected) {
            let at = Position::from(raw);
            assert_eq!(kind_of(tree.kind_of(at)), kind, "kind at {raw}");
            assert_eq!(
                u16::from(tree.field_of(at)),
                code,
                "field at {raw} ({kind:?})"
            );
        }
    });
    Ok(())
}
