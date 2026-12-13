//! Lazily build and read the provider's selected semantic stages.

use super::interface::{BuildModel, ModelView};
use super::types::{Built, ModelInput, ModelPart, ModelRead, PartState, SemanticModel};
use crate::domain::model_declarations::interface::BuildDeclarations;
use crate::domain::model_definitions::interface::BuildDefinitions;
use crate::domain::model_definitions::interface::ModelDefinitions;

use crate::domain::model_flow::interface::ModelFlow;
use crate::domain::model_lexical::interface::BuildLexical;
use crate::domain::model_names::interface::ModelNames;
use crate::domain::model_resolution::interface::BuildResolution;
use crate::domain::model_schedule::interface::ModelSchedule;

use crate::domain::model_definitions::types::Routing;

use crate::domain::model_lexical::types::TypedTree;

use crate::domain::model_reaching::types::FlowSource;
use crate::domain::model_schedule::constants::LAZY_ANNOTATIONS_FROM;

use crate::domain::model::types::BindingAnnotationTiming;
use crate::domain::model_schedule::types::ScheduleSource;

/// The semantic passes selected for the worker's relation reads.
#[derive(Clone, Debug)]
pub(crate) struct ModelViewService<M> {
    /// The provider's lazy model builder.
    builder: M,
}

impl<M: BuildModel> ModelViewService<M> {
    /// Bind the model builder once at the provider root.
    pub(crate) const fn new(builder: M) -> Self {
        Self { builder }
    }
}

impl<M: BuildModel> ModelView for ModelViewService<M> {
    fn read<'v, I: ryo_language::Instruments>(
        &self,
        input: ModelInput<'v, I>,
        part: ModelPart,
    ) -> ModelRead<'v, I> {
        self.builder
            .built(input.model, input.built, part, input.tree);
        ModelRead {
            model: input.model,
            table: input.table,
            tree: input.tree,
            file: input.file,
            syntax: input.syntax,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    L: BuildLexical,
    C: BuildDeclarations,
    D: BuildDefinitions,
    R: BuildResolution,
    S: ModelSchedule,
    F: ModelFlow,
    N: ModelNames,
    A: ModelDefinitions,
> BuildModel for super::types::ModelBuilder<I, L, C, D, R, S, F, N, A>
{
    type Instruments = I;
    fn built(
        &self,
        model: &mut SemanticModel,
        built: &mut Built,
        part: ModelPart,
        tree: TypedTree<'_, '_>,
    ) {
        if part != ModelPart::Nothing && built.lexical == PartState::Pending {
            let mark = self
                .instruments
                .enter(ryo_language::PointName::from(concat!(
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
