//! Extract per-file import notes from Go syntax.

use super::constants::LINE_END;
use super::interface::FactNotesServicePort;
use super::types::{ImportNote, ImportPath, ImportSpelling, Note};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::literals::interface::LiteralTextServicePort;
use crate::domain::literals::types::UnquotedLiteral;
use crate::domain::literals::types::Written;
use crate::domain::nodes::types::Node;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::ChildNodes;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Text;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
/// Extracts file import facts with the provider's measuring kit.
#[derive(Debug)]
pub(super) struct FactNotesService<N, L, I> {
    /// Name reader selected for this worker.
    names: N,
    /// Decoder selected for this worker.
    literals: L,
    /// Instruments chosen when linking the provider.
    instruments: I,
}

impl<L: LiteralTextServicePort + Send + Sync + 'static, N: StringTokenServicePort, I: Instruments>
    FactNotesService<N, L, I>
{
    /// Bind extraction to the provider's instruments.
    pub(super) const fn new(names: N, literals: L, instruments: I) -> Self {
        Self {
            names,
            literals,
            instruments,
        }
    }

    /// The package the import spec at `at` names: the decoded text of its path, the last node of the spec.
    fn import_of(&self, tree: &WalkedTree<'_>, at: Position) -> Option<ImportNote> {
        let path = ChildNodes::from((tree.table, at)).last()?;
        let token = Option::from(self.names.string_token(tree, path))?;
        let UnquotedLiteral::Valid(decoded) = self
            .literals
            .unquoted(Written(Text::from((tree.table, tree.source, token)).0))
        else {
            return None;
        };
        if decoded.0.contains(LINE_END) {
            return None;
        }
        let (start, end) = (
            Element::from((tree.table, at)).span.start,
            Element::from((tree.table, at)).span.end,
        );
        Some(ImportNote {
            path: ImportPath(decoded.0.as_ref().into()),
            start,
            end,
            text: spelled(tree, start, end),
        })
    }
}

/// The text from `start` to `end` as the file writes it, its whitespace left out.
fn spelled(tree: &WalkedTree<'_>, start: Offset, end: Offset) -> ImportSpelling {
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

impl<
    L: LiteralTextServicePort + Send + Sync + 'static,
    N: StringTokenServicePort + Send + Sync + 'static,
    I: Instruments,
> FactNotesServicePort for FactNotesService<N, L, I>
{
    fn noted(&self, tree: &WalkedTree<'_>) -> Note {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FactNotesService.noted)
        )));
        let imports = tree.table[syntax_types::kind_bits(Kind::Node(Node::ImportSpec))]
            .iter()
            .filter_map(|at| self.import_of(tree, *at))
            .collect();
        let note = Note { imports };
        self.instruments.leave(start, &[]);
        note
    }
}
