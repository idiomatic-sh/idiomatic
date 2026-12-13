//! Bind borrowed language workers to the Rust provider's recorder.
use crate::domain::{links::service::LinksService, packages::service::PackagesService};
use crate::{domain, inbound};
use ryo_language::{
    Elements, Instruments, Position, PreparedShapes, ShapeClass, ShapeClasses, ShapeExtent,
    ShapeIndex, ShapeKey, ShapeStep, ShapeWord, Shapes,
};
/// Lend the selected table and expansion services on demand.
#[derive(Debug)]
pub(crate) struct HydrationWorker<I, M> {
    /// Worker shared by table setup and expansion adoption.
    instruments: I,
    /// Unmeasured per-position marks, independent of measured adoption.
    marks: M,
}
/// Bind the distinct adoption and per-element expansion services.
pub(crate) const fn hydration<I, M>(instruments: I, marks: M) -> HydrationWorker<I, M>
where
    I: Instruments,
    M: ryo_language::ExpansionMarks,
{
    HydrationWorker { instruments, marks }
}
impl<I: Instruments, M: ryo_language::ExpansionMarks> inbound::use_cases::walk::use_case::Hydration
    for HydrationWorker<I, M>
{
    fn marks(&self) -> &impl ryo_language::ExpansionMarks {
        &self.marks
    }
    fn table_builder<'a>(
        &self,
        elements: &'a mut Elements,
        symbols: &'a mut ryo_language::Symbols,
        source: ryo_language::ByteSlice<'a>,
    ) -> ryo_language::TableBuilder<'a> {
        ryo_language::author::concepts::builders::service::TableBuilderService::new(
            &self.instruments,
        )
        .table_builder(elements, symbols, source)
    }
    fn adoption(&self) -> impl ryo_language::ExpansionMarks {
        ryo_language::author::concepts::expansion_marks::service::ExpansionAdoptionService::new(
            &self.instruments,
        )
    }
}

/// The language shape operations borrow the recorder for each preparation pass.
#[derive(Clone, Debug)]
pub(crate) struct ShapeWorker<I> {
    /// Selected recorder for lazy preparation.
    instruments: I,
    /// Stateless key and index operations.
    shapes: ryo_language::ShapesService,
}
/// Bind shape lookups and measured preparation together.
pub(crate) const fn shape_worker<I>(instruments: I) -> ShapeWorker<I>
where
    I: Instruments,
{
    ShapeWorker {
        instruments,
        shapes: ryo_language::ShapesService,
    }
}
impl<I: Instruments> Shapes for ShapeWorker<I> {
    fn prepare_shapes<'a, Build>(
        &self,
        index: &'a ShapeIndex,
        elements: &Elements,
        extent: ShapeExtent,
        build: Build,
    ) -> PreparedShapes<'a>
    where
        Build: FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep,
    {
        ryo_language::ShapePreparationService::new(&self.instruments)
            .prepare_shapes(index, elements, extent, build)
    }
    fn shape_class_at(&self, classes: &ShapeClasses<'_>, at: Position) -> ShapeClass {
        self.shapes.shape_class_at(classes, at)
    }
    fn child_class(&self, key: &ShapeKey<'_>, child: Position) -> ShapeClass {
        self.shapes.child_class(key, child)
    }
    fn push_shape_word(&self, key: &mut ShapeKey<'_>, word: ShapeWord) {
        self.shapes.push_shape_word(key, word);
    }
    fn clear_shapes(&self, index: &mut ShapeIndex) {
        self.shapes.clear_shapes(index);
    }
}

/// Use the same link policy for resolution and for the emitted rows.
pub(crate) fn cargo_rows<I, S>(
    kit: I,
    names: S,
) -> <LinksService<I> as domain::links::interface::Links>::Readers<
    PackagesService<I, S>,
    domain::dependencies::service::DependenciesService<I>,
>
where
    I: Instruments,
    S: domain::packages::interface::DerivedNames + Send + Sync + 'static,
{
    domain::links::types::RowParts {
        links: LinksService::new(kit.clone()),
        packages: PackagesService::new(kit.clone(), names),
        dependencies: domain::dependencies::service::DependenciesService::new(kit),
    }
}

/// Use the same grammar for element codes, interpretations and vocabulary.
pub(crate) fn reader_with_grammar<I, E, G>(
    elements: E,
    grammar: G,
    kit: I,
) -> crate::RustReader<I, E, G>
where
    I: Instruments,
    E: ryo_language::ElementReads + Clone,
    G: domain::syntax::interface::Syntax,
{
    let tokens = ryo_language::author::concepts::element_reads::service::FirstTokenService::new(
        elements.clone(),
        kit.clone(),
    );
    crate::RustReader::new(
        elements,
        ryo_language::NamesService,
        ryo_language::SymbolTableService,
        ryo_language::CellsService,
        kit.clone(),
        domain::rust_syntax::types::SyntaxReaders {
            tokens,
            grammar,
            model: domain::model::service::ModelService::new(kit.clone(), shape_worker(kit)),
        },
    )
}
