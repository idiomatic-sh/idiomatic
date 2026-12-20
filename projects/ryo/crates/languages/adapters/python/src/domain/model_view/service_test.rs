//! The `view` service's cases: which parts of the model one ask builds.
use super::interface::{BindingPasses, ModelViewServicePort};
use super::types::{Built, ModelPart, PartState, SemanticModel};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::lexical_facts::interface::LexicalFactsServicePort as _;
use crate::domain::lexical_facts::types::ScopeRowMatch;
use crate::domain::model::types::{BindingAction, BindingSchedule, BindingStep};
use crate::domain::model_declarations::interface::BindingScopesServicePort;

use crate::domain::model_definitions::interface::ModelDefinitionsServicePort as _;
use crate::domain::model_definitions::types::{DefinitionModel, FoundDefinition};
use crate::domain::model_flow::types::FlowState;
use crate::domain::model_lexical::interface::{BuildLexicalServicePort, ModelLexicalServicePort};
use crate::domain::model_lexical::types::FoundNode;
use crate::domain::model_lexical::types::{
    AliasOrigin, LexicalModel, NodeClass, ScopeOpening, SyntaxForm, TypedTree,
};
use crate::domain::model_names::interface::FindNameServicePort;
use crate::domain::model_names::types::{FoundName, NameCode, NameTable};
use crate::domain::model_resolution::interface::{
    ModelResolutionServicePort as _, ResolveNameServicePort,
};
use crate::domain::model_resolution::types::ResolvedBinding;

use crate::domain::model_schedule::interface::ModelScheduleServicePort;
use crate::domain::model_schedule::types::ScheduleSource;

use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::{IndexedModel, ModelFixture};
use ruff_python_ast::AnyNodeRef;
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::NameText;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_replay::PointProbe;
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The parts asked for, in order.
type Input = Request;

/// Requested passes and the provider used to satisfy them.
#[derive(Clone, Copy, Debug)]
enum Request {
    /// Use the linked walk's ordinary schedule.
    Standard(&'static [ModelPart]),
    /// Substitute an empty schedule and demand flow twice.
    EmptySchedule,
    /// Supply an unmatched alternative to the frame interpreter.
    BrokenSchedule,
    /// Route declaration, definition, and resolution passes through test policies.
    SelectedLookups,
    /// Share one caller-selected reader across all nested lookups.
    NestedLookups,
}
/// What is built after the asks, and how many steps the schedule has.
type Value = (Built, usize);
type Failure = ();

/// No part built.
const PENDING: Built = Built {
    lexical: PartState::Pending,
    resolution: PartState::Pending,
    flow: PartState::Pending,
    reads_by_name: PartState::Pending,
    shadows_by_binding: PartState::Pending,
    reads_by_node: PartState::Pending,
};

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("asking_for_nothing_builds_nothing"),
        word: Word::Succeeds,
        input: || Request::Standard(&[ModelPart::Nothing]),
        expect: Expect::Value((PENDING, 0)),
    },
    Case {
        name: CaseName("the_lexical_part_is_built_without_the_flow"),
        word: Word::Succeeds,
        input: || Request::Standard(&[ModelPart::Lexical]),
        expect: Expect::Value((
            Built {
                lexical: PartState::Ready,
                ..PENDING
            },
            0,
        )),
    },
    Case {
        name: CaseName("the_resolution_is_built_only_when_asked_for"),
        word: Word::Succeeds,
        input: || Request::Standard(&[ModelPart::Resolution]),
        expect: Expect::Value((
            Built {
                lexical: PartState::Ready,
                resolution: PartState::Ready,
                ..PENDING
            },
            0,
        )),
    },
    Case {
        name: CaseName("the_flow_part_builds_the_lexical_part_first"),
        word: Word::Succeeds,
        input: || Request::Standard(&[ModelPart::Flow, ModelPart::Lexical]),
        expect: Expect::Value((
            Built {
                lexical: PartState::Ready,
                flow: PartState::Ready,
                ..PENDING
            },
            4,
        )),
    },
    Case {
        name: CaseName("the_reads_are_listed_by_name_only_when_one_name_is_asked_for"),
        word: Word::Succeeds,
        input: || Request::Standard(&[ModelPart::ReadsByName]),
        expect: Expect::Value((
            Built {
                lexical: PartState::Ready,
                flow: PartState::Ready,
                reads_by_name: PartState::Ready,
                ..PENDING
            },
            4,
        )),
    },
    Case {
        name: CaseName("the_shadows_are_listed_by_binding_only_when_one_binding_is_asked_for"),
        word: Word::Succeeds,
        input: || Request::Standard(&[ModelPart::Flow, ModelPart::ShadowsByBinding]),
        expect: Expect::Value((
            Built {
                lexical: PartState::Ready,
                flow: PartState::Ready,
                shadows_by_binding: PartState::Ready,
                ..PENDING
            },
            4,
        )),
    },
    Case {
        name: CaseName(
            "the_reads_are_listed_by_name_expression_only_when_the_path_of_one_read_is_asked_for",
        ),
        word: Word::Succeeds,
        input: || Request::Standard(&[ModelPart::ReadsByNode]),
        expect: Expect::Value((
            Built {
                lexical: PartState::Ready,
                flow: PartState::Ready,
                reads_by_node: PartState::Ready,
                ..PENDING
            },
            4,
        )),
    },
    Case {
        name: CaseName("the_selected_schedule_controls_flow_and_runs_only_once_per_file"),
        word: Word::Succeeds,
        input: || Request::EmptySchedule,
        expect: Expect::Value((
            Built {
                lexical: PartState::Ready,
                flow: PartState::Ready,
                reads_by_name: PartState::Ready,
                ..PENDING
            },
            0,
        )),
    },
    Case {
        name: CaseName("an_unmatched_end_alternative_leaves_flow_incomplete"),
        word: Word::Succeeds,
        input: || Request::BrokenSchedule,
        expect: Expect::Value((
            Built {
                lexical: PartState::Ready,
                flow: PartState::Ready,
                reads_by_name: PartState::Ready,
                ..PENDING
            },
            2,
        )),
    },
    Case {
        name: CaseName("the_selected_scopes_and_resolver_determine_the_whole_file_model"),
        word: Word::Succeeds,
        input: || Request::SelectedLookups,
        expect: Expect::Value((
            Built {
                lexical: PartState::Ready,
                resolution: PartState::Ready,
                ..PENDING
            },
            0,
        )),
    },
    Case {
        name: CaseName("nested_lookups_share_the_selected_lexical_reader"),
        word: Word::Succeeds,
        input: || Request::NestedLookups,
        expect: Expect::Value((
            Built {
                lexical: PartState::Ready,
                resolution: PartState::Ready,
                ..PENDING
            },
            0,
        )),
    },
];

fn subject(service: &impl ModelViewServicePort, input: Input) -> Value {
    let parts = match input {
        Request::Standard(parts) => parts,
        Request::SelectedLookups => return with_lookups(),
        Request::NestedLookups => return nested_lookups(),
        Request::EmptySchedule => return with_schedule(None, FlowState::Complete),
        Request::BrokenSchedule => {
            return with_schedule(Some(BindingAction::EndAlternatives), FlowState::Incomplete);
        }
    };
    let mut model = SemanticModel::default();
    let mut state = Built::default();
    model_view::viewed(
        &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
        "x = y\n",
        FileId::from(0),
        &mut |view| {
            for part in parts {
                service.built(&mut model, &mut state, *part, view.tree);
            }
        },
    );
    (state, model.schedule.steps.len())
}

fn check(service: &impl ModelViewServicePort) {
    assert_eq!(
        subject(
            service,
            Request::Standard(&[ModelPart::Lexical, ModelPart::Nothing, ModelPart::Lexical])
        ),
        (
            Built {
                lexical: PartState::Ready,
                ..PENDING
            },
            0
        )
    );
}
#[test]
fn succeeds() {
    let service =
        crate::fixtures::contracts::model_lookups(crate::fixtures::contracts::scopes(), QuietKit)
            .builder();
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// A linked provider that deliberately omits the file's name actions.
#[derive(Clone)]
struct SelectedSchedule<'a> {
    /// Calls for one file across repeated demands.
    calls: &'a Cell<usize>,
    /// Optional control action to emit instead of name actions.
    action: Option<BindingAction>,
}

impl ModelScheduleServicePort for SelectedSchedule<'_> {
    fn build(&self, model: &mut BindingSchedule, source: ScheduleSource<'_, '_, '_>) {
        self.calls.set(self.calls.get().saturating_add(1));
        model.annotations = source.timing;
        model.steps.clear();
        if let Some(action) = self.action {
            let root = crate::domain::model_lexical::constants::MODULE;
            // Open the phase so the unmatched alternative, rather than a missing frame, rejects the second step.
            model.steps.push(BindingStep {
                occurrence: root,
                phase: root,
                action: BindingAction::BeginPhase,
            });
            model.steps.push(BindingStep {
                occurrence: root,
                phase: root,
                action,
            });
        }
    }
}

/// Only the selected flow pass and its nested stages contribute to this counter.
#[derive(Clone, Debug, Default)]
struct FlowProbe(Arc<AtomicUsize>);

impl Instruments for FlowProbe {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        self.check(point, true);
        point
    }
    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        self.check(start, false);
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

impl FlowProbe {
    /// Assert proper nesting on both successful traversal and an incomplete schedule.
    fn check(&self, point: PointName, entering: bool) {
        let flow = PointName::from("ryo_python::domain::model_flow::service::FlowBuilder.build");
        let mutations = PointName::from(
            "ryo_python::domain::model_reaching::service::MutationBuilder.list_mutations",
        );
        let frames = PointName::from(
            "ryo_python::domain::model_frames::service::FrameInterpreter.interpret",
        );
        if [flow, mutations, frames].contains(&point) {
            let events = [
                (flow, true),
                (mutations, true),
                (mutations, false),
                (frames, true),
                (frames, false),
                (flow, false),
            ];
            assert_eq!(
                events.get(self.0.fetch_add(1, Ordering::SeqCst)),
                Some(&(point, entering))
            );
        }
    }
}

fn with_schedule(action: Option<BindingAction>, expected: FlowState) -> Value {
    let mut model = SemanticModel::default();
    let mut state = Built::default();
    let calls = Cell::new(0);
    let probe = FlowProbe::default();
    let bound = crate::fixtures::contracts::model_lookups(
        crate::fixtures::contracts::scopes(),
        probe.clone(),
    );
    let custom = crate::domain::model_view::factory::new(
        BindingPasses {
            lexical: bound.lexical_pass(),
            declarations: bound
                .declarations_pass(bound.lexical.clone(), bound.declarations.clone()),
            definitions: bound.definitions_pass(
                bound.lexical.clone(),
                bound.declarations.clone(),
                bound.names.clone(),
            ),
            resolution: bound.resolution_pass(bound.lexical.clone(), bound.resolution.clone()),
        },
        SelectedSchedule {
            calls: &calls,
            action,
        },
        bound.flow(),
        bound.names.clone(),
        bound.definitions.clone(),
        probe.clone(),
    );
    model_view::viewed(
        &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
        "x = y\n",
        FileId::from(0),
        &mut |view| {
            let mut standard = SemanticModel::default();
            let mut original = Built::default();
            crate::fixtures::contracts::model_lookups(
                crate::fixtures::contracts::scopes(),
                QuietKit,
            )
            .builder()
            .built(&mut standard, &mut original, ModelPart::Flow, view.tree);
            assert_eq!(standard.flow.reads.len(), 1);
            custom.built(&mut model, &mut state, ModelPart::Lexical, view.tree);
            assert_eq!(calls.get(), 0);
            custom.built(&mut model, &mut state, ModelPart::Flow, view.tree);
            assert_eq!(calls.get(), 1);
            assert_eq!(model.flow.state, expected);
            assert_eq!(probe.0.load(Ordering::SeqCst), 6);
            custom.built(&mut model, &mut state, ModelPart::Flow, view.tree);
            custom.built(&mut model, &mut state, ModelPart::ReadsByName, view.tree);
            assert_eq!(calls.get(), 1);
            assert_eq!(model.flow.reads.len(), 0);
            assert_eq!(state.reads_by_name, PartState::Ready);
        },
    );
    (state, model.schedule.steps.len())
}

/// Distinct positions make bypass of any one of the three policies observable.
#[derive(Clone)]
struct SelectedPosition(Position);

impl BindingScopesServicePort for SelectedPosition {
    fn binding_scope(
        &self,
        _model: &LexicalModel,
        _tree: TypedTree<'_, '_>,
        _at: Position,
        _name: NameCode,
    ) -> Position {
        self.0
    }
}
impl ResolveNameServicePort for SelectedPosition {
    fn resolve(
        &self,
        _model: &DefinitionModel,
        _lexical: &LexicalModel,
        _tree: TypedTree<'_, '_>,
        _at: Position,
        _name: NameCode,
    ) -> ResolvedBinding {
        ResolvedBinding::Bound(self.0)
    }
}

/// Track the exact reader selected by each pass, without changing the parser's data.
#[derive(Clone, Default)]
struct LexicalProbe(Arc<AtomicUsize>);

impl LexicalProbe {
    /// Return and reset this instance's calls between independent demands.
    fn take_calls(&self) -> usize {
        self.0.swap(0, Ordering::SeqCst)
    }
}

impl BuildLexicalServicePort for LexicalProbe {
    fn build(&self, model: &mut LexicalModel, names: &mut NameTable, tree: TypedTree<'_, '_>) {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        crate::fixtures::contracts::scopes().build(model, names, tree);
    }
}

impl ModelLexicalServicePort for LexicalProbe {
    fn index_of(&self, at: Position) -> Count {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        crate::fixtures::contracts::scopes().index_of(at)
    }
    fn id_of<'a>(&self, node: impl Into<AnyNodeRef<'a>>) -> Position {
        crate::fixtures::contracts::scopes().id_of(node)
    }
    fn parent_of(&self, tree: TypedTree<'_, '_>, at: Position) -> Position {
        crate::fixtures::contracts::scopes().parent_of(tree, at)
    }
    fn subtree_end_of(&self, tree: TypedTree<'_, '_>, at: Position) -> Position {
        crate::fixtures::contracts::scopes().subtree_end_of(tree, at)
    }
    fn span_of(&self, tree: TypedTree<'_, '_>, at: Position) -> ByteSpan {
        crate::fixtures::contracts::scopes().span_of(tree, at)
    }
    fn node_at<'a>(&self, tree: TypedTree<'_, 'a>, at: Position) -> FoundNode<'a> {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        crate::fixtures::contracts::scopes().node_at(tree, at)
    }
    fn entry<T>(&self, column: &[T], at: Position) -> T
    where
        T: Copy + Default,
    {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        crate::fixtures::contracts::scopes().entry(column, at)
    }
    fn put<T>(&self, column: &mut [T], at: Position, value: T) {
        crate::fixtures::contracts::scopes().put(column, at, value);
    }
    fn scope_at(&self, model: &LexicalModel, at: Position) -> Position {
        crate::fixtures::contracts::scopes().scope_at(model, at)
    }
    fn name_of(&self, model: &LexicalModel, at: Position) -> NameCode {
        crate::fixtures::contracts::scopes().name_of(model, at)
    }
    fn scope_form(&self, class: NodeClass) -> ScopeOpening {
        crate::fixtures::contracts::scopes().scope_form(class)
    }
    fn syntax_form(&self, class: NodeClass) -> SyntaxForm {
        crate::fixtures::contracts::scopes().syntax_form(class)
    }
    fn opened(
        &self,
        model: &mut LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        name: NameCode,
        origin: AliasOrigin,
    ) {
        crate::fixtures::contracts::scopes().opened(model, tree, at, name, origin);
    }
}

/// Return a distinctive code only when asked for the undotted head of an import.
#[derive(Clone)]
struct ImportHead;

impl FindNameServicePort for ImportHead {
    fn find(&self, _table: &NameTable, text: NameText<'_>) -> FoundName {
        FoundName::from((<&str>::from(text) == "package").then_some(NameCode(47)))
    }
}

fn with_lookups() -> Value {
    let declarations = LexicalProbe::default();
    let definitions = LexicalProbe::default();
    let resolution = LexicalProbe::default();
    let bound =
        crate::fixtures::contracts::model_lookups(crate::fixtures::contracts::scopes(), QuietKit);
    let custom = crate::domain::model_view::factory::new(
        BindingPasses {
            lexical: bound.lexical_pass(),
            declarations: bound
                .declarations_pass(declarations.clone(), SelectedPosition(Position::from(31))),
            definitions: bound.definitions_pass(
                definitions.clone(),
                SelectedPosition(Position::from(32)),
                ImportHead,
            ),
            resolution: bound
                .resolution_pass(resolution.clone(), SelectedPosition(Position::from(33))),
        },
        bound.schedule(),
        bound.flow(),
        bound.names.clone(),
        bound.definitions.clone(),
        QuietKit,
    );
    let mut model = SemanticModel::default();
    let mut state = Built::default();
    model_view::viewed(
        &mut ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit)),
        "x = 1\ndel x\nx\nimport package.library\n",
        FileId::from(0),
        &mut |view| {
            custom.built(&mut model, &mut state, ModelPart::Resolution, view.tree);
        },
    );
    assert_eq!(
        model.lexical.hazards.first().map(|hazard| hazard.scope),
        Some(Position::from(31))
    );
    assert_eq!(
        model
            .definitions
            .all
            .first()
            .map(|definition| definition.owner),
        Some(Position::from(32))
    );
    assert!(model.resolution.resolved.contains(&Position::from(33)));
    assert!(declarations.take_calls() > 0);
    assert!(definitions.take_calls() > 0);
    assert!(resolution.take_calls() > 0);
    assert!(
        model
            .definitions
            .all
            .iter()
            .any(|definition| definition.name == NameCode(47))
    );
    (state, model.schedule.steps.len())
}

/// Bind one reader at the production root and observe its use by every nested lookup.
fn nested_lookups() -> Value {
    const POINT: &str =
        "ryo_python::domain::model_resolution::service::ModelResolutionService.resolve";

    let probe = LexicalProbe::default();
    let point = PointProbe::new(POINT);
    let lookups =
        crate::fixtures::contracts::model_lookups(probe.clone(), point.worker().at_point(POINT));
    let builder = lookups.builder();
    let facts = crate::fixtures::contracts::lexical_facts(
        crate::fixtures::contracts::spelling(),
        crate::fixtures::contracts::nodes(),
        &lookups,
    );
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let parsed = model_view::module(crate::fixtures::contracts::REBIND, fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut file = indexed.view(&mut fixture, FileId::from(0));
    let read = file.semantics(ModelPart::Lexical);
    let mut state = Built::default();
    let mut model = SemanticModel::default();
    let target = Position::from(5);
    let occurrence = Position::from(8);
    point
        .verify_once(|| builder.built(&mut model, &mut state, ModelPart::Resolution, read.tree))
        .expect("one recorded lookup");
    assert!(probe.take_calls() > 0);
    assert_eq!(
        lookups
            .resolution
            .resolved_at(&model.resolution, occurrence),
        ResolvedBinding::Bound(target)
    );
    assert_eq!(probe.take_calls(), 1);
    let name = crate::fixtures::contracts::scopes().name_of(&model.lexical, occurrence);
    let single = point
        .verify_once(|| {
            lookups.resolution.resolve(
                &model.definitions,
                &model.lexical,
                read.tree,
                occurrence,
                name,
            )
        })
        .expect("one individual lookup");
    assert_eq!(single, ResolvedBinding::Bound(target));
    assert!(probe.take_calls() > 0);
    assert_eq!(
        lookups
            .declarations
            .binding_scope(&model.lexical, read.tree, target, name),
        Position::from(0)
    );
    assert!(probe.take_calls() > 0);
    let FoundDefinition::Defined(found) = lookups
        .definitions
        .definition_of(&model.definitions, target)
    else {
        panic!("second assignment");
    };
    assert_eq!(u32::from(found.named.start), 6);
    assert_eq!(probe.take_calls(), 1);
    assert_eq!(facts.scope_row(read, occurrence), ScopeRowMatch::NotScope);
    assert!(probe.take_calls() > 0);
    (state, model.schedule.steps.len())
}
