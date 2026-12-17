//! Parse native source, report frontend diagnostics, and schedule embedded expression writing.
use super::passes::{ModuleEntryServicePort as _, RuffPasses, Traversals, walk};
use crate::domain::model_view::types::{Built, ParsedModule, PythonScratch};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::WalkedAst;
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::string_annotations::interface::StringAnnotationsServicePort;
use crate::outbound::syntax::interface::ParsedModuleServicePort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::settings::Settings;
use crate::types::PythonPoint;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// The `ruff_python_parser` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxRuffPythonParserAdapter<I, N, G, H> {
    /// All native passes share one configured measuring kit.
    passes: RuffPasses<I, N, G>,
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
            passes: RuffPasses {
                node_fields,
                nodes,
                instruments,
                settings,
            },
            annotations,
        }
    }
}

impl<I, N, G, H> SyntaxReadServicePort<I> for SyntaxRuffPythonParserAdapter<I, N, G, H>
where
    I: Instruments,
    N: NodeFieldsServicePort + Send + Sync + 'static,
    G: NodeServicePort + Send + Sync + 'static,
    H: StringAnnotationsServicePort + Send + Sync + 'static,
{
    type Scratch = PythonScratch;
    fn scratch(&self) -> Self::Scratch {
        PythonScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxRuffPythonParserReader<'a, Tree, I, N, G, H>;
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
        if let Some(ast) = self.ast.take() {
            self.scratch.walk.parents = walk::return_bounded(ast.parents);
            self.scratch.walk.ends = walk::return_bounded(ast.ends);
            self.scratch.walk.segments = walk::return_bounded(ast.segments);
        }
        if let Some(mark) = self.mark.take() {
            self.worker.passes.instruments.leave(mark, &[]);
        }
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    N: NodeFieldsServicePort,
    G: NodeServicePort,
    H: StringAnnotationsServicePort,
> BoundSyntaxServicePort for SyntaxRuffPythonParserReader<'_, Tree, I, N, G, H>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let Some(writer) = self.writer.as_deref_mut() else {
            return Err(WalkError::Library);
        };
        if self.mark.is_some() {
            return Err(WalkError::Library);
        }
        self.mark = Some(
            self.worker
                .passes
                .instruments
                .enter(PointName::from(concat!(
                    module_path!(),
                    stringify!(::),
                    stringify!(SyntaxRuffPythonParserAdapter.read)
                ))),
        );
        let ast = <RuffPasses<I, N, G> as Traversals>::Pass::from((
            &self.worker.passes,
            &self.worker.annotations,
            writer,
            &mut *self.scratch,
            &mut self.built,
        ))
        .parse(request);
        self.ast = Some(ast);
        Ok(())
    }
}

impl<I, N, G, H> SyntaxOutboundPort<I> for SyntaxRuffPythonParserAdapter<I, N, G, H>
where
    I: Instruments,
    N: NodeFieldsServicePort + Send + Sync + 'static,
    G: NodeServicePort + Send + Sync + 'static,
    H: StringAnnotationsServicePort + Send + Sync + 'static,
{
    fn settings(&self) -> Settings {
        self.passes.settings
    }
    type Session<'a, T: TreeRead> = <Self as SyntaxReadServicePort<I>>::Reader<'a, T>;
}

impl<T: TreeRead, I: Instruments, N, G, H> ParsedModuleServicePort
    for SyntaxRuffPythonParserReader<'_, T, I, N, G, H>
{
    fn parsed(&mut self) -> Result<ParsedModule<'_>, WalkError> {
        let reader = self;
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
