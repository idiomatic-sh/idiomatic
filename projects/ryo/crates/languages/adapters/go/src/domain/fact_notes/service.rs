//! Implementation of `FactNotes`.

use super::constants::LINE_END;
use super::interface::FactNotes;
use super::types::{ImportNote, ImportPath, ImportSpelling, Note};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::go_names::interface::GoNames;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::ReadSyntax as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{Offset, Position, TreeRead as _};

/// Extracts file import facts with the provider's measuring kit.
#[derive(Debug)]
pub(crate) struct FactNotesService<I, N> {
    /// Instruments chosen when linking the provider.
    instruments: I,
    /// Resolve the path token of each written import.
    names: N,
}

impl<I, N> FactNotesService<I, N>
where
    I: ryo_language::Instruments,
    N: GoNames,
{
    /// Bind extraction to the provider's instruments.
    pub(crate) const fn new(instruments: I, names: N) -> Self {
        Self { instruments, names }
    }

    /// The package the import spec at `at` names: the decoded text of its path, the last node of the spec.
    fn import_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<ImportNote> {
        let path = tree.nodes(at).last()?;
        let decoded = self
            .names
            .decoded_at(tree, self.names.string_token(tree, path)?)?;
        if decoded.0.contains(LINE_END) {
            return None;
        }
        let (start, end) = (tree.start_at(at), tree.end_at(at));
        Some(ImportNote {
            path: ImportPath(decoded.0.as_ref().into()),
            start,
            end,
            text: spelled(tree, start, end),
        })
    }
}
/// The text from `start` to `end` as the file writes it, its whitespace left out.
fn spelled(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    start: Offset,
    end: Offset,
) -> ImportSpelling {
    let source = <&[u8]>::from(tree.source);
    let text = source
        .get(
            usize::try_from(u32::from(start)).unwrap_or(usize::MAX)
                ..usize::try_from(u32::from(end)).unwrap_or(usize::MAX),
        )
        .map(String::from_utf8_lossy)
        .unwrap_or_default();
    ImportSpelling(text.split_whitespace().collect::<String>().into())
}

impl<I: ryo_language::Instruments, N: GoNames> FactNotes for FactNotesService<I, N> {
    fn noted(&self, tree: &WalkedTree<'_, impl ryo_language::Instruments>) -> Note {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FactNotesService.noted)
            )));
        let imports = tree
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::ImportSpec)))
            .iter()
            .filter_map(|at| self.import_of(tree, *at))
            .collect();
        let note = Note { imports };
        self.instruments.leave(start, &[]);
        note
    }
}
