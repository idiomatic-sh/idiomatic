//! Pure membership against the selected language release, not the host interpreter.
use super::constants;
use super::interface::{
    StandardImportServicePort, StandardLibraryServicePort, WriteStandardLibraryServicePort,
};
use super::types::StandardLibraryInputs;
use super::types::{ModulePath, ReleaseCatalog, StandardLibraryMembership, TargetVersion};
use crate::domain::model::types::TextBuffer;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::name_facts::types::ImportedNameMatch;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Missing;
use ryo_language::PointName;
use ryo_language::RelationsItem;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::StandardLibraryImport;
use ryo_language::StandardLibraryImportRow;

impl From<TargetVersion> for ReleaseCatalog {
    fn from(target: TargetVersion) -> Self {
        let versioned: &[&str] = match (target.major.0, target.minor.0) {
            (3, 10) => constants::PY3_10,
            (3, 11) => constants::PY3_11,
            (3, 12) => constants::PY3_12,
            (3, 13) => constants::PY3_13,
            (3, 14) => constants::PY3_14,
            (3, 15) => constants::PY3_15,
            _ => return Self(None),
        };
        Self(Some(versioned))
    }
}
impl<I: Instruments, G: NodeServicePort, N: NameFactsServicePort, V: NameBatchServicePort>
    StandardLibraryServicePort for StandardLibraryService<I, StandardLibraryInputs<G, N, V>>
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    fn contains(
        &self,
        target: TargetVersion,
        absolute_module: ModulePath<'_>,
    ) -> StandardLibraryMembership {
        let Some(root) = absolute_module.0.split('.').next() else {
            return StandardLibraryMembership::Other;
        };
        if root.is_empty() {
            return StandardLibraryMembership::Other;
        }
        let Some(versioned) = ReleaseCatalog::from(target).0 else {
            return StandardLibraryMembership::UnverifiedRelease;
        };
        if constants::COMMON.binary_search(&root).is_ok() || versioned.binary_search(&root).is_ok()
        {
            StandardLibraryMembership::Standard
        } else {
            StandardLibraryMembership::Other
        }
    }
}

/// Projects standard library with the worker's node reader and instruments.
#[derive(Debug)]
pub(super) struct StandardLibraryService<I, Source, O = ()> {
    /// Selected inputs or a borrow of the worker owning them.
    catalog: Source,
    /// Worker-selected recorder.
    instruments: I,
    /// Bound row destination for the requested projection.
    rows: O,
}

impl<Voc: NameBatchServicePort, I: Instruments, G, N>
    StandardLibraryService<I, StandardLibraryInputs<G, N, Voc>>
{
    /// Bind the projection at worker construction.
    pub(super) const fn new(spelling: Voc, nodes: G, instruments: I, names: N) -> Self {
        Self {
            catalog: StandardLibraryInputs {
                spelling,
                nodes,
                names,
            },
            instruments,
            rows: (),
        }
    }
}

impl<Voc: NameBatchServicePort, I: Instruments, G: NodeServicePort, N: NameFactsServicePort>
    WriteStandardLibraryServicePort
    for StandardLibraryService<I, StandardLibraryInputs<G, N, Voc>>
{
    type Output<'a, O: Rows<StandardLibraryImportRow> + 'a>
        = StandardLibraryService<&'a I, &'a Self, &'a mut O>
    where
        Self: 'a;
}
impl<'a, I: Instruments, Worker: StandardLibraryServicePort<Recorder = I>, O>
    From<(&'a Worker, &'a mut O)> for StandardLibraryService<&'a I, &'a Worker, &'a mut O>
{
    fn from((worker, rows): (&'a Worker, &'a mut O)) -> Self {
        Self {
            catalog: worker,
            instruments: worker.instruments(),
            rows,
        }
    }
}

impl<
    I: Instruments,
    G: NodeServicePort,
    N: NameFactsServicePort,
    V: NameBatchServicePort,
    O: Rows<StandardLibraryImportRow>,
> StandardImportServicePort
    for StandardLibraryService<
        &I,
        &StandardLibraryService<I, StandardLibraryInputs<G, N, V>>,
        &mut O,
    >
{
    fn standard_library_import_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        target: TargetVersion,
        names: &mut TextBuffer,
        words: &mut Dictionary,
    ) {
        /// One row of the relation.
        type Row = <StandardLibraryImport as RelationsItem>::Row;
        let worker = self.catalog;
        let inputs = &worker.catalog;
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(StandardImportWriter.standard_library_import_rows)
        )));
        for Numbered { id, .. } in inputs.nodes.nodes_of_kind(syntax, Kind::Node(Node::Alias)) {
            let ImportedNameMatch::Imported(found) = inputs.names.imported(syntax, id, names)
            else {
                continue;
            };
            match worker.contains(target, ModulePath(<&str>::from(found.target))) {
                StandardLibraryMembership::Standard => self.rows.write(Row {
                    occurrence: inputs.nodes.node_cell(syntax, id),
                    target: inputs.spelling.word(words, found.target),
                    file: syntax.file,
                }),
                StandardLibraryMembership::Other => {}
                StandardLibraryMembership::UnverifiedRelease => self.rows.partial(
                    ReportText::from(constants::UNVERIFIED_CATALOG),
                    Missing::Any,
                ),
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
