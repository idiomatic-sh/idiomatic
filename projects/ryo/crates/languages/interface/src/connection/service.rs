//! `ConnectionService`, `WalkFactSource`, and `link!`.

use super::concepts::column_fill::interface::ColumnFill;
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
    Connection, FileNotes, Fillers, NamedFills, NoSyntaxRenderer, SyntaxRenderer,
};
use super::types::{
    FactAnswer, FileCompleteness, FileRows, Fill, FillCompleteness, NamedRequest, RenderSupport,
};
use crate::author::types::{ByteSlice, Bytes, FixedNames, FixedWord};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_operators::{Demand, RenderOutcome, RenderReason, RenderRequest};
use ryo_relations::{AbsenceCause, Relation};
use ryo_symbols::{Dictionary, TextId};
use ryo_table::TableFill;
use ryo_tree::FileTree;

/// Unit service implementing `Connection` for language crates and macro expansions.
#[derive(Clone, Copy, Debug, Default)]
pub struct ConnectionService;

impl<W: Fillers + ?Sized> SyntaxRenderer<W> for NoSyntaxRenderer {
    const SUPPORT: RenderSupport = RenderSupport::Unsupported;

    fn render(
        &self,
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
}

/// Borrowed binding for direct visits to an existing provider, including fixture replays.
/// Registered readers receive their binding from `NumberedWalk` at link time.
#[derive(Debug)]
pub struct BoundFiles<'w, W: Fillers, F> {
    /// Walk selected by the composition root.
    walk: &'w W,
    /// Recording kit shared with the reader.
    instruments: &'w W::Instruments,
    /// Selected once for this worker.
    columns: F,
}

impl<'w, W: Fillers, F> BoundFiles<'w, W, F> {
    /// Binds the reader's dependencies once, before any files are visited.
    pub const fn with_writer(walk: &'w W, instruments: &'w W::Instruments, columns: F) -> Self {
        Self {
            walk,
            instruments,
            columns,
        }
    }
}

impl<W: Fillers, F: ColumnFill> FileSources<W> for BoundFiles<'_, W, F> {
    fn file_source<'a, 'f>(
        &'a self,
        file: &'a mut W::File<'f>,
    ) -> impl FactSource<Instruments = W::Instruments> + 'a
    where
        'f: 'a,
    {
        WalkFactSource::<W, _, _>::new(self.walk, self.instruments, &self.columns, file)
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
pub(crate) struct WalkFactSource<'a, 'f, W, I, F>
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
    /// Column dispatcher retained for the duration of this borrow.
    columns: &'a F,
}

impl<'a, 'f: 'a, W: Fillers<Instruments = I>, I, F> WalkFactSource<'a, 'f, W, I, F> {
    /// Keep the file borrow local to the active parse.
    pub(crate) const fn new(
        walk: &'a W,
        instruments: &'a I,
        columns: &'a F,
        file: &'a mut W::File<'f>,
    ) -> Self {
        Self {
            walk,
            file,
            instruments,
            columns,
        }
    }
}

/// Emits one monomorphized `Fillers` dispatch arm for a `Filled` catalog relation.
macro_rules! fill_arm {
    (
        $module:ident, $walk:ident, $provider:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident, $writer:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form NodeTable $nodes:tt,
        columns $columns:tt
    ) => {};
    (
        $module:ident, $walk:ident, $provider:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident, $writer:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form Filled $key:tt,
        size $size:ident, keys $keys:tt,
        columns { $( $( #[$col_doc:meta] )* $field:ident $col_variant:ident : $ty:ty => $kind:ident $(($convert:path))? ; )* }
    ) => {
        if $relation == Relation::$item {
            type Item = crate::$item;
            const WIDTH: usize = [ $( ::core::stringify!($field) ),* ].len();
            struct Arm<'a, 'f, W: Fillers<Instruments=I>, I: Instruments> {
                walk: &'a W,
                file: &'a mut W::File<'f>,
                words: &'a mut Dictionary<I>,
                demand: &'a Demand,
            }
            impl<W: Fillers<Instruments=I>, I: Instruments> crate::connection::concepts::column_fill::interface::FillRunner<Item>
                for Arm<'_, '_, W, I>
            {
                #[inline]
                fn call(
                    self,
                    rows: &mut impl ryo_relations::Rows<<Item as ryo_relations::RelationsItem>::Row>,
                ) -> Fill {
                    self.walk.$module(self.file, self.words, self.demand, rows)
                }
            }
            return $writer.run::<Item, WIDTH>($out, Arm::<$walk, _> {
                    walk: $provider,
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
        impl<W, I, F:ColumnFill> WalkFactSource<'_, '_, W, I,F>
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
                let provider = self.walk;
                let file = &mut *self.file;
                let columns = self.columns;
                $( $( ::ryo_relations::$module!(fill_arm, $module, W, provider, file, relation, demand, words, out, columns); )* )*
                FillResult {
                    answer: FactAnswer::Refused(AbsenceCause::NoSuchConstruct),
                    rows: CountAmount::from(0_u64),
                }
            }
        }

        impl<W, I,F:ColumnFill> FactSource for WalkFactSource<'_, '_, W, I,F>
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
                    RenderSupport::Supported => self.walk.renderer().render(self.file, request, words),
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
    (@project $project:expr, $instruments:expr, $plan:ty, $readers:expr $(,)?) => {{
        let kit = $instruments;
        $crate::LinkedProject::<_, _, $plan>::with_readers(
            $crate::ProjectEntryService::new($project, kit.clone()), $crate::ManifestDispatcher::new(kit.clone()), $readers, $crate::ProjectContextService,
            $crate::ManifestDemandService::new(kit.clone()), kit,
        )
    }};
    (@project $project:expr, $instruments:expr $(,)?) => {{
        let kit = $instruments;
        $crate::LinkedProject::new(
            $crate::ProjectEntryService::new($project, kit.clone()), $crate::ManifestDispatcher::new(kit.clone()), $crate::ProjectContextService,
            $crate::ManifestDemandService::new(kit.clone()), kit,
        )
    }};
    (@project $project:expr, $instruments:expr, $plan:ty $(,)?) => {{
        let kit = $instruments;
        $crate::LinkedProject::<_, _, $plan>::with_manifests(
            $crate::ProjectEntryService::new($project, kit.clone()), $crate::ManifestDispatcher::new(kit.clone()), $crate::ProjectContextService,
            $crate::ManifestDemandService::new(kit.clone()), kit,
        )
    }};
    ($name:expr, walk: $walk:expr, project: $project:expr, $(manifests: $plan:ty, $(readers: $readers:expr,)?)? dictionaries: $dictionaries:expr, instruments: $instruments:expr, register: $registrar:expr $(,)?) => {
        {
            let dictionaries = $dictionaries;
            let instruments = $instruments;
            $crate::NumberedWalk::from_walk($walk, dictionaries, ::core::clone::Clone::clone(&instruments)).map(
                |walk| {
                    $crate::LanguageRegistration::register(
                        $registrar,
                        $crate::LanguageName::from(::std::string::ToString::to_string(&$name)),
                        $crate::LanguageBuild::from(::std::string::ToString::to_string(
                            $crate::language_crate_version!(),
                        )),
                        walk,
                        $crate::link!(@project $project, instruments $(, $plan $(, $readers)?)?),
                    )
                },
            )
        }
    };
    ($name:expr, walk: $walk:expr, project: $project:expr, $(manifests: $plan:ty, $(readers: $readers:expr,)?)? dictionaries: $dictionaries:expr, instruments: $instruments:expr $(,)?) => {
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
                    $crate::RegisteredWalk::into_connection(walk, name, build, project)
                }
            }
            $crate::link!(
                $name,
                walk: $walk,
                project: $project,
                $(manifests: $plan, $(readers: $readers,)?)?
                dictionaries: $dictionaries,
                instruments: $instruments,
                register: &mut OrdinaryRegistration,
            )
        }
    };
}
