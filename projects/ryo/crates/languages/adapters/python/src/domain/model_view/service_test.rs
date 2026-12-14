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
];

fn subject(input: Input) -> Value {
    use crate::domain::model::types::BindingAction;
    use crate::domain::model_flow::types::FlowState;
    let parts = match input {
        Request::Standard(parts) => parts,
        Request::SelectedLookups => return with_lookups(),
        Request::EmptySchedule => return with_schedule(None, FlowState::Complete),
        Request::BrokenSchedule => {
            return with_schedule(Some(BindingAction::EndAlternatives), FlowState::Incomplete);
        }
    };
    let mut model = SemanticModel::default();
    let mut state = Built::default();
    viewed(
        &mut ModelFixture::new(&ryo_language::FileTreeFactory::new(
            crate::fixtures::contract::QuietKit,
        )),
        "x = y\n",
        FileId::from(0),
        &mut |view| {
            for part in parts {
                crate::factory::model_builder(&crate::factory::model_lookups(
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
    nested_lookups();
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
    let bound = crate::factory::model_builder(&crate::factory::model_lookups(probe.clone()));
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
        &mut ModelFixture::new(&ryo_language::FileTreeFactory::new(QuietKit)),
        "x = y\n",
        FileId::from(0),
        &mut |view| {
            let mut standard = SemanticModel::default();
            let mut original = Built::default();
            crate::factory::model_builder(&crate::factory::model_lookups(QuietKit)).built(
                &mut standard,
                &mut original,
                ModelPart::Flow,
                view.tree,
            );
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
#[derive(Clone, Copy)]
struct LexicalProbe<'a>(&'a std::cell::Cell<usize>);

impl ModelLexical for LexicalProbe<'_> {
    type Builder<
        I: Instruments,
        L: ModelLexical,
        N: crate::domain::model_names::interface::InternNames,
    > = crate::domain::model_lexical::types::LexicalBuilder<I, L, N>;
    fn index_of(&self, at: Position) -> Count {
        self.0.set(self.0.get().saturating_add(1));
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
        self.0.set(self.0.get().saturating_add(1));
        ModelLexicalService.node_at(tree, at)
    }
    fn entry<T>(&self, column: &[T], at: Position) -> T
    where
        T: Copy + Default,
    {
        self.0.set(self.0.get().saturating_add(1));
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

    let declarations = std::cell::Cell::new(0);
    let definitions = std::cell::Cell::new(0);
    let resolution = std::cell::Cell::new(0);
    let bound = crate::factory::model_builder(&crate::factory::model_lookups(QuietKit));
    let custom = super::types::ModelBuilder {
        lexical: bound.lexical,
        declarations: DeclarationsBuilder {
            lexical: LexicalProbe(&declarations),
            declarations: SelectedPosition(Position::from(31)),
            instruments: QuietKit,
        },
        definitions: DefinitionsBuilder {
            lexical: LexicalProbe(&definitions),
            declarations: SelectedPosition(Position::from(32)),
            names: ImportHead,
            instruments: QuietKit,
        },
        resolution: ResolutionBuilder {
            lexical: LexicalProbe(&resolution),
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
        &mut ModelFixture::new(&ryo_language::FileTreeFactory::new(QuietKit)),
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
    assert!(declarations.get() > 0);
    assert!(definitions.get() > 0);
    assert!(resolution.get() > 0);
    assert!(
        model
            .definitions
            .all
            .iter()
            .any(|definition| definition.name == NameCode(47))
    );
    (state, model.schedule.steps.len())
}

/// The whole-file pass can use ordinary traversal while each nested lookup uses its own reader.
fn nested_lookups() {
    use crate::domain::model_declarations::interface::BindingScopes as _;
    use crate::domain::model_definitions::interface::ModelDefinitionsServicePort as _;
    use crate::domain::model_names::service::ModelNamesService;
    use crate::domain::model_resolution::interface::ResolveName as _;
    use crate::domain::model_view::interface::SemanticsAccess as _;
    use crate::fixtures::contract::QuietKit;
    use crate::outbound::syntax::fixtures::model_view::{IndexedModel, module};
    use std::cell::Cell;
    const POINT: &str =
        "ryo_python::domain::model_resolution::service::ModelResolutionService.resolve";

    let mut fixture = ModelFixture::new(&ryo_language::FileTreeFactory::new(QuietKit));
    let parsed = module(crate::fixtures::contracts::REBIND, fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut file = indexed.view(&mut fixture, FileId::from(0));
    let read = file.semantics(ModelPart::Lexical);
    let lexical = &read.model.lexical;
    let name = ModelLexicalService.name_of(lexical, Position::from(8));
    let target = Position::from(5);
    let scopes = Cell::new(0);
    let positions = Cell::new(0);
    let reads = Cell::new(0);
    let declarations =
        crate::domain::model_declarations::factory::new(LexicalProbe(&scopes), QuietKit);
    assert_eq!(
        declarations.binding_scope(lexical, read.tree, target, name),
        Position::from(0)
    );
    assert!(scopes.get() > 0);

    let definitions = crate::domain::model_definitions::factory::new(
        LexicalProbe(&positions),
        declarations.clone(),
        QuietKit,
    );
    let found = definitions
        .definition_of(&read.model.definitions, target)
        .expect("second assignment");
    assert_eq!(u32::from(found.named.start), 6);
    assert_eq!(positions.get(), 1);

    let point = ryo_replay::PointProbe::new(POINT);
    let resolution = crate::domain::model_resolution::factory::new(
        LexicalProbe(&reads),
        declarations,
        definitions,
        ModelNamesService,
        point.worker().at_point(POINT),
    );
    let result = point
        .verify_once(|| {
            resolution.resolve(
                &read.model.definitions,
                lexical,
                read.tree,
                Position::from(8),
                name,
            )
        })
        .expect("one recorded lookup");
    assert_eq!(result, Some(target));
    assert!(reads.get() > 0);
}
