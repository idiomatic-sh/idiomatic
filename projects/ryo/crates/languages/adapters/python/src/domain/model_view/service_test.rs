//! The `view` service's cases: which parts of the model one ask builds.

use super::interface::BuildModel as _;
use super::types::{Built, ModelPart, PartState, SemanticModel};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_lexical::types::{
    ImportOrigin, LexicalModel, NodeClass, ScopeForm, SyntaxForm, TypedTree,
};
use crate::domain::model_names::types::{NameCode, NameTable};
use crate::outbound::syntax::fixtures::model_view::{ModelFixture, viewed};
use ruff_python_ast::AnyNodeRef;
use ryo_language::{ByteSpan, Count, Position};
use ryo_language::{FileId, Instruments, MeasurementCount, OutcomeName, PointName};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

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

fn subject(input: Input) -> Value {
    use crate::domain::model::types::BindingAction;
    use crate::domain::model_flow::types::FlowState;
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
    viewed(
        &mut ModelFixture::new(&ryo_language::testing::trees::factory::new(
            crate::fixtures::contract::QuietKit,
        )),
        "x = y\n",
        FileId::from(0),
        &mut |view| {
            for part in parts {
                crate::domain::model_view::factory::new(&crate::factory::model_lookups(
                    ModelLexicalService,
                    crate::fixtures::contract::QuietKit,
                ))
                .built(&mut model, &mut state, *part, view.tree);
            }
        },
    );
    (state, model.schedule.steps.len())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// A linked provider that deliberately omits the file's name actions.
struct SelectedSchedule<'a> {
    /// Calls for one file across repeated demands.
    calls: &'a std::cell::Cell<usize>,
    /// Optional control action to emit instead of name actions.
    action: Option<crate::domain::model::types::BindingAction>,
}

impl crate::domain::model_schedule::interface::ModelSchedule for SelectedSchedule<'_> {
    fn build(
        &self,
        model: &mut crate::domain::model::types::BindingSchedule,
        source: crate::domain::model_schedule::types::ScheduleSource<'_, '_, '_>,
    ) {
        self.calls.set(self.calls.get().saturating_add(1));
        model.annotations = source.timing;
        model.steps.clear();
        if let Some(action) = self.action {
            let root = crate::domain::model_lexical::constants::MODULE;
            // Open the phase so the unmatched alternative, rather than a missing frame, rejects the second step.
            model.steps.push(crate::domain::model::types::BindingStep {
                occurrence: root,
                phase: root,
                action: crate::domain::model::types::BindingAction::BeginPhase,
            });
            model.steps.push(crate::domain::model::types::BindingStep {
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

fn with_schedule(
    action: Option<crate::domain::model::types::BindingAction>,
    expected: crate::domain::model_flow::types::FlowState,
) -> Value {
    use super::types::ModelBuilder;
    use crate::fixtures::contract::QuietKit;

    let mut model = SemanticModel::default();
    let mut state = Built::default();
    let calls = std::cell::Cell::new(0);
    let probe = FlowProbe::default();
    let bound = crate::domain::model_view::factory::new(&crate::factory::model_lookups(
        ModelLexicalService,
        probe.clone(),
    ));
    let custom = ModelBuilder {
        lexical: bound.lexical,
        declarations: bound.declarations,
        definitions: bound.definitions,
        resolution: bound.resolution,
        schedule: SelectedSchedule {
            calls: &calls,
            action,
        },
        flow: bound.flow,
        names: bound.names,
        routing: bound.routing,
        instruments: probe.clone(),
    };
    viewed(
        &mut ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit)),
        "x = y\n",
        FileId::from(0),
        &mut |view| {
            let mut standard = SemanticModel::default();
            let mut original = Built::default();
            crate::domain::model_view::factory::new(&crate::factory::model_lookups(
                ModelLexicalService,
                QuietKit,
            ))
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
struct SelectedPosition(Position);

impl crate::domain::model_declarations::interface::BindingScopes for SelectedPosition {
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
impl crate::domain::model_resolution::interface::ResolveName for SelectedPosition {
    fn resolve(
        &self,
        _model: &crate::domain::model_definitions::types::DefinitionModel,
        _lexical: &LexicalModel,
        _tree: TypedTree<'_, '_>,
        _at: Position,
        _name: NameCode,
    ) -> Option<Position> {
        Some(self.0)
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

impl ModelLexical for LexicalProbe {
    type Builder<I: Instruments, N: crate::domain::model_names::interface::InternNames> =
        crate::domain::model_lexical::types::LexicalBuilder<I, Self, N>;

    fn index_of(&self, at: Position) -> Count {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        ModelLexicalService.index_of(at)
    }
    fn id_of<'a>(&self, node: impl Into<AnyNodeRef<'a>>) -> Position {
        ModelLexicalService.id_of(node)
    }
    fn parent_of(&self, tree: TypedTree<'_, '_>, at: Position) -> Position {
        ModelLexicalService.parent_of(tree, at)
    }
    fn subtree_end_of(&self, tree: TypedTree<'_, '_>, at: Position) -> Position {
        ModelLexicalService.subtree_end_of(tree, at)
    }
    fn span_of(&self, tree: TypedTree<'_, '_>, at: Position) -> ByteSpan {
        ModelLexicalService.span_of(tree, at)
    }
    fn node_at<'a>(&self, tree: TypedTree<'_, 'a>, at: Position) -> Option<AnyNodeRef<'a>> {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        ModelLexicalService.node_at(tree, at)
    }
    fn entry<T>(&self, column: &[T], at: Position) -> T
    where
        T: Copy + Default,
    {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        ModelLexicalService.entry(column, at)
    }
    fn put<T>(&self, column: &mut [T], at: Position, value: T) {
        ModelLexicalService.put(column, at, value);
    }
    fn scope_at(&self, model: &LexicalModel, at: Position) -> Position {
        ModelLexicalService.scope_at(model, at)
    }
    fn name_of(&self, model: &LexicalModel, at: Position) -> NameCode {
        ModelLexicalService.name_of(model, at)
    }
    fn scope_form(&self, class: NodeClass) -> Option<ScopeForm> {
        ModelLexicalService.scope_form(class)
    }
    fn syntax_form(&self, class: NodeClass) -> SyntaxForm {
        ModelLexicalService.syntax_form(class)
    }
    fn opened(
        &self,
        model: &mut LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        name: NameCode,
        origin: Option<ImportOrigin>,
    ) {
        ModelLexicalService.opened(model, tree, at, name, origin);
    }
}

/// Return a distinctive code only when asked for the undotted head of an import.
struct ImportHead;

impl crate::domain::model_names::interface::FindName for ImportHead {
    fn find(&self, _table: &NameTable, text: ryo_language::NameText<'_>) -> Option<NameCode> {
        (<&str>::from(text) == "package").then_some(NameCode(47))
    }
}

fn with_lookups() -> Value {
    use crate::domain::model_declarations::types::DeclarationsBuilder;
    use crate::domain::model_definitions::types::DefinitionsBuilder;
    use crate::domain::model_resolution::types::ResolutionBuilder;
    use crate::fixtures::contract::QuietKit;

    let declarations = LexicalProbe::default();
    let definitions = LexicalProbe::default();
    let resolution = LexicalProbe::default();
    let bound = crate::domain::model_view::factory::new(&crate::factory::model_lookups(
        ModelLexicalService,
        QuietKit,
    ));
    let custom = super::types::ModelBuilder {
        lexical: bound.lexical,
        declarations: DeclarationsBuilder {
            lexical: declarations.clone(),
            binding_scopes: SelectedPosition(Position::from(31)),
            instruments: QuietKit,
        },
        definitions: DefinitionsBuilder {
            lexical: definitions.clone(),
            declarations: SelectedPosition(Position::from(32)),
            names: ImportHead,
            instruments: QuietKit,
        },
        resolution: ResolutionBuilder {
            lexical: resolution.clone(),
            resolution: SelectedPosition(Position::from(33)),
            instruments: QuietKit,
        },
        schedule: bound.schedule,
        flow: bound.flow,
        names: bound.names,
        routing: bound.routing,
        instruments: QuietKit,
    };
    let mut model = SemanticModel::default();
    let mut state = Built::default();
    viewed(
        &mut ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit)),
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
    use crate::domain::lexical_facts::interface::LexicalFactsServicePort as _;
    use crate::domain::model_declarations::interface::BindingScopes as _;
    use crate::domain::model_definitions::interface::ModelDefinitionsServicePort as _;
    use crate::domain::model_resolution::interface::{
        ModelResolutionServicePort as _, ResolveName as _,
    };
    use crate::domain::model_view::interface::SemanticsAccess as _;
    use crate::fixtures::contract::QuietKit;
    use crate::outbound::syntax::fixtures::model_view::{IndexedModel, module};
    const POINT: &str =
        "ryo_python::domain::model_resolution::service::ModelResolutionService.resolve";

    let probe = LexicalProbe::default();
    let point = ryo_replay::PointProbe::new(POINT);
    let lookups = crate::factory::model_lookups(probe.clone(), point.worker().at_point(POINT));
    let builder = crate::domain::model_view::factory::new(&lookups);
    let facts = crate::factory::lexical_facts(
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        &lookups,
    );
    let mut fixture = ModelFixture::new(&ryo_language::testing::trees::factory::new(QuietKit));
    let parsed = module(crate::fixtures::contracts::REBIND, fixture.settings);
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
        Some(target)
    );
    assert_eq!(probe.take_calls(), 1);
    let name = ModelLexicalService.name_of(&model.lexical, occurrence);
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
    assert_eq!(single, Some(target));
    assert!(probe.take_calls() > 0);
    assert_eq!(
        lookups
            .declarations
            .binding_scope(&model.lexical, read.tree, target, name),
        Position::from(0)
    );
    assert!(probe.take_calls() > 0);
    let found = lookups
        .definitions
        .definition_of(&model.definitions, target)
        .expect("second assignment");
    assert_eq!(u32::from(found.named.start), 6);
    assert_eq!(probe.take_calls(), 1);
    assert_eq!(facts.scope_row(read, occurrence), None);
    assert!(probe.take_calls() > 0);
    (state, model.schedule.steps.len())
}
