//! Pure membership against the selected language release, not the host interpreter.

use super::constants;
use super::interface::StandardLibrary;
use super::types::{ModulePath, StandardLibraryMembership, TargetVersion};
use crate::domain::model::types::TextBuffer;
use crate::domain::name_facts::interface::WriteNameFacts;

use crate::domain::node::interface::NodeServicePort;

use crate::domain::node::types::Numbered;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

/// The `standard_library` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StandardLibraryService;

impl StandardLibrary for StandardLibraryService {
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
        let versioned: &[&str] = match (target.major.0, target.minor.0) {
            (3, 10) => constants::PY3_10,
            (3, 11) => constants::PY3_11,
            (3, 12) => constants::PY3_12,
            (3, 13) => constants::PY3_13,
            (3, 14) => constants::PY3_14,
            (3, 15) => constants::PY3_15,
            _ => return StandardLibraryMembership::UnverifiedRelease,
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
pub(crate) struct StandardImportWriter<I, G, N, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker-selected node access.
    nodes: G,
    /// Worker-selected recorder.
    instruments: I,
    /// Import name reader.
    names: N,
}

impl<Voc: crate::domain::model_names::interface::NameBatchServicePort, I, G, N>
    StandardImportWriter<I, G, N, Voc>
{
    /// Bind the projection at worker construction.
    pub(crate) const fn new(spelling: Voc, nodes: G, instruments: I, names: N) -> Self {
        Self {
            spelling,
            nodes,
            instruments,
            names,
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: NodeServicePort,
    N: WriteNameFacts,
> super::interface::WriteStandardLibrary for StandardImportWriter<I, G, N, Voc>
{
    fn standard_library_import_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        target: TargetVersion,
        names: &mut TextBuffer,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::StandardLibraryImportRow>,
    ) {
        /// One row of the relation.
        type Row = <ryo_language::StandardLibraryImport as ryo_language::RelationsItem>::Row;
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StandardImportWriter.standard_library_import_rows)
            )));
        for Numbered { id, .. } in self.nodes.nodes_of_kind(syntax, Kind::Node(Node::Alias)) {
            let Some(found) = self.names.imported(syntax, id, names) else {
                continue;
            };
            match StandardLibraryService.contains(target, ModulePath(<&str>::from(found.target))) {
                StandardLibraryMembership::Standard => rows.write(Row {
                    occurrence: self.nodes.node_cell(syntax, id),
                    target: self.spelling.word(words, found.target),
                    file: syntax.file,
                }),
                StandardLibraryMembership::Other => {}
                StandardLibraryMembership::UnverifiedRelease => rows.partial(
                    ryo_language::ReportText::from(constants::UNVERIFIED_CATALOG),
                    ryo_language::Missing::Any,
                ),
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
