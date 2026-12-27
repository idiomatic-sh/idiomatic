//! `ConnectionService`, `FactsService`, and `link!`.
use super::interface::{
    CatalogFillServicePort, FactsServicePort, FileFactsServicePort, NamedFillServicePort,
    WorkerFactsServicePort,
};
use super::types::NamedFillOutcomes;
use crate::author::concepts::symbol_table::types::SymbolText;
use crate::author::concepts::token_words::types::TokenWordSpelling;
use crate::author::types::{ByteSlice, Bytes, ValidatedSource};
use crate::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as FillDispatch;
use crate::connection::concepts::fill_item::interface::FillItemServicePort as FillItem;
use crate::connection::concepts::filler_writer;
use crate::connection::concepts::filler_writer::interface::BatchServicePort as _;
use crate::connection::concepts::filler_writer::interface::FillerWriterServicePort;
use crate::connection::concepts::filler_writer::types::FillResult;
use crate::connection::concepts::fillers::interface::SyntaxRenderer;
use crate::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills, SyntaxWriter,
};
use crate::connection::concepts::fillers::types::NoSyntaxRenderer;
use crate::connection::concepts::fillers::types::SyntaxRendering;
use crate::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort as KeyedFillDispatch;
use crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort as KeyedFillItem;
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::connection::constants::UNRENDERED_LANGUAGE_REASON;
use crate::connection::errors::WalkError;
use crate::connection::types::{
    FactAnswer, FileCompleteness, Fill, FillCompleteness, FillExtent, NamedRequest,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_relations::catalog::types::{CatalogMembership, Relation};
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::rows::types::{
    ColumnSet, Demand, RenderOutcome, RenderReason, RenderRequest, TextCarriage,
};
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellWord};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::TokenText;

impl<W: Fillers + ?Sized> SyntaxRenderer<W> for NoSyntaxRenderer {
    type Callback = SyntaxWriter<W>;
    const RENDER: SyntaxRendering<SyntaxWriter<W>> = SyntaxRendering::Unsupported;
}

/// Encoding and measurement policy shared by the worker sessions.
pub(super) struct FactsService<E, I> {
    /// Column policy selected at registration.
    writers: E,
    /// Recorder shared by this worker.
    instruments: I,
}
impl<E, I: Instruments> FactsService<E, I> {
    /// Retain the writer policy and worker recorder.
    pub(super) fn new(writers: E, instruments: I) -> Self {
        Self {
            writers,
            instruments,
        }
    }
}
impl<E: FillerWriterServicePort + Send + Sync, I: Instruments> FactsServicePort<I>
    for FactsService<E, I>
{
    fn spelling<'a>(
        &self,
        token: TokenText<'a>,
        source: &ValidatedSource<'a>,
        span: ByteSpan,
    ) -> TokenWordSpelling<'a> {
        match token {
            TokenText::Decoded(text) => TokenWordSpelling::Text(text),
            TokenText::AsWritten
                if matches!(SymbolText::from((source, span)), SymbolText::Text(_)) =>
            {
                TokenWordSpelling::Source(span)
            }
            TokenText::AsWritten => TokenWordSpelling::Omitted,
        }
    }
    type Session<'a, W>
        = FactsReader<'a, Self, W>
    where
        Self: 'a,
        W: Fillers<Instruments = I> + 'a;
}
/// Worker bound to one registration.
pub(super) struct FactsReader<'a, S, W> {
    /// Binding retained across files.
    policy: &'a S,
    /// Language worker held for the current session.
    worker: &'a W,
}
impl<'a, S, W> FactsReader<'a, S, W> {
    /// Attach a worker for the lifetime of this session.
    pub(super) fn with(policy: &'a S, worker: &'a W) -> Self {
        Self { policy, worker }
    }
}
impl<'a, S, W> From<(&'a S, &'a W)> for FactsReader<'a, S, W> {
    fn from((policy, worker): (&'a S, &'a W)) -> Self {
        Self::with(policy, worker)
    }
}
impl<W: Fillers<Instruments = I>, E: FillerWriterServicePort + Send + Sync, I: Instruments>
    WorkerFactsServicePort for FactsReader<'_, FactsService<E, I>, W>
{
    type Worker = W;
    type File<'a, 'f>
        = FileFactsReader<'a, 'f, W, E, I>
    where
        Self: 'a,
        'f: 'a;
    fn open<'a, 'f>(&'a self, file: &'a mut W::File<'f>) -> Self::File<'a, 'f>
    where
        'f: 'a,
    {
        Self::File::with(
            self.worker,
            file,
            &self.policy.writers,
            &self.policy.instruments,
        )
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        self.worker.spells(kind)
    }
}
/// File state is only retained while the provider lends it.
pub(super) struct FileFactsReader<'a, 'f, W: Fillers, E, I> {
    /// Language worker held for the current session.
    worker: &'a W,
    /// Parser state borrowed for this file.
    file: &'a mut W::File<'f>,
    /// Column policy selected at registration.
    writers: &'a E,
    /// Recorder shared by this worker.
    instruments: &'a I,
}
impl<'a, 'f, W: Fillers, E, I> FileFactsReader<'a, 'f, W, E, I> {
    /// Borrow a parsed file and its selected worker.
    pub(super) fn with(
        worker: &'a W,
        file: &'a mut W::File<'f>,
        writers: &'a E,
        instruments: &'a I,
    ) -> Self {
        Self {
            worker,
            file,
            writers,
            instruments,
        }
    }
}
/// Output lifetimes stay independent from the provider's file lifetime.
pub(super) struct FactsWriter<'a, F, T: ?Sized> {
    /// Fact provider for the current session.
    facts: &'a mut F,
    /// Destination for the requested relations.
    output: &'a mut T,
}
impl<'a, F, T: ?Sized> FactsWriter<'a, F, T> {
    /// Route one catalog request to its table.
    pub(super) fn with(facts: &'a mut F, output: &'a mut T) -> Self {
        Self { facts, output }
    }
}
impl<'a, F, T: ?Sized> From<(&'a mut F, &'a mut T)> for FactsWriter<'a, F, T> {
    fn from((facts, output): (&'a mut F, &'a mut T)) -> Self {
        Self::with(facts, output)
    }
}

/// One output slot per requested named relation.
pub(super) struct NamedBatchWriter<'a, 'b, F, T> {
    /// Fact provider for the current session.
    facts: &'a mut F,
    /// Destination for the requested relations.
    output: &'a mut [&'b mut T],
}

impl<'a, 'b, F, T> NamedBatchWriter<'a, 'b, F, T> {
    /// Bind an ordered list of sinks to a named batch.
    pub(super) fn with(facts: &'a mut F, output: &'a mut [&'b mut T]) -> Self {
        Self { facts, output }
    }
}
impl<'a, 'b, F, T> From<(&'a mut F, &'a mut [&'b mut T])> for NamedBatchWriter<'a, 'b, F, T> {
    fn from((facts, output): (&'a mut F, &'a mut [&'b mut T])) -> Self {
        Self::with(facts, output)
    }
}

/// Emits one monomorphized `Fillers` dispatch arm for a `Filled` catalog relation.
macro_rules! fill_arm {
    (
        $module:ident, $walk:ident, $worker:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident, $writers:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form NodeTable $nodes:tt,
        columns $columns:tt
    ) => {};
    (
        $module:ident, $walk:ident, $worker:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident, $writers:ident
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
            return E::Batch::<'_,Item,_,_>::from(($writers,$out,producer)).run::<WIDTH>();
        }
    };
}

/// Internal fill scope passed to generated `Fillers` dispatch without exposing a `Demand` flag.
enum FillScope<'a> {
    /// Selected column ordinals.
    Columns(&'a ColumnSet),
    /// Existence check only.
    Exists,
    /// Single equality key.
    Key {
        /// Target column ordinal.
        column: ColumnNumber,
        /// Key value to match.
        key: CellWord,
    },
}

/// Generates `FactSource` dispatch for every `Filled` catalog relation.
macro_rules! file_source_answers {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        impl<W, E:FillerWriterServicePort, I,T:TableFill> FactsWriter<'_, FileFactsReader<'_, '_, W,E,I>,T>
        where
            W: Fillers<Instruments=I>,
            I: Instruments,
        {
            /// Dispatches one catalog relation fill to its generated `Fillers` method.
            fn answered(
                &mut self,
                relation: Relation,
                scope: FillScope<'_>,
                words: &mut Dictionary,
            ) -> FillResult {
                let demand_val = match scope {
                    FillScope::Columns(columns) => Demand::Columns(columns.clone()),
                    FillScope::Exists => Demand::Exists,
                    FillScope::Key { column, key } => Demand::Key { column, key },
                };
                let demand = &demand_val;
                let worker = self.facts.worker;
                let file = &mut *self.facts.file;

                let writers=self.facts.writers;
                let out=&mut *self.output;
                $( $( ::ryo_relations::$module!(fill_arm, $module, W, worker, file, relation, demand, words, out, writers); )* )*
                writers.refused(AbsenceCause::NoSuchConstruct)
            }
        }


    };
}

ryo_relations::each_relation!(file_source_answers);

impl<W: Fillers<Instruments = I>, E: FillerWriterServicePort, I: Instruments> FileFactsServicePort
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
            FileNotes::FromFile(write) => write(self.worker, self.file, out),
            FileNotes::FromSource(write) => write(self.worker, self.file, tree, bytes, out),
        }
    }

    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        match W::Renderer::RENDER {
            SyntaxRendering::Supported(render) => render(self.worker, self.file, request, words),
            SyntaxRendering::Unsupported => Ok(RenderOutcome::Unsupported(RenderReason::from(
                NoSyntaxRenderer,
            ))),
        }
    }
}

impl<W: Fillers<Instruments = I>, E: FillerWriterServicePort, I: Instruments, T: TableFill>
    FactsWriter<'_, FileFactsReader<'_, '_, W, E, I>, T>
{
    /// Measure and record one catalog fill answer for `relation`.
    fn fill_scoped(
        mut self,
        relation: Relation,
        scope: FillScope<'_>,
        words: &mut Dictionary,
    ) -> FactAnswer {
        let point = PointName::from(LanguagePoint::Fill(relation));
        let start = self.facts.instruments.enter(point);
        let outcome = self.answered(relation, scope, words);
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

impl<W: Fillers<Instruments = I>, E: FillerWriterServicePort, I: Instruments, T: TableFill>
    CatalogFillServicePort for FactsWriter<'_, FileFactsReader<'_, '_, W, E, I>, T>
{
    fn fill_columns(
        self,
        relation: Relation,
        columns: &ColumnSet,
        words: &mut Dictionary,
    ) -> FactAnswer {
        self.fill_scoped(relation, FillScope::Columns(columns), words)
    }

    fn fill_exists(self, relation: Relation, words: &mut Dictionary) -> FactAnswer {
        self.fill_scoped(relation, FillScope::Exists, words)
    }

    fn fill_key(
        self,
        relation: Relation,
        column: ColumnNumber,
        key: CellWord,
        words: &mut Dictionary,
    ) -> FactAnswer {
        self.fill_scoped(relation, FillScope::Key { column, key }, words)
    }
}
impl<W: Fillers<Instruments = I>, E: FillerWriterServicePort, I: Instruments, T: TableFill>
    NamedFillServicePort for NamedBatchWriter<'_, '_, FileFactsReader<'_, '_, W, E, I>, T>
{
    fn named(self, request: NamedRequest<'_, '_>) -> NamedFillOutcomes {
        let point = PointName::from(LanguagePoint::Named);
        let start = self.facts.instruments.enter(point);
        let expected = request.relations.len();
        let raw_replies = match self.facts.worker.named() {
            NamedFills::Unsupported => vec![Err(WalkError::Unsupported); expected],
            NamedFills::Provider(_) if self.output.len() != expected => {
                vec![Err(WalkError::Library); expected]
            }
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
        NamedFillOutcomes(replies)
    }
}
/// Checks the worker vocabulary before linking the walk and project engines.
///
/// A caller combining different worker types may supply a route constructor
/// to wrap the walk in a shared enum before it is registered.
///
/// Empty or duplicate fixed names return a [`FixedNamesError`](crate::author::errors::FixedNamesError)
/// before the registrar selects a symbol table or receives the project.
///
/// # Provider migration
///
/// - Import each port from its owning `interface` module and data from `types` or `schema`. The macros resolve their host vocabulary through `ryo_language`.
/// - Implement `walk::concepts::walk_provider::interface::WalkProviderServicePort` and the corresponding `WalkServicePort` on its borrowed use case. The binding includes the provider, tree writer, worker scratch and visitor. Implement `project::concepts::provider::interface::ProviderServicePort` for repository work.
/// - Supply `walk`, `project`, `dictionaries`, `cells`, `catalog`, `description`, `instruments` and `register` to `link!`. The registrar supplies a single policy for token and manifest spellings, a tree factory and a kit. Use clones of the same recording kit throughout a registration to preserve nested measurements. See `tests/ui/pass_linked_with_a_walk.rs` for a complete registration.
/// - For direct registration, validate the provider vocabulary with `CheckedVocabulary::try_from((workers, author::factory::new(dictionaries, kit.clone()), &kit))`. Pass that registration, `numbered::schema::ReaderParts`, the kit, catalog and description to `numbered::factory::new`. The reader parts hold the token policy, trees and file visitor. The connection factory binds the numbered walk and linked project. Inspect a published connection through `as_ref()`.
/// - Bind the consumer with `R::Session::from((&mut reader, &mut consumer))` before calling `visit(request, &mut symbols)`. A successful parse must report one model and publish it once. A second callback is withheld and the walk returns `WalkError::Unsupported`. The first callback may already have produced output.
/// - Bind unkeyed destinations with `fills!(@bind &item, rows)`. For keyed destinations use `fills!(@bind &item, rows, selector)` with the worker's `walk::interface::WalkServicePort`. Match the visibility in the macro declaration to the item, such as `pub(crate) Links<I>`. See `tests/ui/pass_fills_by_key.rs`.
/// - The language port validates the ordered entry receipt before publishing the project's `ProjectFileRows`. Keep the project's symbol pool alive while consuming those rows.
#[macro_export]
macro_rules! link {
    (@project $project:expr, $instruments:expr, $table:expr) => {
        $crate::link!(@compose $project, $instruments, $table, $crate::project::concepts::linked::types::RegisteredManifest)
    };
    (@project $project:expr, $instruments:expr, $table:expr, $plan:ty) => {
        $crate::link!(@compose $project, $instruments, $table, ::core::marker::PhantomData::<$plan>)
    };
    (@compose $project:expr, $instruments:expr, $table:expr, $plan:expr) => {{
        let kit=$instruments;
        $crate::project::concepts::linked::factory::new(
            $project,$plan,
            $crate::connection::concepts::manifest::factory::new(::core::clone::Clone::clone(&kit),$table),
            $crate::project::concepts::project_entry::factory::new(kit)
        )
    }};
    ($name:expr, walk: $walk:expr, project: $project:expr, $(manifests: $plan:ty,)? dictionaries: $dictionaries:expr, cells: $cells:expr, catalog: $catalog:expr, description: $description:expr, instruments: $instruments:expr, $(route: $route:path,)? register: $registrar:expr $(, publish: $publish:expr)? $(,)?) => {{
        let dictionaries = $dictionaries;
        let instruments = $instruments;
        let registrar = &*$registrar;
        let writers=$crate::connection::concepts::filler_writer::factory::new($cells,::core::clone::Clone::clone(&instruments));
        let facts = $crate::connection::concepts::facts::factory::new(writers,::core::clone::Clone::clone(&instruments));
        let visits = $crate::connection::concepts::parsed_file_visit::factory::new(facts,::core::clone::Clone::clone(&instruments));
        let workers=$walk;
        let author=$crate::author::factory::new(dictionaries,::core::clone::Clone::clone(&instruments));
        $crate::walk::concepts::numbered::schema::CheckedVocabulary::try_from((workers,author,&instruments)).map(|checked| {
            let tokens = $crate::walk::concepts::registrar::interface::RegistrarServicePort::symbol_table(&*registrar);
            let table = $crate::author::concepts::token_words::interface::TokenWordsServicePort::manifest_symbols(&tokens);
            let walk = $crate::walk::concepts::numbered::factory::new(
                checked,
                $crate::walk::concepts::numbered::schema::ReaderParts {
                    tokens,
                    trees: ::core::clone::Clone::clone($crate::walk::concepts::registrar::interface::RegistrarServicePort::trees(&*registrar)),
                    visits,
                },
                ::core::clone::Clone::clone(&instruments),$catalog,$description,
            );
            $(let walk = $route(walk);)?
            let project = $crate::link!(@project $project, ::core::clone::Clone::clone(&instruments), table $(, $plan)?);
            let connection = $crate::connection::factory::new(walk,project,instruments);
            let name=::core::convert::From::from(::std::string::ToString::to_string(&$name));
            let build=$crate::connection::types::LanguageBuild::from(::std::string::ToString::to_string($crate::language_crate_version!()));
            $crate::link!(@publish connection, name, build $(, $publish)?)
        })
    }};
    (@publish $connection:expr, $name:expr, $build:expr) => {
        $crate::connection::interface::ConnectionServicePort::connect($connection,$name,$build)
    };
    (@publish $connection:expr, $name:expr, $build:expr, $publish:expr) => {
        ($publish)($connection,$name,$build)
    };

}

impl<T: FillItem> FillDispatch for T
where
    CatalogMembership: From<[T::Relation; 0]>,
{
    fn fill_all(&mut self, file: &mut Self::File<'_>, words: &mut Dictionary) -> Fill {
        self.fill(file, words);
        Fill::Written(FillExtent::Asked)
    }

    fn fill_for_key(&mut self, file: &mut Self::File<'_>, words: &mut Dictionary) -> Fill {
        self.fill(file, words);
        Fill::Written(FillExtent::Whole)
    }
}

impl<T: KeyedFillItem> KeyedFillDispatch for T
where
    CatalogMembership: From<[T::Relation; 0]>,
{
    fn fill_all(&mut self, file: &mut Self::File<'_>, words: &mut Dictionary) -> Fill {
        self.fill(file, words);
        Fill::Written(FillExtent::Asked)
    }

    fn fill_by_key(
        &mut self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        column: ColumnNumber,
        key: CellWord,
    ) -> Fill {
        let relation_columns = Self::Relation::COLUMNS;
        if let Ok(ordinal) = usize::try_from(u32::from(column))
            && let Some(&col) = relation_columns.get(ordinal)
            && Self::KEYS.contains(&col)
        {
            self.fill_key(file, words, col, key);
            Fill::Written(FillExtent::Asked)
        } else {
            self.fill(file, words);
            Fill::Written(FillExtent::Whole)
        }
    }
}

impl From<NoSyntaxRenderer> for RenderReason {
    fn from(_: NoSyntaxRenderer) -> Self {
        UNRENDERED_LANGUAGE_REASON.into()
    }
}
