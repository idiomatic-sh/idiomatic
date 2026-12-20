//! Extract static imports from walked syntax for the project reader. The notes codec handles serialization.
use super::interface::FactNotesServicePort;
use super::types::{DottedPath, ImportForm, ImportNote, ImportSpelling, Level, Note};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::{AnyNodeRef, Identifier};
use ruff_text_size::Ranged as _;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::author::types::ByteSlice;

/// Extracts whitespace-stripped source spelling for one byte range.
fn source_spelling(source: ByteSlice<'_>, start: Offset, end: Offset) -> ImportSpelling {
    let text = <&[u8]>::from(source)
        .get(
            usize::try_from(u32::from(start)).unwrap_or(usize::MAX)
                ..usize::try_from(u32::from(end)).unwrap_or(usize::MAX),
        )
        .map(String::from_utf8_lossy)
        .unwrap_or_default();
    ImportSpelling(text.split_whitespace().collect::<String>().into())
}

/// Extracts the source slice for a Ruff identifier.
fn ident_spelling<'a>(text: NameText<'a>, ident: &Identifier) -> NameText<'a> {
    let start = usize::from(ident.start());
    let end = usize::from(ident.end());
    NameText::from(<&str>::from(text).get(start..end).unwrap_or_default())
}

/// Extracts file import facts with the provider's measuring kit.
#[derive(Debug)]
pub(super) struct FactNotesService<I, G> {
    /// Syntax node access selected by the provider.
    nodes: G,
    /// Instruments chosen when linking the provider.
    instruments: I,
}

impl<I: Instruments, G: NodeServicePort> FactNotesService<I, G> {
    /// Bind extraction to the provider's instruments.
    pub(super) const fn new(nodes: G, instruments: I) -> Self {
        Self { nodes, instruments }
    }
}

impl<I: Instruments, G: NodeServicePort + Send + Sync + 'static> FactNotesServicePort
    for FactNotesService<I, G>
{
    fn noted_walk(
        &self,
        syntax: &SyntaxFile<'_>,
        table: &FileColumns,
        source: ByteSlice<'_>,
    ) -> Note {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FactNotesService.noted_walk)
        )));
        let text = syntax.text;
        let mut imports = Vec::new();
        let mut written_module = String::new();
        for kind in [Node::Import, Node::ImportFrom] {
            for Numbered { node, .. } in self.nodes.nodes_of_kind(syntax, Kind::Node(kind)) {
                let (is_import, level, module, aliases) = if let AnyNodeRef::StmtImport(stmt) = node
                {
                    (true, 0_u32, None, &stmt.names)
                } else if let AnyNodeRef::StmtImportFrom(stmt) = node {
                    (false, stmt.level, stmt.module.as_ref(), &stmt.names)
                } else {
                    continue;
                };
                written_module.clear();
                if let Some(ident) = module {
                    written_module.push_str(<&str>::from(ident_spelling(text, ident)));
                }
                let module_clean = written_module.trim_start_matches('.');
                for alias in aliases {
                    let crate::domain::node::types::NodePosition::Present(id) =
                        self.nodes.id_of(alias)
                    else {
                        continue;
                    };
                    let span = Element::from((table, id)).span;
                    let written_name = <&str>::from(ident_spelling(text, &alias.name));
                    let (form, path) = if is_import {
                        (ImportForm::Module, written_name.to_owned())
                    } else if written_name.len() == 1_usize && written_name.starts_with('*') {
                        (ImportForm::Everything, module_clean.to_owned())
                    } else if module_clean.is_empty() {
                        (ImportForm::Name, written_name.to_owned())
                    } else {
                        (ImportForm::Name, format!("{module_clean}.{written_name}"))
                    };
                    imports.push(ImportNote {
                        form,
                        level: Level(level),
                        path: DottedPath(path.into()),
                        start: span.start,
                        end: span.end,
                        text: source_spelling(source, span.start, span.end),
                    });
                }
            }
        }
        imports.sort_by_key(|note| u32::from(note.start));
        let note = Note { imports };
        self.instruments.leave(start, &[]);
        note
    }
}
