//! Pure membership against the selected language release, not the host interpreter.
//! Writer point names stay stable for replay across changes to service ownership.

use super::constants;
use super::interface::StandardLibrary;
use super::types::{ModulePath, StandardLibraryMembership, TargetVersion};
use crate::domain::model::types::TextBuffer;
use crate::domain::node_projection::types::Numbered;
use crate::domain::node_projection::types::SyntaxFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

/// The `standard_library` concept's implementation.
#[derive(Debug)]
pub(crate) struct StandardLibraryService<I, N, F> {
    /// Typed syntax projections.
    nodes: N,
    /// Import paths from parser payloads.
    facts: F,
    /// Recording kit selected at the provider root.
    instruments: I,
}
impl<I: ryo_language::Instruments, N, F> StandardLibraryService<I, N, F> {
    /// Bind the worker and its projections at link time.
    pub(crate) const fn new(nodes: N, facts: F, instruments: I) -> Self {
        Self {
            nodes,
            facts,
            instruments,
        }
    }
}
impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::NodeRows
        + crate::domain::node_projection::interface::NodeWords,
    F: crate::domain::name_facts::interface::NameFacts,
> StandardLibrary for StandardLibraryService<I, N, F>
{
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

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::NodeRows
        + crate::domain::node_projection::interface::NodeWords,
    F: crate::domain::name_facts::interface::NameFacts,
> super::interface::WriteStandardLibrary for StandardLibraryService<I, N, F>
{
    fn standard_library_import_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        target: TargetVersion,
        names: &mut TextBuffer,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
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
            let Some(found) = self.facts.imported(syntax, id, names) else {
                continue;
            };
            match self.contains(target, ModulePath(<&str>::from(found.target))) {
                StandardLibraryMembership::Standard => rows.write(Row {
                    occurrence: self.nodes.node_cell(syntax, id),
                    target: self.nodes.word(words, found.target),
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
