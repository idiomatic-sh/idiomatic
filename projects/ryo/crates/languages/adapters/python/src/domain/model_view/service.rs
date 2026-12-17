//! Lazily build and read the provider's selected semantic stages.
use super::interface::{BindingPasses, ModelViewServicePort};
use super::types::{Built, ModelPart, ModelRead, PartState, PythonFile, SemanticModel};
use crate::domain::model::types::BindingAnnotationTiming;
use crate::domain::model_declarations::interface::BuildDeclarationsServicePort;
use crate::domain::model_definitions::interface::{
    BuildDefinitionsServicePort, ModelDefinitionsServicePort,
};
use crate::domain::model_definitions::types::Routing;
use crate::domain::model_flow::interface::{FlowIndexServicePort, ModelFlowServicePort};
use crate::domain::model_lexical::interface::BuildLexicalServicePort;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_names::interface::ModelNamesServicePort;
use crate::domain::model_reaching::types::FlowSource;
use crate::domain::model_resolution::interface::BuildResolutionServicePort;
use crate::domain::model_schedule::constants::LAZY_ANNOTATIONS_FROM;
use crate::domain::model_schedule::interface::ModelScheduleServicePort;
use crate::domain::model_schedule::types::ScheduleSource;
use ryo_language::Instruments;
use ryo_language::PointName;

/// Materializes the file's requested stages once with the provider's bound passes.
#[derive(Clone, Debug)]
pub(super) struct ModelViewService<I, L, C, D, R, S, F, N, A> {
    /// Lexical operations.
    lexical: L,
    /// Declarations operations.
    declarations: C,
    /// Definitions operations.
    definitions: D,
    /// Resolution operations.
    resolution: R,
    /// Schedule operations.
    schedule: S,
    /// Flow operations.
    flow: F,
    /// Names operations.
    names: N,
    /// Redirect nonlocal bindings after the initial pass.
    routing: A,

    /// Provider kit.
    instruments: I,
}
impl<I: Instruments, L, C, D, R, S, F, N, A> ModelViewService<I, L, C, D, R, S, F, N, A> {
    /// Bind the ordered passes to this worker.
    pub(super) fn new(
        passes: BindingPasses<L, C, D, R>,
        schedule: S,
        flow: F,
        names: N,
        routing: A,
        instruments: I,
    ) -> Self {
        let BindingPasses {
            lexical,
            declarations,
            definitions,
            resolution,
        } = passes;
        Self {
            lexical,
            declarations,
            definitions,
            resolution,
            schedule,
            flow,
            names,
            routing,
            instruments,
        }
    }
}
impl<
    I: Instruments,
    L: BuildLexicalServicePort,
    C: BuildDeclarationsServicePort,
    D: BuildDefinitionsServicePort,
    A: ModelDefinitionsServicePort,
    R: BuildResolutionServicePort,
    S: ModelScheduleServicePort,
    F: ModelFlowServicePort,
    N: ModelNamesServicePort,
> ModelViewServicePort for ModelViewService<I, L, C, D, R, S, F, N, A>
{
    type Instruments = I;
    fn index(&self) -> &impl FlowIndexServicePort {
        &self.flow
    }
    fn read<'a>(&self, file: &'a mut PythonFile<'_>, part: ModelPart) -> ModelRead<'a> {
        let tree = file.syntax.tree;
        self.built(file.model, &mut file.built, part, tree);
        ModelRead {
            model: file.model,
            table: file.syntax.table,
            tree,
            file: file.syntax.file,
            syntax: file.syntax.completeness.syntax,
        }
    }
    fn built(
        &self,
        model: &mut SemanticModel,
        built: &mut Built,
        part: ModelPart,
        tree: TypedTree<'_, '_>,
    ) {
        if part != ModelPart::Nothing && built.lexical == PartState::Pending {
            let mark = self.instruments.enter(PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ModelBuilder.prepare_lexical)
            )));
            self.names.clear_words(model.words.get_mut());
            self.lexical
                .build(&mut model.lexical, &mut model.names, tree);
            self.declarations.build(&mut model.lexical, tree);
            self.definitions
                .build(&mut model.definitions, &model.lexical, &model.names, tree);
            if self
                .routing
                .routed(&mut model.lexical, &model.definitions, tree)
                == Routing::Moved
            {
                self.definitions
                    .build(&mut model.definitions, &model.lexical, &model.names, tree);
            }
            built.lexical = PartState::Ready;
            self.instruments.leave(mark, &[]);
        }
        if part == ModelPart::Resolution && built.resolution == PartState::Pending {
            self.resolution.build(
                &mut model.resolution,
                &model.definitions,
                &model.lexical,
                tree,
            );
            built.resolution = PartState::Ready;
        }
        let flows = matches!(
            part,
            ModelPart::Flow
                | ModelPart::ReadsByName
                | ModelPart::ShadowsByBinding
                | ModelPart::ReadsByNode
        );
        if flows && built.flow == PartState::Pending {
            let deferred = model.target >= LAZY_ANNOTATIONS_FROM
                || tree.annotations == BindingAnnotationTiming::Deferred;
            let timing = if deferred {
                BindingAnnotationTiming::Deferred
            } else {
                BindingAnnotationTiming::Immediate
            };
            self.schedule.build(
                &mut model.schedule,
                ScheduleSource {
                    lexical: &model.lexical,
                    definitions: &model.definitions,
                    tree,
                    timing,
                },
            );
            self.flow.build(
                &mut model.flow,
                FlowSource {
                    names: &model.names,
                    lexical: &model.lexical,
                    definitions: &model.definitions,
                    schedule: &model.schedule,
                    tree,
                },
            );
            built.flow = PartState::Ready;
        }
        if part == ModelPart::ReadsByName && built.reads_by_name == PartState::Pending {
            self.flow.list_reads(&mut model.flow);
            built.reads_by_name = PartState::Ready;
        }
        if part == ModelPart::ShadowsByBinding && built.shadows_by_binding == PartState::Pending {
            self.flow.list_shadows(&mut model.flow);
            built.shadows_by_binding = PartState::Ready;
        }
        if part == ModelPart::ReadsByNode && built.reads_by_node == PartState::Pending {
            self.flow.list_reads_by_node(&mut model.flow);
            built.reads_by_node = PartState::Ready;
        }
    }
}
