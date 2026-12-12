//! The `view` service of the model: free functions named by verb, with no IO and no ports.

use super::interface::SemanticsAccess;
use super::interface::{BuildModel as _, ModelView};
use super::types::{Built, ModelPart, ModelRead, PartState, PythonFile, SemanticModel};
use crate::domain::model_declarations::interface::BuildDeclarations as _;
use crate::domain::model_definitions::interface::BuildDefinitions as _;
use crate::domain::model_definitions::interface::ModelDefinitions as _;
use crate::domain::model_definitions::service::ModelDefinitionsService;
use crate::domain::model_flow::interface::BuildFlow as _;
use crate::domain::model_flow::interface::ModelFlow as _;
use crate::domain::model_flow::service::ModelFlowService;
use crate::domain::model_lexical::interface::BuildLexical as _;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_resolution::interface::BuildResolution as _;
use crate::domain::model_schedule::interface::ModelSchedule as _;

use crate::domain::model_definitions::types::Routing;

use crate::domain::model_lexical::types::TypedTree;

use crate::domain::model_reaching::types::FlowSource;
use crate::domain::model_schedule::constants::LAZY_ANNOTATIONS_FROM;

use crate::domain::model::types::BindingAnnotationTiming;
use crate::domain::model_schedule::types::ScheduleSource;

impl<I: ryo_language::Instruments> SemanticsAccess for PythonFile<'_, I> {
    fn semantics(&mut self, part: ModelPart) -> ModelRead<'_> {
        let tree = self.syntax.tree;
        self.builder.built(self.model, &mut self.built, part, tree);
        ModelRead {
            model: self.model,
            table: self.syntax.table,
            tree,
            file: self.syntax.file,
            syntax: self.syntax.completeness.syntax,
        }
    }
}

/// The `model_view` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelViewService;

impl ModelView for ModelViewService {
    type Builder<I: ryo_language::Instruments> = super::types::ModelBuilder<I>;

    fn builder<I>(
        &self,
        instruments: I,
        passes: super::types::SemanticPasses<I>,
    ) -> Self::Builder<I>
    where
        I: ryo_language::Instruments,
    {
        super::types::ModelBuilder {
            passes,
            instruments,
        }
    }
    fn read<'a, V>(&self, view: &'a mut V, part: ModelPart) -> ModelRead<'a>
    where
        V: SemanticsAccess,
    {
        view.semantics(part)
    }
}

impl<I: ryo_language::Instruments> super::interface::BuildModel for super::types::ModelBuilder<I> {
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
            ModelNamesService.clear_words(model.words.get_mut());
            self.passes
                .lexical
                .build(&mut model.lexical, &mut model.names, tree);
            self.passes.declarations.build(&mut model.lexical, tree);
            self.passes.definitions.build(
                &mut model.definitions,
                &model.lexical,
                &model.names,
                tree,
            );
            if ModelDefinitionsService.routed(&mut model.lexical, &model.definitions, tree)
                == Routing::Moved
            {
                self.passes.definitions.build(
                    &mut model.definitions,
                    &model.lexical,
                    &model.names,
                    tree,
                );
            }
            built.lexical = PartState::Ready;
            self.instruments.leave(mark, &[]);
        }
        if part == ModelPart::Resolution && built.resolution == PartState::Pending {
            self.passes.resolution.build(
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
            self.passes.schedule.build(
                &mut model.schedule,
                ScheduleSource {
                    lexical: &model.lexical,
                    definitions: &model.definitions,
                    tree,
                    timing,
                },
            );
            self.passes.flow.build(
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
            ModelFlowService.list_reads(&mut model.flow);
            built.reads_by_name = PartState::Ready;
        }
        if part == ModelPart::ShadowsByBinding && built.shadows_by_binding == PartState::Pending {
            ModelFlowService.list_shadows(&mut model.flow);
            built.shadows_by_binding = PartState::Ready;
        }
        if part == ModelPart::ReadsByNode && built.reads_by_node == PartState::Pending {
            ModelFlowService.list_reads_by_node(&mut model.flow);
            built.reads_by_node = PartState::Ready;
        }
    }
}
