//! Parse native source, report frontend diagnostics, and schedule embedded expression writing.

use crate::domain::language::types::PythonSourceKind;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::interface::ParsedModuleServicePort;
use crate::domain::model_view::types::Built;
use crate::domain::model_view::types::{ParsedModule, PythonScratch};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{WalkedAst, WalkedTree};
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::string_annotations::interface::StringAnnotationsServicePort;
use crate::domain::string_annotations::types::FormSource;
use crate::settings::Settings;
use crate::types::PythonPoint;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{
    CountName, Instruments, MeasurementCount, PointName, Position, WalkError, WalkRequest,
};

/// The `ruff_python_parser` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxRuffPythonParserAdapter<I, N, G, H> {
    /// All native passes share one configured measuring kit.
    passes: super::types::RuffPasses<I, N, G>,
    /// Selects embedded expressions using the same model as the visitor.
    annotations: H,
}

impl<I: Instruments, N, G, H: StringAnnotationsServicePort>
    SyntaxRuffPythonParserAdapter<I, N, G, H>
{
    /// Bind native passes and the language's annotation policy once.
    pub(super) const fn new(
        settings: Settings,
        instruments: I,
        node_fields: N,
        nodes: G,
        annotations: H,
    ) -> Self {
        Self {
            passes: super::types::RuffPasses {
                node_fields,
                nodes,
                instruments,
                settings,
            },
            annotations,
        }
    }
    /// The places of the strings the walk met since it last asked that the language reads as type expressions.
    fn type_hosts(
        &self,
        scratch: &mut PythonScratch,
        built: &mut Built,
        tree: &WalkedTree<'_>,
        hosts: &mut Vec<Position>,
    ) {
        *built = Built::default();
        hosts.clear();
        if tree.strings.is_empty() {
            return;
        }
        let strings_examined = u64::try_from(tree.strings.len()).unwrap_or(u64::MAX);
        let model_mark = self
            .passes
            .instruments
            .enter(PointName::from(PythonPoint::WalkModel));
        let typed = TypedTree {
            segments: &tree.segments,
            parents: &tree.parents,
            ends: &tree.ends,
            nodes: &tree.nodes,
            annotations: tree.annotations,
            declarations: tree.declarations,
        };
        self.annotations
            .form_imports(typed, &tree.imports, &mut scratch.forms);
        self.annotations.type_strings(
            &mut FormSource {
                tree: typed,
                imports: &scratch.forms,
                model: &mut scratch.model,
                built,
                path: &mut scratch.path,
            },
            &tree.strings,
            hosts,
        );
        self.passes.instruments.leave(
            model_mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_STRINGS),
                value: strings_examined.into(),
            }],
        );
    }
}

impl<I, N, G, H> SyntaxOutboundPort<I> for SyntaxRuffPythonParserAdapter<I, N, G, H>
where
    I: Instruments,
    N: NodeFieldsServicePort + Send + Sync + 'static,
    G: NodeServicePort + Send + Sync + 'static,
    H: StringAnnotationsServicePort + Send + Sync + 'static,
{
    type Scratch = PythonScratch;
    type Reader<'a, Tree: ryo_language::TreeRead> =
        SyntaxRuffPythonParserReader<'a, Tree, I, N, G, H>;
}

/// Own the module and keep the parser timing open until the borrowed visit ends.
pub(super) struct SyntaxRuffPythonParserReader<'a, Tree, I: Instruments, N, G, H> {
    /// Parser configuration selected by the worker.
    worker: &'a SyntaxRuffPythonParserAdapter<I, N, G, H>,
    /// Engine destination for this file.
    writer: Option<&'a mut Tree>,
    /// Buffers shared with annotation expansion.
    scratch: &'a mut PythonScratch,
    /// Native module after dropping the token streams.
    ast: Option<WalkedAst>,
    /// Model sections already computed for this file.
    built: Built,
    /// The span includes the visitor's lazy reads of this module.
    mark: Option<I::Start>,
}

impl<'a, Tree, I: Instruments, N, G, H>
    From<(
        &'a SyntaxRuffPythonParserAdapter<I, N, G, H>,
        &'a mut Tree,
        &'a mut PythonScratch,
    )> for SyntaxRuffPythonParserReader<'a, Tree, I, N, G, H>
{
    fn from(
        (worker, writer, scratch): (
            &'a SyntaxRuffPythonParserAdapter<I, N, G, H>,
            &'a mut Tree,
            &'a mut PythonScratch,
        ),
    ) -> Self {
        Self {
            worker,
            writer: Some(writer),
            scratch,
            ast: None,
            built: Built::default(),
            mark: None,
        }
    }
}

impl<Tree, I: Instruments, N, G, H> Drop for SyntaxRuffPythonParserReader<'_, Tree, I, N, G, H> {
    fn drop(&mut self) {
        use super::walk::service::return_bounded;
        if let Some(ast) = self.ast.take() {
            self.scratch.walk.parents = return_bounded(ast.parents);
            self.scratch.walk.ends = return_bounded(ast.ends);
            self.scratch.walk.segments = return_bounded(ast.segments);
        }
        if let Some(mark) = self.mark.take() {
            self.worker.passes.instruments.leave(mark, &[]);
        }
    }
}

impl<
    Tree: ryo_language::TreeRead,
    I: Instruments,
    N: NodeFieldsServicePort,
    G: NodeServicePort,
    H: StringAnnotationsServicePort,
> SyntaxReadServicePort for SyntaxRuffPythonParserReader<'_, Tree, I, N, G, H>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        if self.mark.is_some() {
            return Err(WalkError::Library);
        }
        let writer = self.writer.as_deref_mut().ok_or(WalkError::Library)?;
        let worker = self.worker;
        self.mark = Some(worker.passes.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxRuffPythonParserAdapter.read)
        ))));
        let input = super::walk::service::WalkInput {
            text: request.source,
            source_kind: PythonSourceKind::from(request.path),
            emit_fields: request.fields,
        };
        let scratch = &mut *self.scratch;
        let buffers = std::mem::take(&mut scratch.walk);
        let (ast, returned) = worker
            .passes
            .walked(&input, writer, buffers, &mut |tree, hosts| {
                worker.type_hosts(scratch, &mut self.built, tree, hosts);
            });
        scratch.walk = returned;
        self.ast = Some(ast);
        Ok(())
    }
}

impl<I, N, G, H> ParsedModuleServicePort<I> for SyntaxRuffPythonParserAdapter<I, N, G, H>
where
    I: Instruments,
    N: NodeFieldsServicePort + Send + Sync + 'static,
    G: NodeServicePort + Send + Sync + 'static,
    H: StringAnnotationsServicePort + Send + Sync + 'static,
{
    fn parsed<'r, Tree>(
        reader: &'r mut Self::Reader<'_, Tree>,
    ) -> Result<ParsedModule<'r>, WalkError>
    where
        Tree: ryo_language::TreeRead,
    {
        let ast = reader.ast.as_ref().ok_or(WalkError::Library)?;
        let writer = reader.writer.take().ok_or(WalkError::Library)?;
        let instruments = &reader.worker.passes.instruments;
        let mark = instruments.enter(PointName::from(PythonPoint::WalkFinished));
        let table = writer.finished().as_ref();
        instruments.leave(mark, &[]);
        Ok(ParsedModule {
            table,
            ast,
            model: &mut reader.scratch.model,
            built: if ast.segments.is_empty() {
                reader.built
            } else {
                Built::default()
            },
        })
    }
}
