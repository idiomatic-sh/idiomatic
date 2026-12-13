//! `ConnectionService`, `WalkFactSource`, and `link!`.

use super::concepts::fact_source::interface::FactSource;
use super::concepts::file_visit::{
    interface::{FileSources, FileVisit, ParsedVisit},
    types::{FileFacts, ParsedFile},
};
use super::concepts::filler_writer::types::FillResult;
use super::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use super::constants::UNRENDERED_LANGUAGE_REASON;
use super::errors::WalkError;
use super::interface::{
    Connection, FileNotes, FillItem, Fillers, KeyedFillItem, NamedFills, NoSyntaxRenderer,
    SyntaxRenderer,
};
use super::types::{
    FactAnswer, FileCompleteness, FileRows, Fill, FillCompleteness, FillExtent, NamedRequest,
    RenderSupport,
};
use crate::author::types::{ByteSlice, Bytes, FixedNames, FixedWord};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_operators::{Demand, RenderOutcome, RenderReason, RenderRequest};
use ryo_relations::syntax_error::SyntaxErrorRow;
use ryo_relations::{
    AbsenceCause, Catalog as _, CatalogMembership, CatalogService, FileId, Relation, RelationsItem,
    Rows,
};
use ryo_symbols::{Dictionary, TextId};
use ryo_table::TableFill;
use ryo_tree::FileTree;

/// Unit service implementing `Connection` for language crates and macro expansions.
#[derive(Clone, Copy, Debug, Default)]
pub struct ConnectionService;

impl<W: Fillers + ?Sized> SyntaxRenderer<W> for NoSyntaxRenderer {
    const SUPPORT: RenderSupport = RenderSupport::Unsupported;

    fn render(
        _file: &mut W::File<'_>,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary<W::Instruments>,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::Unsupported(RenderReason::from(
            UNRENDERED_LANGUAGE_REASON,
        )))
    }
}

impl Connection for ConnectionService {
    fn fixed(&self, names: &FixedNames, word: FixedWord) -> TextId {
        let place = u32::from(word);
        debug_assert!(
            usize::try_from(place).is_ok_and(|index| index < names.0.len()),
            "the handle {word:?} is past the {} fixed names the base words were made with",
            names.0.len(),
        );
        TextId::from(place.saturating_add(1_u32))
    }

    fn syntax_error_rows(
        &self,
        tree: &FileTree<impl Instruments>,
        file: FileId,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<SyntaxErrorRow>,
    ) {
        crate::author::concepts::diagnostics::service::write_rows(tree, file, words, rows);
    }

    fn filled<I>(
        &self,
        instruments: &impl Instruments,
        file: &mut <I::Walk as Fillers>::File<'_>,
        words: &mut Dictionary<<I::Walk as Fillers>::Instruments>,
        demand: &Demand,
        rows: &mut impl Rows<<I::Relation as RelationsItem>::Row>,
    ) -> Fill
    where
        I: FillItem,
        CatalogMembership: From<[I::Relation; 0]>,
    {
        I::fill(instruments, file, words, rows);
        Fill::Written(match demand {
            Demand::Columns(_) | Demand::Exists => FillExtent::Asked,
            Demand::Key { .. } => FillExtent::Whole,
        })
    }

    fn filled_keyed<I>(
        &self,
        instruments: &impl Instruments,
        file: &mut <I::Walk as Fillers>::File<'_>,
        words: &mut Dictionary<<I::Walk as Fillers>::Instruments>,
        demand: &Demand,
        rows: &mut impl Rows<<I::Relation as RelationsItem>::Row>,
    ) -> Fill
    where
        I: KeyedFillItem,
        CatalogMembership: From<[I::Relation; 0]>,
    {
        match demand {
            Demand::Key { column, key } => {
                let relation_columns = CatalogService.columns(I::Relation::relation());
                let matched = match usize::try_from(u32::from(*column)) {
                    Ok(ordinal) => relation_columns
                        .get(ordinal)
                        .copied()
                        .filter(|col| I::KEYS.contains(col)),
                    Err(_) => None,
                };
                if let Some(col) = matched {
                    I::fill_key(instruments, file, words, col, *key, rows);
                    Fill::Written(FillExtent::Asked)
                } else {
                    I::fill(instruments, file, words, rows);
                    Fill::Written(FillExtent::Whole)
                }
            }
            Demand::Columns(_) | Demand::Exists => {
                I::fill(instruments, file, words, rows);
                Fill::Written(FillExtent::Asked)
            }
        }
    }
}

/// Borrowed binding for direct visits to an existing provider, including fixture replays.
/// Registered readers receive their binding from `NumberedWalk` at link time.
#[derive(Debug)]
pub struct WalkFiles<'w, W: Fillers> {
    /// Walk selected by the composition root.
    walk: &'w W,
    /// Recording kit shared with the reader.
    instruments: &'w W::Instruments,
}

impl<'w, W: Fillers> WalkFiles<'w, W> {
    /// Binds the reader's dependencies once, before any files are visited.
    pub const fn new(walk: &'w W, instruments: &'w W::Instruments) -> Self {
        Self { walk, instruments }
    }
}

impl<W: Fillers> FileSources<W> for WalkFiles<'_, W> {
    fn file_source<'a, 'f>(
        &'a self,
        file: &'a mut W::File<'f>,
    ) -> impl FactSource<Instruments = W::Instruments> + 'a
    where
        'f: 'a,
    {
        WalkFactSource::<W, _>::new(self.walk, self.instruments, file)
    }

    fn bind<'v>(
        &'v self,
        consumer: &'v mut impl FileVisit<Instruments = W::Instruments>,
    ) -> impl ParsedVisit<W> + 'v {
        BoundVisit::new(self, consumer)
    }
}

/// Short-lived output borrow for a single call to the provider.
pub(crate) struct BoundVisit<'v, S, V> {
    /// Worker-scoped sources.
    sources: &'v S,
    /// Recipient of the bound file.
    consumer: &'v mut V,
}

impl<'v, S, V> BoundVisit<'v, S, V> {
    /// Borrow the selected source and the destination for one visit.
    pub(crate) const fn new(sources: &'v S, consumer: &'v mut V) -> Self {
        Self { sources, consumer }
    }
}

impl<W: Fillers, S: FileSources<W>, V: FileVisit<Instruments = W::Instruments>> ParsedVisit<W>
    for BoundVisit<'_, S, V>
{
    fn visit(&mut self, parsed: ParsedFile<'_, '_, W>) {
        let mut facts = self.sources.file_source(parsed.state);
        self.consumer.visit(FileFacts {
            tree: parsed.tree,
            source: parsed.source,
            file: parsed.file,
            path: parsed.path,
            facts: &mut facts,
        });
    }
}

/// Concrete `FactSource` lent by `FileSources::file_source`.
pub(crate) struct WalkFactSource<'a, 'f, W, I>
where
    W: Fillers<Instruments = I>,
    'f: 'a,
{
    /// Walk that owns the provider's fill behavior.
    walk: &'a W,
    /// Language's per-file state lent for the visit.
    file: &'a mut W::File<'f>,
    /// Measuring kit held by the language walk.
    instruments: &'a I,
}

impl<'a, 'f: 'a, W: Fillers<Instruments = I>, I> WalkFactSource<'a, 'f, W, I> {
    /// Keep the file borrow local to the active parse.
    pub(crate) const fn new(walk: &'a W, instruments: &'a I, file: &'a mut W::File<'f>) -> Self {
        Self {
            walk,
            file,
            instruments,
        }
    }
}

/// Emits one monomorphized `Fillers` dispatch arm for a `Filled` catalog relation.
macro_rules! fill_arm {
    (
        $module:ident, $walk:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident, $instruments:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form NodeTable $nodes:tt,
        columns $columns:tt
    ) => {};
    (
        $module:ident, $walk:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident, $instruments:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form Filled $key:tt,
        size $size:ident, keys $keys:tt,
        columns { $( $( #[$col_doc:meta] )* $field:ident $col_variant:ident : $ty:ty => $kind:ident $(($convert:path))? ; )* }
    ) => {
        if $relation == Relation::$item {
            type Item = crate::$item;
            const WIDTH: usize = [ $( ::core::stringify!($field) ),* ].len();
            struct Arm<'a, 'f, W: Fillers<Instruments=I>, I: Instruments> {
                instruments: &'a I,
                file: &'a mut W::File<'f>,
                words: &'a mut Dictionary<I>,
                demand: &'a Demand,
            }
            impl<W: Fillers<Instruments=I>, I: Instruments> crate::connection::concepts::filler_writer::service::FillRunner<Item>
                for Arm<'_, '_, W, I>
            {
                #[inline]
                fn call(
                    self,
                    rows: &mut impl ryo_relations::Rows<<Item as ryo_relations::RelationsItem>::Row>,
                ) -> Fill {
                    W::$module(self.instruments, self.file, self.words, self.demand, rows)
                }
            }
            return crate::connection::concepts::filler_writer::service::ColumnFill::new($out,$instruments)
                .run::<Item, WIDTH>(Arm::<$walk, _> {
                    instruments: $instruments,
                    file: $file,
                    words: $words,
                    demand: $demand,
                });
        }
    };
}

/// Generates `FactSource` dispatch for every `Filled` catalog relation.
macro_rules! file_source_answers {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        impl<W, I> WalkFactSource<'_, '_, W, I>
        where
            W: Fillers<Instruments=I>,
            I: Instruments,
        {
            /// Dispatches one catalog relation fill to its generated `Fillers` method.
            fn answered(
                &mut self,
                relation: Relation,
                demand: &Demand,
                words: &mut Dictionary<I>,
                out: &mut (impl TableFill + ?Sized),
            ) -> FillResult {
                let file = &mut *self.file;
                let instruments = self.instruments;
                $( $( ::ryo_relations::$module!(fill_arm, $module, W, file, relation, demand, words, out, instruments); )* )*
                FillResult {
                    answer: FactAnswer::Refused(AbsenceCause::NoSuchConstruct),
                    rows: CountAmount::from(0_u64),
                }
            }
        }

        impl<W, I> FactSource for WalkFactSource<'_, '_, W, I>
        where
            W: Fillers<Instruments=I>,
            I: Instruments,
        {
            type Instruments = I;
            fn completeness(&self) -> FileCompleteness {
                self.walk.completeness(self.file)
            }

            fn fill(
                &mut self,
                relation: Relation,
                demand: &Demand,
                words: &mut Dictionary<I>,
                out: &mut dyn TableFill,
            ) -> FactAnswer {
                let point = PointName::from(LanguagePoint::Fill(relation));
                let start = self.instruments.enter(point);
                let outcome = self.answered(relation, demand, words, out);
                let verdict = match &outcome.answer {
                    FactAnswer::Answered(_) | FactAnswer::Partial(_) => {
                        OutcomeName::from(LanguageOutcome::Written)
                    }
                    FactAnswer::Refused(_) => OutcomeName::from(LanguageOutcome::Absent),
                };
                self.instruments.outcome(point, verdict);
                self.instruments.leave(
                    start,
                    &[MeasurementCount {
                        name: CountName::from(LanguageCount::Rows),
                        value: outcome.rows,
                    }],
                );
                outcome.answer
            }

            fn fills_are_complete(&self) -> FillCompleteness {
                self.walk.fills_are_complete(self.file)
            }

            fn named(
                &mut self,
                request: NamedRequest<'_, '_, I>,
                out: &mut [&mut dyn TableFill],
            ) -> Vec<Result<FileRows, WalkError>> {
                let point = PointName::from(LanguagePoint::Named);
                let start = self.instruments.enter(point);
                let expected = request.relations.len();
                let raw_replies = match self.walk.named() {
                    NamedFills::Unsupported => vec![Err(WalkError::Unsupported); expected],
                    NamedFills::Provider(fill) => fill(self.file, request, out),
                };
                let replies = if raw_replies.len() == expected {
                    raw_replies
                } else {
                    vec![Err(WalkError::Library); expected]
                };
                let count = u64::try_from(expected).unwrap_or(u64::MAX);
                self.instruments.leave(
                    start,
                    &[MeasurementCount {
                        name: CountName::from(LanguageCount::Relations),
                        value: CountAmount::from(count),
                    }],
                );
                replies
            }

            fn notes(&mut self, tree: &FileTree<I>, bytes: ByteSlice<'_>, out: &mut Bytes) {
                match self.walk.notes() {
                    FileNotes::Absent => {}
                    FileNotes::FromFile(write) => write(self.file, out),
                    FileNotes::FromSource(write) => write(self.file, tree, bytes, out),
                }
            }

            fn render(
                &mut self,
                request: RenderRequest<'_>,
                words: &mut Dictionary<I>,
            ) -> Result<RenderOutcome, WalkError> {
                match W::Renderer::SUPPORT {
                    RenderSupport::Supported => W::Renderer::render(self.file, request, words),
                    RenderSupport::Unsupported => Ok(RenderOutcome::Unsupported(
                        RenderReason::from(UNRENDERED_LANGUAGE_REASON),
                    )),
                }
            }
        }
    };
}

ryo_relations::each_relation!(file_source_answers);

/// Links a language's walk and project engines into a `LanguageConnection` or custom registrar.
#[macro_export]
macro_rules! link {
    (@project $project:expr, $instruments:expr) => { $crate::LinkedProject::new($project, $instruments) };
    (@project $project:expr, $instruments:expr, $plan:ty) => { $crate::LinkedProject::<_, _, $plan>::with_manifests($project, $instruments) };
    ($name:expr, walk: $walk:expr, project: $project:expr, $(manifests: $plan:ty,)? dictionaries: $dictionaries:expr, instruments: $instruments:expr, register: $registrar:expr $(,)?) => {
        {
            let dictionaries = $dictionaries;
            let instruments = $instruments;
            $crate::NumberedWalk::new($walk, dictionaries, ::core::clone::Clone::clone(&instruments)).map(
                |walk| {
                    $crate::LanguageRegistration::register(
                        $registrar,
                        $crate::LanguageName::from(::std::string::ToString::to_string(&$name)),
                        $crate::LanguageBuild::from(::std::string::ToString::to_string(
                            $crate::language_crate_version!(),
                        )),
                        walk,
                        $crate::link!(@project $project, instruments $(, $plan)?),
                    )
                },
            )
        }
    };
    ($name:expr, walk: $walk:expr, project: $project:expr, $(manifests: $plan:ty,)? dictionaries: $dictionaries:expr, instruments: $instruments:expr $(,)?) => {
        {
            struct OrdinaryRegistration;
            impl<I: $crate::Instruments> $crate::LanguageRegistration<I> for OrdinaryRegistration {
                type Registered = $crate::LanguageConnection<I>;

                fn register<W, P, D>(
                    &mut self,
                    name: $crate::LanguageName,
                    build: $crate::LanguageBuild,
                    walk: $crate::NumberedWalk<W, I, D>,
                    project: P,
                ) -> Self::Registered
                where
                    W: $crate::walk::interface::WalkUseCase<Instruments=I>,
                    D: $crate::Dictionaries<Instruments=I>,
                    P: $crate::ProjectEngine + 'static,
                {
                    walk.into_connection(name, build, project)
                }
            }
            $crate::link!(
                $name,
                walk: $walk,
                project: $project,
                $(manifests: $plan,)?
                dictionaries: $dictionaries,
                instruments: $instruments,
                register: &mut OrdinaryRegistration,
            )
        }
    };
}
