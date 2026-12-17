//! `ConnectionService`, `FactsService`, and `link!`.
use super::interface::{
    CatalogFillServicePort, FactsServicePort, FileFactsServicePort, NamedFillServicePort,
};
use crate::author::types::{ByteSlice, Bytes};
use crate::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as FillDispatch;
use crate::connection::concepts::fill_item::interface::FillItemServicePort as FillItem;
use crate::connection::concepts::filler_writer;
use crate::connection::concepts::filler_writer::types::FillResult;
use crate::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills, SyntaxWriter,
};
use crate::connection::concepts::fillers::types::{NoSyntaxRenderer, SyntaxRenderer};
use crate::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort as KeyedFillDispatch;
use crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort as KeyedFillItem;
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::connection::constants::UNRENDERED_LANGUAGE_REASON;
use crate::connection::errors::WalkError;
use crate::connection::types::{
    FactAnswer, FileCompleteness, FileRows, Fill, FillCompleteness, FillExtent, NamedRequest,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_operators::operator_catalog::errors::RenderReason;
use ryo_operators::prepare::types::Demand;
use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::{CatalogMembership, Relation};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::tree_read::types::KindBits;

impl<W: Fillers + ?Sized> SyntaxRenderer<W> for NoSyntaxRenderer {
    type Callback = SyntaxWriter<W>;
    const RENDER: Option<SyntaxWriter<W>> = None;
}

/// Worker and policies shared across all its files.
pub(super) struct FactsService<'a, W, E, I> {
    worker: &'a W,
    cells: &'a E,
    instruments: &'a I,
}
impl<'a, W: Fillers<Instruments = I>, E: CellsServicePort, I: Instruments>
    FactsService<'a, W, E, I>
{
    pub(super) fn new(worker: &'a W, cells: &'a E, instruments: &'a I) -> Self {
        Self {
            worker,
            cells,
            instruments,
        }
    }
}

impl<W: Fillers<Instruments = I>, E: CellsServicePort, I: Instruments> FactsServicePort
    for FactsService<'_, W, E, I>
{
    type Worker = W;
    type File<'a, 'f>
        = FileFactsReader<'a, 'f, W, E, I>
    where
        Self: 'a,
        'f: 'a;
    fn open<'a, 'f: 'a>(&'a self, file: &'a mut W::File<'f>) -> Self::File<'a, 'f> {
        Self::File {
            worker: self.worker,
            file,
            cells: self.cells,
            instruments: self.instruments,
        }
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        self.worker.spells(kind)
    }
}

/// File state is only retained while the provider lends it.
pub(super) struct FileFactsReader<'a, 'f, W: Fillers, E, I> {
    worker: &'a W,
    file: &'a mut W::File<'f>,
    cells: &'a E,
    instruments: &'a I,
}

/// Output lifetimes stay independent from the provider's file lifetime.
pub(super) struct FactsWriter<'a, F, T: ?Sized> {
    facts: &'a mut F,
    output: &'a mut T,
}
impl<'a, F, T: ?Sized> From<(&'a mut F, &'a mut T)> for FactsWriter<'a, F, T> {
    fn from((facts, output): (&'a mut F, &'a mut T)) -> Self {
        Self { facts, output }
    }
}

/// One output slot per requested named relation.
pub(super) struct NamedBatchWriter<'a, 'b, F, T> {
    facts: &'a mut F,
    output: &'a mut [&'b mut T],
}

impl<'a, 'b, F, T> From<(&'a mut F, &'a mut [&'b mut T])> for NamedBatchWriter<'a, 'b, F, T> {
    fn from((facts, output): (&'a mut F, &'a mut [&'b mut T])) -> Self {
        Self { facts, output }
    }
}

/// Emits one monomorphized `Fillers` dispatch arm for a `Filled` catalog relation.
macro_rules! fill_arm {
    (
        $module:ident, $walk:ident, $worker:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident, $cells:ident, $instruments:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form NodeTable $nodes:tt,
        columns $columns:tt
    ) => {};
    (
        $module:ident, $walk:ident, $worker:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident, $cells:ident, $instruments:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form Filled $key:tt,
        size $size:ident, keys $keys:tt,
        columns { $( $( #[$col_doc:meta] )* $field:ident $col_variant:ident : $ty:ty => $kind:ident $(($convert:path))? ; )* }
    ) => {
        if $relation == Relation::$item {
            type Item = ::ryo_relations::catalog::schema::$item;
            const WIDTH: usize = [ $( ::core::stringify!($field) ),* ].len();
            struct Provider<'a,'f,W:Fillers>(&'a W,&'a mut W::File<'f>,&'a mut Dictionary,&'a Demand);
            impl<W:Fillers> filler_writer::interface::ProducerServicePort<Item> for Provider<'_,'_,W>{
                type Session<'a,T>=(Self,&'a mut T) where T:ryo_relations::rows::interface::RowsServicePort<<Item as RelationsItem>::Row>+'a;
            }
            impl<W:Fillers,T:ryo_relations::rows::interface::RowsServicePort<<Item as RelationsItem>::Row>> filler_writer::interface::EmitServicePort for (Provider<'_,'_,W>,&mut T){
                fn emit(self)->Fill{
                    let (Provider(worker,file,words,demand),rows)=self;
                    worker.$module(file,words,demand,rows)
                }
            }
            let producer=Provider::<$walk>($worker,$file,$words,$demand);
            return filler_writer::factory::new::<Item,WIDTH>($out,$cells,producer,$instruments).run();
        }
    };
}

/// Generates `FactSource` dispatch for every `Filled` catalog relation.
macro_rules! file_source_answers {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        impl<W, E:CellsServicePort, I,T:TableFill> FactsWriter<'_, FileFactsReader<'_, '_, W,E,I>,T>
        where
            W: Fillers<Instruments=I>,
            I: Instruments,
        {
            /// Dispatches one catalog relation fill to its generated `Fillers` method.
            fn answered(
                &mut self,
                relation: Relation,
                demand: &Demand,
                words: &mut Dictionary,
            ) -> FillResult {
                let worker = self.facts.worker;
                let file = &mut *self.facts.file;
                let instruments = self.facts.instruments;
                let cells=self.facts.cells;
                let out=&mut *self.output;
                $( $( ::ryo_relations::$module!(fill_arm, $module, W, worker, file, relation, demand, words, out, cells, instruments); )* )*
                FillResult {
                    answer: FactAnswer::Refused(AbsenceCause::NoSuchConstruct),
                    rows: CountAmount::from(0_u64),
                }
            }
        }


    };
}

ryo_relations::each_relation!(file_source_answers);

impl<W: Fillers<Instruments = I>, E: CellsServicePort, I: Instruments> FileFactsServicePort
    for FileFactsReader<'_, '_, W, E, I>
{
    type Fill<'a, T>
        = FactsWriter<'a, Self, T>
    where
        Self: 'a,
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = NamedBatchWriter<'a, 'b, Self, T>
    where
        Self: 'a,
        'b: 'a,
        T: TableFill + 'b;
    fn completeness(&self) -> FileCompleteness {
        self.worker.completeness(self.file)
    }

    fn fills_are_complete(&self) -> FillCompleteness {
        self.worker.fills_are_complete(self.file)
    }

    fn notes(&mut self, tree: &FileColumns, bytes: ByteSlice<'_>, out: &mut Bytes) {
        match self.worker.notes() {
            FileNotes::Absent => {}
            FileNotes::FromFile(write) => write(self.file, out),
            FileNotes::FromSource(write) => write(self.file, tree, bytes, out),
        }
    }

    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        match W::Renderer::RENDER {
            Some(render) => render(self.worker, self.file, request, words),
            None => Ok(RenderOutcome::Unsupported(RenderReason::from(
                UNRENDERED_LANGUAGE_REASON,
            ))),
        }
    }
}

impl<W: Fillers<Instruments = I>, E: CellsServicePort, I: Instruments, T: TableFill>
    CatalogFillServicePort for FactsWriter<'_, FileFactsReader<'_, '_, W, E, I>, T>
{
    fn fill(mut self, relation: Relation, demand: &Demand, words: &mut Dictionary) -> FactAnswer {
        let point = PointName::from(LanguagePoint::Fill(relation));
        let start = self.facts.instruments.enter(point);
        let outcome = self.answered(relation, demand, words);
        let verdict = match &outcome.answer {
            FactAnswer::Answered(_) | FactAnswer::Partial(_) => {
                OutcomeName::from(LanguageOutcome::Written)
            }
            FactAnswer::Refused(_) => OutcomeName::from(LanguageOutcome::Absent),
        };
        self.facts.instruments.outcome(point, verdict);
        self.facts.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Rows),
                value: outcome.rows,
            }],
        );
        outcome.answer
    }
}
impl<W: Fillers<Instruments = I>, E: CellsServicePort, I: Instruments, T: TableFill>
    NamedFillServicePort for NamedBatchWriter<'_, '_, FileFactsReader<'_, '_, W, E, I>, T>
{
    fn named(self, request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        let point = PointName::from(LanguagePoint::Named);
        let start = self.facts.instruments.enter(point);
        let expected = request.relations.len();
        let raw_replies = match self.facts.worker.named() {
            NamedFills::Unsupported => vec![Err(WalkError::Unsupported); expected],
            NamedFills::Provider(fill) => {
                fill(self.facts.worker, self.facts.file, request, self.output)
            }
        };
        let replies = if raw_replies.len() == expected {
            raw_replies
        } else {
            vec![Err(WalkError::Library); expected]
        };
        let count = u64::try_from(expected).unwrap_or(u64::MAX);
        self.facts.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Relations),
                value: CountAmount::from(count),
            }],
        );
        replies
    }
}
/// Checks the worker vocabulary before linking the walk and project engines.
///
/// Empty or duplicate fixed names return a [`FixedNamesError`](crate::author::errors::FixedNamesError)
/// before the registrar selects a symbol table or receives the project.
#[macro_export]
macro_rules! link {
    (@project $project:expr, $instruments:expr) => {
        $crate::link!(@compose $project, $instruments, $crate::project::concepts::linked::types::RegisteredManifest)
    };
    (@project $project:expr, $instruments:expr, $plan:ty) => {
        $crate::link!(@compose $project, $instruments, ::core::marker::PhantomData::<$plan>)
    };
    (@compose $project:expr, $instruments:expr, $plan:expr) => {{
        let kit=$instruments;
        $crate::project::concepts::linked::factory::new(
            $project,$plan,::core::clone::Clone::clone(&kit),
            $crate::connection::concepts::manifest::factory::new(::core::clone::Clone::clone(&kit)),
            $crate::project::concepts::project_entry::factory::new(kit)
        )
    }};
    ($name:expr, walk: $walk:expr, project: $project:expr, $(manifests: $plan:ty,)? dictionaries: $dictionaries:expr, cells: $cells:expr, instruments: $instruments:expr, register: $registrar:expr $(,)?) => {
        {
            // Infer the caller's registrar from its borrow before selecting its pending type.
            // Keep the item out of the scope of all caller expressions.
            let prepare = {
                fn prepare<I, R, W, P, D,E>(
                    registrar: &mut R,
                    name: ::ryo_relations::description::types::LanguageName,
                    build: $crate::connection::concepts::vocabulary::types::LanguageBuild,
                    walk: $crate::walk::concepts::numbered::schema::NumberedWalk<W, I, D, <R as $crate::walk::concepts::numbered::interface::LanguageRegistration<I>>::Table, <R as $crate::walk::concepts::numbered::interface::LanguageRegistration<I>>::Trees,E>,
                    project: P,
                ) -> <R as $crate::walk::concepts::numbered::interface::LanguageRegistration<I>>::Pending<'_, W, P, D,E>
                where
                    I: ::instrumentation::Instruments,
                    R: $crate::walk::concepts::numbered::interface::LanguageRegistration<I>,
                    E: ::ryo_relations::cells::interface::CellsServicePort + Send + Sync + 'static,
                    W: $crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort<Worker: $crate::walk::concepts::walk_provider::interface::WalkProviderServicePort<Instruments=I>>,
                    D: ::ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
                    P: $crate::project::concepts::linked::interface::LinkedServicePort + 'static,
                {
                    ::core::convert::From::from((registrar, name, build, walk, project))
                }
                prepare
            };
            let dictionaries = $dictionaries;
            let instruments = $instruments;
            let registrar = &mut *$registrar;
            <$crate::walk::concepts::numbered::schema::NumberedWalk<_, _, _, _, _,_> as ::core::convert::TryFrom<_>>::try_from((
                $walk,
                dictionaries,
                || {
                    fn select_table<I, R>(registrar: &R, _: &I) -> <R as $crate::walk::concepts::numbered::interface::LanguageRegistration<I>>::Table
                    where
                        I: ::instrumentation::Instruments,
                        R: $crate::walk::concepts::numbered::interface::LanguageRegistration<I>,
                    {
                        $crate::walk::concepts::numbered::interface::LanguageRegistration::<I>::symbol_table(registrar)
                    }
                    select_table(&*registrar, &instruments)
                },
                ::core::clone::Clone::clone(&instruments),
                {
                    fn select_trees<I, R>(registrar: &R, _: &I) -> <R as $crate::walk::concepts::numbered::interface::LanguageRegistration<I>>::Trees
                    where
                        I: ::instrumentation::Instruments,
                        R: $crate::walk::concepts::numbered::interface::LanguageRegistration<I>,
                    {
                        ::core::clone::Clone::clone($crate::walk::concepts::numbered::interface::LanguageRegistration::<I>::trees(registrar))
                    }
                    select_trees(&*registrar, &instruments)
                },
                $cells,
            )).map(
                |walk| {
                    $crate::walk::concepts::numbered::interface::RegistrationServicePort::register(prepare(
                        registrar,
                        ::ryo_relations::description::types::LanguageName::from(::std::string::ToString::to_string(&$name)),
                        $crate::connection::concepts::vocabulary::types::LanguageBuild::from(::std::string::ToString::to_string(
                            $crate::language_crate_version!(),
                        )),
                        walk,
                        $crate::link!(@project $project, instruments $(, $plan)?),
                    ))
                },
            )
        }
    };
}

impl<T: FillItem> FillDispatch for T
where
    CatalogMembership: From<[T::Relation; 0]>,
{
    fn filled(
        &mut self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
    ) -> Fill {
        self.fill(file, words);
        Fill::Written(match demand {
            Demand::Columns(_) | Demand::Exists => FillExtent::Asked,
            Demand::Key { .. } => FillExtent::Whole,
        })
    }
}

impl<T: KeyedFillItem> KeyedFillDispatch for T
where
    CatalogMembership: From<[T::Relation; 0]>,
{
    fn filled_keyed(
        &mut self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
    ) -> Fill {
        match demand {
            Demand::Key { column, key } => {
                let relation_columns = Self::Relation::COLUMNS;
                let matched = match usize::try_from(u32::from(*column)) {
                    Ok(ordinal) => relation_columns
                        .get(ordinal)
                        .copied()
                        .filter(|col| Self::KEYS.contains(col)),
                    Err(_) => None,
                };
                if let Some(col) = matched {
                    self.fill_key(file, words, col, *key);
                    Fill::Written(FillExtent::Asked)
                } else {
                    self.fill(file, words);
                    Fill::Written(FillExtent::Whole)
                }
            }
            Demand::Columns(_) | Demand::Exists => {
                self.fill(file, words);
                Fill::Written(FillExtent::Asked)
            }
        }
    }
}
