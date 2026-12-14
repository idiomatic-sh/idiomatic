//! `ConnectionService`, `ProviderFactSource`, and `link!`.

use super::concepts::filler_writer::types::FillResult;
use super::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use super::constants::UNRENDERED_LANGUAGE_REASON;
use super::errors::WalkError;
use super::interface::{
    Connection, FactSource, FileNotes, FillDispatch, FillItem, Fillers, KeyedFillDispatch,
    KeyedFillItem, NamedFills, NoSyntaxRenderer, SyntaxRenderer,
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
use ryo_relations::catalog::types::SyntaxErrorRow;
use ryo_relations::{
    catalog::interface::RelationsItem, catalog::types::CatalogMembership, catalog::types::Relation,
    cells::types::FileId, row_writer::interface::Rows, terms::types::AbsenceCause,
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
}

/// Concrete `FactSource` lent by `connection::factory::new`.
pub(super) struct ProviderFactSource<'a, 'f, W, I>
where
    W: Fillers<Instruments = I>,
    'f: 'a,
{
    /// Worker selected when this reader was opened.
    worker: &'a W,
    /// Language's per-file state lent for the visit.
    file: &'a mut W::File<'f>,
    /// Measuring kit held by the language walk.
    instruments: &'a I,
}

impl<'a, 'f: 'a, W, I> ProviderFactSource<'a, 'f, W, I>
where
    W: Fillers<Instruments = I>,
    I: Instruments,
{
    /// Bind only this model to the registered reader for the duration of its visit.
    pub(super) fn new(worker: &'a W, file: &'a mut W::File<'f>) -> Self {
        Self {
            worker,
            file,
            instruments: worker.instruments(),
        }
    }
}

/// Emits one monomorphized `Fillers` dispatch arm for a `Filled` catalog relation.
macro_rules! fill_arm {
    (
        $module:ident, $walk:ident, $worker:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident, $instruments:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form NodeTable $nodes:tt,
        columns $columns:tt
    ) => {};
    (
        $module:ident, $walk:ident, $worker:ident, $file:ident, $relation:ident, $demand:ident, $words:ident, $out:ident, $instruments:ident
        item $item:ident, row $row:tt, column $column:tt, expected $expected:tt,
        class $class:ident, scope $scope:ident, notes $notes:ident, form Filled $key:tt,
        size $size:ident, keys $keys:tt,
        columns { $( $( #[$col_doc:meta] )* $field:ident $col_variant:ident : $ty:ty => $kind:ident $(($convert:path))? ; )* }
    ) => {
        if $relation == Relation::$item {
            type Item = crate::$item;
            const WIDTH: usize = [ $( ::core::stringify!($field) ),* ].len();
            struct Arm<'a, 'f, W: Fillers<Instruments=I>, I: Instruments> {
                worker: &'a W,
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
                    rows: &mut impl ryo_relations::row_writer::interface::Rows<<Item as ryo_relations::catalog::interface::RelationsItem>::Row>,
                ) -> Fill {
                    self.worker.$module(self.file, self.words, self.demand, rows)
                }
            }
            return crate::connection::concepts::filler_writer::service::ColumnFill::new($out,$instruments)
                .run::<Item, WIDTH>(Arm::<$walk, _> {
                    worker: $worker,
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
        impl<W, I> ProviderFactSource<'_, '_, W, I>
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
                let worker = self.worker;
                let file = &mut *self.file;
                let instruments = self.instruments;
                $( $( ::ryo_relations::$module!(fill_arm, $module, W, worker, file, relation, demand, words, out, instruments); )* )*
                FillResult {
                    answer: FactAnswer::Refused(AbsenceCause::NoSuchConstruct),
                    rows: CountAmount::from(0_u64),
                }
            }
        }

        impl<W, I> FactSource for ProviderFactSource<'_, '_, W, I>
        where
            W: Fillers<Instruments=I>,
            I: Instruments,
        {
            type Instruments = I;
            fn completeness(&self) -> FileCompleteness {
                W::completeness(self.file)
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
                W::fills_are_complete(self.file)
            }

            fn named(
                &mut self,
                request: NamedRequest<'_, '_, I>,
                out: &mut [&mut dyn TableFill],
            ) -> Vec<Result<FileRows, WalkError>> {
                let point = PointName::from(LanguagePoint::Named);
                let start = self.instruments.enter(point);
                let expected = request.relations.len();
                let raw_replies = match W::named() {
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
                match W::notes() {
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

/// Checks the worker vocabulary before linking the walk and project engines.
///
/// Empty or duplicate fixed names return a [`FixedNamesError`](crate::FixedNamesError)
/// before the registrar selects a symbol table or receives the project.
#[macro_export]
macro_rules! link {
    (@project $project:expr, $instruments:expr) => { $crate::LinkedProject::new($project, $instruments) };
    (@project $project:expr, $instruments:expr, $plan:ty) => { $crate::LinkedProject::<_, _, $plan>::with_manifests($project, $instruments) };
    ($name:expr, walk: $walk:expr, project: $project:expr, $(manifests: $plan:ty,)? dictionaries: $dictionaries:expr, instruments: $instruments:expr, register: $registrar:expr $(,)?) => {
        {
            // Infer the caller's registrar from its borrow before selecting its pending type.
            // Keep the item out of the scope of all caller expressions.
            let prepare = {
                fn prepare<I, R, W, P, D>(
                    registrar: &mut R,
                    name: $crate::LanguageName,
                    build: $crate::LanguageBuild,
                    walk: $crate::NumberedWalk<W, I, D, <R as $crate::LanguageRegistration<I>>::Table>,
                    project: P,
                ) -> <R as $crate::LanguageRegistration<I>>::Pending<'_, W, P, D>
                where
                    I: $crate::Instruments,
                    R: $crate::LanguageRegistration<I>,
                    W: $crate::WalkFactoryServicePort<Worker: $crate::walk::interface::WalkProviderServicePort<Instruments = I>>,
                    D: $crate::Dictionaries<Instruments = I>,
                    P: $crate::ProjectEngine + 'static,
                {
                    ::core::convert::From::from((registrar, name, build, walk, project))
                }
                prepare
            };
            let dictionaries = $dictionaries;
            let instruments = $instruments;
            let registrar = &mut *$registrar;
            <$crate::NumberedWalk<_, _, _, _> as ::core::convert::TryFrom<_>>::try_from((
                $walk,
                dictionaries,
                || {
                    fn select_table<I, R>(registrar: &R, _: &I) -> <R as $crate::LanguageRegistration<I>>::Table
                    where
                        I: $crate::Instruments,
                        R: $crate::LanguageRegistration<I>,
                    {
                        $crate::LanguageRegistration::<I>::symbol_table(registrar)
                    }
                    select_table(&*registrar, &instruments)
                },
                ::core::clone::Clone::clone(&instruments),
            )).map(
                |walk| {
                    $crate::RegistrationServicePort::register(prepare(
                        registrar,
                        $crate::LanguageName::from(::std::string::ToString::to_string(&$name)),
                        $crate::LanguageBuild::from(::std::string::ToString::to_string(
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
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<Self::Instruments>,
        demand: &Demand,
        rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
    ) -> Fill {
        self.fill(file, words, rows);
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
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<Self::Instruments>,
        demand: &Demand,
        rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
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
                    self.fill_key(file, words, col, *key, rows);
                    Fill::Written(FillExtent::Asked)
                } else {
                    self.fill(file, words, rows);
                    Fill::Written(FillExtent::Whole)
                }
            }
            Demand::Columns(_) | Demand::Exists => {
                self.fill(file, words, rows);
                Fill::Written(FillExtent::Asked)
            }
        }
    }
}
