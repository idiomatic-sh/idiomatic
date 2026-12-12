//! `ConnectionService`, `FileSource`, and `link!`.

use super::concepts::filler_writer::types::FillResult;
use super::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use super::constants::{
    IMPACT_INCOMPLETE, IMPACT_LEXICALLY_COMPLETE, IMPACT_PRESERVED, PHASE_PARSE, PHASE_VALIDATION,
    UNRENDERED_LANGUAGE_REASON,
};
use super::errors::WalkError;
use super::interface::{
    Connection, FactSource, FillItem, Fillers, KeyedFillItem, NoSyntaxRenderer, SyntaxRenderer,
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
    AbsenceCause, Catalog as _, CatalogMembership, CatalogService, Cells as _, CellsService,
    FileId, Relation, RelationsItem, Rows, Symbol,
};
use ryo_symbols::{Dictionary, Intern as _, TextBytes, TextId};
use ryo_table::{ByteSpan, TableFill};
use ryo_tree::{ChildOrdinal, DiagnosticPhase, FileTree, TreeImpact, TreeText as _};

/// Unit service implementing `Connection` for language crates and macro expansions.
#[derive(Clone, Copy, Debug, Default)]
pub struct ConnectionService;

impl<W: Fillers + ?Sized> SyntaxRenderer<W> for NoSyntaxRenderer {
    const SUPPORT: RenderSupport = RenderSupport::Unsupported;

    fn render(
        _file: &mut W::File<'_>,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::Unsupported(RenderReason::from(
            UNRENDERED_LANGUAGE_REASON,
        )))
    }
}

/// Interns `text` into the per-file `Dictionary` and converts the resulting `TextId` to `Symbol`.
#[inline]
fn intern_symbol(words: &mut Dictionary, text: TextBytes<'_>) -> Symbol {
    Symbol::from(u32::from(words.intern(text)))
}

/// Stable query vocabulary spelling for a diagnostic phase.
#[inline]
fn phase_text(phase: DiagnosticPhase) -> TextBytes<'static> {
    match phase {
        DiagnosticPhase::Parse => TextBytes::from(PHASE_PARSE),
        DiagnosticPhase::Validation => TextBytes::from(PHASE_VALIDATION),
    }
}

/// Stable query vocabulary spelling for a diagnostic tree impact.
#[inline]
fn impact_text(impact: TreeImpact) -> TextBytes<'static> {
    match impact {
        TreeImpact::Preserved => TextBytes::from(IMPACT_PRESERVED),
        TreeImpact::LexicallyComplete => TextBytes::from(IMPACT_LEXICALLY_COMPLETE),
        TreeImpact::Incomplete => TextBytes::from(IMPACT_INCOMPLETE),
    }
}

impl Connection for ConnectionService {
    fn file_source<'a, 'f, W, I>(
        &self,
        file: &'a mut W::File<'f>,
        instruments: &'a I,
    ) -> impl FactSource + 'a
    where
        W: Fillers,
        I: Instruments,
        'f: 'a,
    {
        FileSource::<W, I> { file, instruments }
    }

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
        tree: &FileTree,
        file: FileId,
        words: &mut Dictionary,
        rows: &mut impl Rows<SyntaxErrorRow>,
    ) {
        for (number, diagnostic) in tree.diagnostics().enumerate() {
            let ordinal = ChildOrdinal::from(u32::try_from(number).unwrap_or(u32::MAX));
            rows.write(SyntaxErrorRow {
                id: CellsService.diagnostic_id(file, ordinal),
                message: intern_symbol(
                    words,
                    TextBytes::from(<&str>::from(diagnostic.message).as_bytes()),
                ),
                phase: intern_symbol(words, phase_text(diagnostic.metadata.phase)),
                impact: intern_symbol(words, impact_text(diagnostic.metadata.impact)),
                code: intern_symbol(
                    words,
                    TextBytes::from(<&str>::from(diagnostic.metadata.code).as_bytes()),
                ),
                file,
                span: ByteSpan {
                    start: diagnostic.start,
                    end: diagnostic.end,
                },
            });
        }
    }

    fn filled<I>(
        &self,
        instruments: &impl Instruments,
        file: &mut <I::Walk as Fillers>::File<'_>,
        words: &mut Dictionary,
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
        words: &mut Dictionary,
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

/// Concrete `FactSource` lent by `Connection::file_source`.
struct FileSource<'a, 'f, W, I>
where
    W: Fillers,
    'f: 'a,
{
    /// Language's per-file state lent for the visit.
    file: &'a mut W::File<'f>,
    /// Measuring kit held by the language walk.
    instruments: &'a I,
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
            struct Arm<'a, 'f, W: Fillers, I: Instruments> {
                instruments: &'a I,
                file: &'a mut W::File<'f>,
                words: &'a mut Dictionary,
                demand: &'a Demand,
            }
            impl<W: Fillers, I: Instruments> crate::connection::concepts::filler_writer::service::FillRunner<Item>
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
        impl<W, I> FileSource<'_, '_, W, I>
        where
            W: Fillers,
            I: Instruments,
        {
            /// Dispatches one catalog relation fill to its generated `Fillers` method.
            fn answered(
                &mut self,
                relation: Relation,
                demand: &Demand,
                words: &mut Dictionary,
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

        impl<W, I> FactSource for FileSource<'_, '_, W, I>
        where
            W: Fillers,
            I: Instruments,
        {
            fn completeness(&self) -> FileCompleteness {
                W::completeness(self.file)
            }

            fn fill(
                &mut self,
                relation: Relation,
                demand: &Demand,
                words: &mut Dictionary,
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
                request: NamedRequest<'_, '_>,
                out: &mut [&mut dyn TableFill],
            ) -> Vec<Result<FileRows, WalkError>> {
                let point = PointName::from(LanguagePoint::Named);
                let start = self.instruments.enter(point);
                let expected = request.relations.len();
                let raw_replies = W::named(self.file, request, out);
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

            fn notes(&mut self, tree: &FileTree, bytes: ByteSlice<'_>, out: &mut Bytes) {
                W::notes(self.file, tree, bytes, out);
            }

            fn render(
                &mut self,
                request: RenderRequest<'_>,
                words: &mut Dictionary,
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
    ($name:expr, walk: $walk:expr, project: $project:expr, $(manifests: $plan:ty,)? instruments: $instruments:expr, register: $registrar:expr $(,)?) => {
        {
            let instruments = $instruments;
            $crate::NumberedWalk::new($walk, ::core::clone::Clone::clone(&instruments)).map(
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
    ($name:expr, walk: $walk:expr, project: $project:expr, $(manifests: $plan:ty,)? instruments: $instruments:expr $(,)?) => {
        {
            struct OrdinaryRegistration;
            impl $crate::LanguageRegistration for OrdinaryRegistration {
                type Registered = $crate::LanguageConnection;

                fn register<W, I, P>(
                    &mut self,
                    name: $crate::LanguageName,
                    build: $crate::LanguageBuild,
                    walk: $crate::NumberedWalk<W, I>,
                    project: P,
                ) -> Self::Registered
                where
                    W: $crate::walk::interface::WalkUseCase,
                    I: $crate::Instruments,
                    P: $crate::ProjectEngine + 'static,
                {
                    $crate::LanguageConnection::new(name, build, walk, project)
                }
            }
            $crate::link!(
                $name,
                walk: $walk,
                project: $project,
                $(manifests: $plan,)?
                instruments: $instruments,
                register: &mut OrdinaryRegistration,
            )
        }
    };
}
