//! Compose host services and collect actual rows for provider tests and benchmarks.
#![cfg_attr(doc, doc = include_str!("../README.md"))]
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::collections::vocabularies;
use ryo_relations::terms::interface::TermsServicePort;
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_tree::trees::interface::TreesServicePort as FileTrees;
use std::collections::BTreeMap;
use std::fmt::{Debug, Formatter, Result as FormatResult};

#[cfg(test)]
mod lib_test;

/// Bind dictionary operations to the recorder chosen by the fixture.
pub fn dictionaries<I>(instruments: I) -> impl Dictionaries<Instruments = I>
where
    I: Instruments,
{
    let history = ryo_symbols::history::factory::new(instruments.clone());
    let lookup = ryo_symbols::lookup::factory::new(instruments.clone(), history);
    ryo_symbols::factory::new(instruments, lookup)
}

/// Select the same grammar, text and posting services for every replay in this suite.
pub fn trees<I>(kit: I) -> impl FileTrees
where
    I: Instruments,
{
    let indexes = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    let numbering = ryo_tree::numbering::factory::new(kit.clone());
    let lookup = ryo_tree::tree_lookup::factory::new(
        kit.clone(),
        indexes,
        numbering.clone(),
        ryo_tree::tree_text::factory::new(kit.clone()),
    );
    let cursor = kit.clone();
    ryo_tree::factory::new(
        kit.clone(),
        lookup.clone(),
        move || {
            ryo_tree::tree_read::factory::new(
                kit.clone(),
                numbering.clone(),
                lookup.clone(),
                ryo_tree::tree_write::factory::new(kit.clone()),
            )
        },
        move || ryo_tree::locate::factory::new(cursor.clone()),
    )
}
/// Bind the test recorder to each vocabulary.
pub fn terms(instruments: impl Instruments) -> impl TermsServicePort + Clone + Send + Sync {
    ryo_relations::terms::factory::new(
        instruments.clone(),
        vocabularies::declaration_kind::factory::new(instruments.clone()),
        vocabularies::parameter_kind::factory::new(instruments.clone()),
        vocabularies::value_kind::factory::new(instruments.clone()),
        vocabularies::mapping_kind::factory::new(instruments.clone()),
        vocabularies::dependency_kind::factory::new(instruments.clone()),
        vocabularies::dependency_origin::factory::new(instruments),
    )
}

/// Select the catalog and all row encoders on the same fixture recorder.
pub fn catalog(kit: impl Instruments) -> impl CatalogServicePort + Send + Sync {
    let cells = cells(kit.clone());
    let writer = ryo_relations::row_writer::factory::new(kit.clone());
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), kit.clone());
    ryo_relations::factory::new(
        description(kit.clone()),
        terms(kit.clone()),
        cells,
        writer,
        form,
        kit,
    )
}

/// Bind word encoders at the fixture edge.
pub fn cells(kit: impl Instruments) -> impl CellsServicePort + Clone + Send + Sync {
    ryo_relations::cells::factory::new(kit)
}
/// Select catalog descriptions on the same recorder.
pub fn description(kit: impl Instruments) -> impl DescriptionServicePort + Clone + Send + Sync {
    ryo_relations::description::factory::new(kit)
}

/// Select the encoder that observes the same recording session as the reader.
#[must_use = "the fixture needs the returned collector"]
pub fn collect(kit: impl Instruments) -> Collect<impl CellsServicePort> {
    Collect::new(cells(kit))
}

/// In-memory `Rows` collector used for manifest/project reads.
pub struct Collect<C> {
    /// Encoder selected by the test composition root.
    cells: C,
    /// Emitted rows keyed by `Relation` (stored as raw u64 words).
    rows: BTreeMap<Relation, Vec<Vec<u64>>>,
    /// Partial causes keyed by `Relation`.
    partials: BTreeMap<Relation, Vec<String>>,
    /// Original reports before text formatting for replay.
    raw: Vec<(Relation, String, Missing)>,
    /// Reports scoped to one source file.
    at: Vec<(Relation, FileId, String, Missing)>,
}

impl<C> Debug for Collect<C> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        f.debug_struct("Collect")
            .field("rows", &self.rows)
            .field("partials", &self.partials)
            .finish_non_exhaustive()
    }
}

impl<C: CellsServicePort> Collect<C> {
    /// Actual encoded rows, in the order emitted for each relation.
    #[must_use = "compare emitted rows against the fixture"]
    pub const fn rows(&self) -> &BTreeMap<Relation, Vec<Vec<u64>>> {
        &self.rows
    }

    /// Partial reports grouped by the affected relation.
    #[must_use = "compare partial reports against the fixture"]
    pub const fn partials(&self) -> &BTreeMap<Relation, Vec<String>> {
        &self.partials
    }

    /// Reports for the entire project, in delivery order.
    #[must_use = "compare the project reports with the fixture"]
    pub fn raw_partials(&self) -> &[(Relation, String, Missing)] {
        &self.raw
    }

    /// Reports associated with one file, in delivery order.
    #[must_use = "compare file identifiers and the scope of each report"]
    pub fn raw_partials_at(&self) -> &[(Relation, FileId, String, Missing)] {
        &self.at
    }

    /// Preserve file attribution and partial scope alongside the diagnostic.
    fn report(
        &mut self,
        relation: Relation,
        file: Option<FileId>,
        cause: ReportText<'_>,
        missing: Missing,
    ) {
        let cause = <&str>::from(cause);
        match file {
            Some(id) => self.at.push((relation, id, cause.to_owned(), missing)),
            None => self.raw.push((relation, cause.to_owned(), missing)),
        }
        let scoped = match missing {
            // Reserve scope prefixes so an unscoped cause cannot imitate a scoped report.
            Missing::Any
                if cause.starts_with("file=")
                    || cause.starts_with("kind=")
                    || cause.starts_with("cause=") =>
            {
                format!("cause={cause}")
            }
            Missing::Any => cause.to_owned(),
            Missing::Kind(kind) => format!("kind={kind:?} {cause}"),
        };
        let report = match file {
            None => scoped,
            Some(id) => format!("file={} {scoped}", u32::from(id)),
        };
        self.partials.entry(relation).or_default().push(report);
    }

    /// Bind the row encoder once and start with empty observations.
    #[must_use = "supply the collector to the operation under test"]
    pub fn new(cells: C) -> Self {
        Self {
            cells,
            rows: BTreeMap::new(),
            partials: BTreeMap::new(),
            raw: Vec::new(),
            at: Vec::new(),
        }
    }
}

/// Generates `Rows<R::Row>` for every catalog relation on `Collect`.
macro_rules! impl_collect_rows {
    (
        syntax { $( $sv:ident $sm:ident $sr:ident $sc:ident ; )* }
        manifest { $( $mv:ident $mm:ident $mr:ident $mc:ident ; )* }
        engine { $( $ev:ident $em:ident $er:ident $ec:ident ; )* }
    ) => {
        $( impl_collect_rows!(@one $sv $sm $sr); )*
        $( impl_collect_rows!(@one $mv $mm $mr); )*
        $( impl_collect_rows!(@one $ev $em $er); )*
    };
    (@one $variant:ident $module:ident $row:ident) => {
        impl<C: CellsServicePort> Rows<ryo_relations::catalog::schema::$row> for Collect<C> {
            fn write(&mut self, row: ryo_relations::catalog::schema::$row) {
                let words = self.cells.encode_row::<ryo_relations::catalog::schema::$variant>(row);
                self.rows
                    .entry(Relation::$variant)
                    .or_default()
                    .push(words.as_ref().iter().copied().map(u64::from).collect());
            }

            fn partial(&mut self, cause: ReportText<'_>, missing: Missing) {
                self.report(Relation::$variant, None, cause, missing);
            }

            fn partial_at(&mut self, file: FileId, cause: ReportText<'_>, missing: Missing) {
                self.report(Relation::$variant, Some(file), cause, missing);
            }
        }
    };
}

ryo_relations::each_relation!(impl_collect_rows);
