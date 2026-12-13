//! The `fact_notes` service: free functions named by verb over the domain's types, with no IO and no ports. It notes the imports a
//! file writes when the parse reads it, for the project to read; the port `notes` writes them as bytes and reads them back.

use super::interface::FactNotes;
use super::types::{DottedPath, ImportForm, ImportNote, ImportSpelling, Level, Note};
use crate::domain::node_projection::interface::{IndexNodes, NodeRows};

use crate::domain::node_projection::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::AnyNodeRef;
use ruff_text_size::Ranged as _;
use ryo_language::{ByteSlice, FileTree, Offset, TreeRead as _};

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
fn ident_spelling<'a>(
    text: ryo_language::NameText<'a>,
    ident: &ruff_python_ast::Identifier,
) -> ryo_language::NameText<'a> {
    let start = usize::from(ident.start());
    let end = usize::from(ident.end());
    ryo_language::NameText::from(<&str>::from(text).get(start..end).unwrap_or_default())
}

/// Extracts file import facts with the provider's measuring kit.
#[derive(Debug)]
pub(crate) struct FactNotesService<I, N> {
    /// Resolve imports and alias positions in the same traversal.
    nodes: N,
    /// Instruments chosen when linking the provider.
    instruments: I,
}

impl<I: ryo_language::Instruments, N: IndexNodes + NodeRows> FactNotesService<I, N> {
    /// Bind extraction to the provider's instruments.
    pub(crate) const fn new(nodes: N, instruments: I) -> Self {
        Self { nodes, instruments }
    }
}

impl<I: ryo_language::Instruments, N: IndexNodes + NodeRows> FactNotes for FactNotesService<I, N> {
    fn noted_walk(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        table: &FileTree<impl ryo_language::Instruments>,
        source: ByteSlice<'_>,
    ) -> Note {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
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
                    let Some(id) = self.nodes.id_of(alias) else {
                        continue;
                    };
                    let span = table.span_of(id);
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
