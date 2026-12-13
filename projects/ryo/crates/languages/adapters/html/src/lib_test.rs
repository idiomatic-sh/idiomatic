//! Crate-level smoke tests for `ryo_html::linked`, `ryo_html::register`, `HtmlPoint`, and
//! `ProjectUseCase` behavior.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::{
    interface::FileView,
    types::{HtmlFile, HtmlScratch},
};
use crate::domain::syntax::types::{Field, Kind, Property};
use crate::fixtures::contract::{QuietKit, Shape};
use crate::fixtures::contracts::project;
use crate::inbound::use_cases::walk::fixtures::{FillProbe, all_columns};
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::HtmlPoint;
use crate::{linked, register};
use ryo_language::Connected as _;
use ryo_language::Fillers as _;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, Coverage, EntryObservation, FilePath, FixedNamesError, GivenProjectInventory,
    Instruments, LanguageBuild, LanguageName, LanguageRegistration, NumberedWalk, ObservedEntries,
    ObservedEntryState, PointName, ProjectEngine, ProjectRequest, ProjectSearchScope, Relation,
    Repository, RootPath,
};
use ryo_language::{
    ByteSpan, Count, Dictionary, FileId, FileTree, NameText, NodeId, Position, SourcePath, Symbol,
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

/// Scenarios exercising the crate's public boundary and project behavior.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Links the language via `linked(QuietKit)` and confirms its fixed vocabulary succeeds.
    Linked,
    /// Registers the concrete walk and project with the selected dictionary factory.
    Registered,
    /// Maps every `HtmlPoint` variant into its exact `PointName`.
    Points,
    /// Builds the crate's typed fixtures set.
    Fixtures,
    /// Exercises `ProjectUseCase` directly for empty and observed-entry requests.
    ProjectBehavior,
}

/// Crate boundary test table.
const CASES: &[Case<Scenario, &'static str, FixedNamesError>] = &[
    Case {
        name: CaseName("linked_links_the_language"),
        word: Word::Succeeds,
        input: || Scenario::Linked,
        expect: Expect::Value("html"),
    },
    Case {
        name: CaseName("register_binds_concrete_walk_and_project"),
        word: Word::Succeeds,
        input: || Scenario::Registered,
        expect: Expect::Value("html"),
    },
    Case {
        name: CaseName("html_point_names_match_contract"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value("html.walk.syntax,html.walk.finished"),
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
        expect: Expect::Value("no-manifests"),
    },
];

/// Exercises `ProjectUseCase` on observed entries and confirms all 8 manifest relations report `NoManifests`.
fn probe_project_behavior() -> &'static str {
    let reader = project();
    assert!(
        reader.manifests().is_empty(),
        "HTML declares zero manifest filenames"
    );
    let observed = ObservedEntries::new(vec![EntryObservation {
        path: FilePath::from("docs/index.html".to_owned()),
        state: ObservedEntryState::File,
    }]);
    let root = RootPath::from(String::new());
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let req = ProjectRequest {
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
    let done = reader
        .resolve(&req)
        .expect("empty HTML project resolution must succeed");
    assert_eq!(
        done.observed_entries.as_slice(),
        observed.as_slice(),
        "observed entries must be preserved in order"
    );
    assert!(
        done.refused.is_empty() && done.consulted.is_empty() && done.unlisted.is_empty(),
        "HTML project resolution reports no refusals, consulted, or unlisted paths"
    );
    let linked_project = ryo_language::link!(@project reader, QuietKit);
    let manifest_relations = [
        Relation::PackageDependency,
        Relation::WorkspaceMember,
        Relation::SourceDependency,
        Relation::ManifestDiagnostic,
        Relation::ModuleIdentity,
        Relation::ProjectNamespaceMembership,
        Relation::FilePackage,
        Relation::AnalyzedSource,
    ];
    let absent_all = manifest_relations
        .iter()
        .all(|&rel| linked_project.coverage(rel) == Coverage::Absent(AbsenceCause::NoManifests));
    if absent_all {
        "no-manifests"
    } else {
        "unexpected"
    }
}

/// Runs one crate-boundary scenario.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = linked(QuietKit)?;
            Ok(if connection.name().as_ref() == "html" {
                "html"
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
            Ok(if name.as_ref() == "html" {
                "html"
            } else {
                "other"
            })
        }
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(HtmlPoint::WalkSyntax)) == "html.walk.syntax"
                && <&str>::from(PointName::from(HtmlPoint::WalkFinished)) == "html.walk.finished";
            Ok(if exact {
                "html.walk.syntax,html.walk.finished"
            } else {
                "mismatch"
            })
        }
        Scenario::Fixtures => {
            let fixtures = crate::fixtures::expected();
            let shape_ok = match fixtures.shape {
                Some(Shape::Walk(walk_fn)) => !walk_fn("<p>hi</p>").children.is_empty(),
                None => false,
            };
            assert!(shape_ok, "library walk shape fixture must parse <p>hi</p>");
            assert!(!fixtures.kinds.is_empty(), "kind samples must be present");
            assert!(
                !fixtures.unfilled.is_empty(),
                "unfilled explanations must be present"
            );
            Ok(if fixtures.relations.len() == 12 {
                "12"
            } else {
                "other"
            })
        }
        Scenario::ProjectBehavior => Ok(probe_project_behavior()),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

/// Records each symbol read by a relation while retaining the normal DOM behavior.
#[derive(Clone)]
struct RecordingView<V> {
    /// The production DOM reader.
    inner: V,
    /// Words observed in order across the worker's fills.
    seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl<V: FileView> FileView for RecordingView<V> {
    type Instruments = V::Instruments;

    fn kind(&self, tree: &FileTree<impl Instruments>, at: Position) -> Kind {
        self.inner.kind(tree, at)
    }

    fn children<'t, K>(
        &self,
        tree: &'t FileTree<K>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'t, K, V>
    where
        K: Instruments,
    {
        self.inner.children(tree, at)
    }

    fn parent(&self, tree: &FileTree<impl Instruments>, at: Position) -> Position {
        self.inner.parent(tree, at)
    }

    fn elements(&self, tree: &FileTree<impl Instruments>) -> impl Iterator<Item = Position> {
        self.inner.elements(tree)
    }

    fn property<'t>(
        &self,
        tree: &'t FileTree<impl Instruments>,
        at: Position,
        property: Property,
    ) -> NameText<'t> {
        self.inner.property(tree, at, property)
    }

    fn target<'t>(&self, tree: &'t FileTree<impl Instruments>, at: Position) -> NameText<'t> {
        self.inner.target(tree, at)
    }

    fn span_at(&self, tree: &FileTree<impl Instruments>, at: Position) -> ByteSpan {
        self.inner.span_at(tree, at)
    }

    fn node_cell(&self, file: FileId, at: Position) -> NodeId {
        self.inner.node_cell(file, at)
    }

    fn word(&self, words: &mut Dictionary<impl Instruments>, text: NameText<'_>) -> Symbol {
        self.seen
            .lock()
            .expect("recorded words")
            .push(<&str>::from(text).to_owned());
        self.inner.word(words, text)
    }

    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, Self::Instruments>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut HtmlScratch,
    ) -> HtmlFile<'f, Self::Instruments> {
        self.inner.open(writer, request, scratch)
    }
}

#[test]
fn selected_view_reaches_direct_and_nested_relation_reads() {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let walk = crate::walk_with(
        QuietKit,
        crate::SyntaxService::new(QuietKit),
        crate::build_syntax,
        |inner| RecordingView {
            inner,
            seen: std::sync::Arc::clone(&seen),
        },
    );
    for (relation, expected_rows) in [(Relation::Comment, 1_usize), (Relation::Reference, 2_usize)]
    {
        let summary = FillProbe::new(&walk, QuietKit)
            .fill(
                SourcePath::from("docs/index.html"),
                SyntaxSource(
                    br#"<!--note--><base href="manual/"><a href="guide.html#start">Guide</a>"#,
                ),
                relation,
                all_columns(Count::from(5_usize)),
            )
            .expect("walk and fill selected HTML relation");
        assert_eq!(summary.rows, Count::from(expected_rows));
    }
    assert_eq!(
        seen.lock().expect("recorded words").as_slice(),
        ["note", "docs/manual", "docs/manual/guide.html#start"]
    );
}

/// Prefix the URL chosen by each independent resolver.
struct TaggedTargets(&'static str);

impl ryo_language::Targets for TaggedTargets {
    fn reach_of(&self, written: ryo_language::WrittenTarget<'_>) -> ryo_language::TargetReach {
        ryo_language::TargetsService.reach_of(written)
    }

    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: ryo_language::WrittenTarget<'_>,
    ) -> ryo_language::ResolvedTarget {
        let target = ryo_language::TargetsService.resolve_target(located, written);
        format!("{}{}", self.0, target.as_ref()).into()
    }
}

#[test]
fn selected_source_base_and_attribute_resolvers_reach_reference_rows() {
    use crate::inbound::use_cases::walk::fixtures::CountingKit;
    let reads = CountingKit {
        selected: Some("language.source.prefix".into()),
        ..CountingKit::default()
    };
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let walk = crate::walk_with(
        QuietKit,
        crate::SyntaxService::new(QuietKit),
        |kit, grammar| {
            crate::build_parser(
                kit,
                grammar,
                crate::domain::bases::service::BasesService::new(
                    TaggedTargets("base/"),
                    TaggedTargets("attr/"),
                    kit,
                ),
                ryo_language::SourceTextService::owned(reads.clone()),
            )
        },
        |inner| RecordingView {
            inner,
            seen: std::sync::Arc::clone(&seen),
        },
    );
    let summary = FillProbe::new(&walk, QuietKit)
        .fill(
            SourcePath::from("docs/index.html"),
            SyntaxSource(br#"<base href="manual/"><a href="guide.html">Guide</a>"#),
            Relation::Reference,
            all_columns(Count::from(5_usize)),
        )
        .expect("read selected references");
    assert_eq!(summary.rows, Count::from(2_usize));
    assert_eq!(reads.enters.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(reads.leaves.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(
        seen.lock().expect("recorded targets").as_slice(),
        ["attr/docs/manual", "attr/base/docs/manual/guide.html"]
    );
}

/// Treat a custom attribute as the only URL on anchors.
#[derive(Clone)]
struct CustomLinks {
    /// Underlying vocabulary for ordinary HTML fields.
    grammar: crate::SyntaxService<QuietKit>,
}

/// Use a distinct field order in both the tree and published vocabulary.
fn swap_name_and_namespace(field: Field) -> Field {
    match field {
        Field::Name => Field::Namespace,
        Field::Namespace => Field::Name,
        Field::None
        | Field::Attribute
        | Field::Prefix
        | Field::Value
        | Field::PublicId
        | Field::SystemId
        | Field::DocumentMode => field,
    }
}
impl crate::domain::syntax::interface::Syntax for CustomLinks {
    fn names(&self) -> ryo_language::WalkKinds {
        self.grammar.names()
    }
    fn field_name(&self, field: Field) -> NameText<'static> {
        if field == Field::Value {
            "selected-value".into()
        } else {
            self.grammar.field_name(field)
        }
    }
    fn spells(&self, kind: ryo_language::KindBits) -> ryo_language::TextCarriage {
        if kind
            == crate::domain::syntax::service::kind_bits(Kind::Node(
                crate::domain::nodes::types::Node::Element,
            ))
        {
            ryo_language::TextCarriage::Carries
        } else {
            self.grammar.spells(kind)
        }
    }
    fn completeness(&self, errors: Count) -> ryo_language::FileCompleteness {
        ryo_language::FileCompleteness {
            lexical: ryo_language::SyntaxCompleteness::Incomplete,
            ..self.grammar.completeness(errors)
        }
    }
}

impl crate::domain::syntax::interface::Properties for CustomLinks {
    fn property_id(&self, property: Property) -> ryo_language::PropertyId {
        // Swap the two DOM names to catch a writer or a reader using the default IDs.
        self.grammar.property_id(match property {
            Property::Name => Property::Namespace,
            Property::Namespace => Property::Name,
            Property::Prefix
            | Property::Value
            | Property::PublicId
            | Property::SystemId
            | Property::DocumentMode => property,
        })
    }
    fn property_node(&self, property: Property) -> crate::domain::nodes::types::Node {
        if property == Property::Name {
            crate::domain::nodes::types::Node::Prefix
        } else {
            self.grammar.property_node(property)
        }
    }
    fn field_of_kind(&self, kind: Kind) -> Field {
        if kind == Kind::Node(crate::domain::nodes::types::Node::Prefix) {
            Field::Name
        } else {
            self.grammar.field_of_kind(kind)
        }
    }
}
impl crate::domain::syntax::interface::Attributes for CustomLinks {
    fn url_valued(
        &self,
        element: [NameText<'_>; 2],
        attribute: [NameText<'_>; 2],
    ) -> crate::domain::syntax::types::Reference {
        use crate::domain::syntax::types::Reference;
        if element.map(<&str>::from) == ["http://www.w3.org/1999/xhtml", "a"]
            && attribute.map(<&str>::from) == ["", "data-link"]
        {
            Reference::Url
        } else {
            Reference::Other
        }
    }
}

#[test]
fn selected_attributes_control_both_dom_targets_and_reference_rows() {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let grammar = CustomLinks {
        grammar: crate::SyntaxService::new(QuietKit),
    };
    let walk = crate::walk_with(QuietKit, grammar, crate::build_syntax, |inner| {
        RecordingView {
            inner,
            seen: std::sync::Arc::clone(&seen),
        }
    });
    let selected = crate::domain::syntax::service::kind_bits(Kind::Node(
        crate::domain::nodes::types::Node::Element,
    ));
    assert_eq!(walk.spells(selected), ryo_language::TextCarriage::Carries);
    let names = walk.vocabulary();
    let expected_kinds = crate::domain::syntax::service::kinds()
        .map(crate::domain::syntax::service::kind_name)
        .collect::<Vec<_>>();
    assert_eq!(
        names.kinds.0, expected_kinds,
        "the selected reader preserves generated kind codes"
    );
    assert_eq!(
        names.fields.0.get(5).copied(),
        Some("selected-value".into())
    );
    assert_eq!(names.fields.0.get(3).copied(), Some("name".into()));
    assert_eq!(names.fixed.0.len(), 0);
    let summary = FillProbe::new(&walk, QuietKit)
        .fill(
            SourcePath::from("docs/index.html"),
            SyntaxSource(br#"<a href="default" data-link="chosen">Link</a>"#),
            Relation::Reference,
            all_columns(Count::from(5_usize)),
        )
        .expect("read custom link");
    assert_eq!(summary.rows, Count::from(1_usize));
    assert_eq!(
        seen.lock().expect("recorded words").as_slice(),
        ["docs/chosen"]
    );
}

#[test]
fn selected_dom_encoding_controls_keys_nodes_and_roles() {
    use crate::domain::nodes::types::Node;
    use crate::domain::syntax::service::kind_of;
    use ryo_language::{PropertyText, TreeRead as _, TreeText as _};
    let walk = crate::walk_with(
        QuietKit,
        CustomLinks {
            grammar: crate::SyntaxService::new(QuietKit),
        },
        crate::build_syntax,
        std::convert::identity,
    );
    let source = "<!doctype html><p>x</p>";
    crate::outbound::syntax::fixtures::contract::with_tree(&walk.ports.syntax, source, |tree| {
        let mut scratch = HtmlScratch::default();
        let file = HtmlFile {
            tree,
            source: source.as_bytes().into(),
            file: FileId::from(0_u32),
            line_starts: &mut scratch.line_starts,
            text_scratch: &mut scratch.text_scratch,
        };
        assert_eq!(
            walk.completeness(&file),
            ryo_language::FileCompleteness {
                syntax: ryo_language::SyntaxCompleteness::Complete,
                lexical: ryo_language::SyntaxCompleteness::Incomplete,
            }
        );
        let count = u32::try_from(usize::from(tree.element_count())).expect("small DOM");
        let element = (0..count)
            .map(Position::from)
            .find(|&at| tree.property_of(at, 2_u16.into()) == PropertyText::Recorded("p".into()))
            .expect("custom property ID for the tag name");
        let fields = tree
            .children_of(element)
            .iter()
            .filter_map(|&at| {
                let kind = kind_of(tree.kind_of(at));
                (kind == Kind::Node(Node::Prefix)).then(|| u16::from(tree.field_of(at)))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            fields,
            [3],
            "name projected as a prefix leaf in the swapped name role"
        );
    })
    .expect("parse custom properties");
}

impl crate::domain::syntax::interface::FieldCodes for CustomLinks {
    fn field_bits(&self, field: Field) -> ryo_language::FieldCode {
        self.grammar.field_bits(swap_name_and_namespace(field))
    }
}
