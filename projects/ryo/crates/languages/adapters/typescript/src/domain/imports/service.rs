//! Implementation of `Imports`: reads TypeScript import bindings and module specifiers.

use super::interface::Imports;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::constants::REQUIRE;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Whole-file static import writer and its syntax readers.
#[derive(Debug)]
pub(crate) struct ImportsService<'i, I> {
    /// Kit selected when linking the provider.
    instruments: &'i I,
}

impl<'i, I> ImportsService<'i, I> {
    /// Borrow the worker kit for a requested file batch.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Imports for ImportsService<'_, I> {
    fn static_import_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StaticImportRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ImportsService.static_import_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(
                file,
                &[
                    Kind::Node(Node::ImportDeclaration),
                    Kind::Node(Node::ImportExpression),
                    Kind::Node(Node::CallExpression),
                ],
            ) {
                let Some(target) = self.import_source(file, &mut words, at) else {
                    continue;
                };
                for binding in self.imports(file, at) {
                    rows.write(ryo_language::StaticImportRow {
                        occurrence: FileViewService.node_cell(file, at),
                        owner: ScopesService.owner(file, at),
                        binding: self.import_name(file, &mut words, binding),
                        target,
                        file: file.file,
                        span: FileViewService.span_at(file, at),
                    });
                }
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn imports<'a>(
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let bound = move |child: &Position| {
            matches!(
                SyntaxReadingService.kind(tree, *child),
                Kind::Node(
                    Node::ImportSpecifier
                        | Node::ImportDefaultSpecifier
                        | Node::ImportNamespaceSpecifier
                )
            )
        };
        let empty = NameFactsService.nodes(tree, at).find(bound).is_none();
        NameFactsService
            .nodes(tree, at)
            .filter(bound)
            .chain(empty.then_some(at))
    }

    fn import_name(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        if matches!(
            SyntaxReadingService.kind(tree, at),
            Kind::Node(Node::ImportExpression | Node::CallExpression)
        ) {
            return NameFactsService.unknown();
        }
        NameFactsService
            .nodes(tree, at)
            .filter(|child| SyntaxReadingService.kind(tree, *child) == Kind::Node(Node::Identifier))
            .last()
            .map_or_else(
                || NameFactsService.unknown(),
                |name| NameFactsService.identifier(tree, symbols, name),
            )
    }

    fn import_source(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol> {
        if SyntaxReadingService.kind(tree, at) == Kind::Node(Node::CallExpression) {
            let mut parts = NameFactsService.nodes(tree, at);
            let callee = parts.next()?;
            if SyntaxReadingService.kind(tree, callee) != Kind::Node(Node::Identifier)
                || NameFactsService.text(tree, callee).0 != REQUIRE
            {
                return None;
            }
            return Some(
                parts
                    .next()
                    .and_then(|source| NameFactsService.string(tree, symbols, source))
                    .unwrap_or_else(|| NameFactsService.unknown()),
            );
        }
        if SyntaxReadingService.kind(tree, at) == Kind::Node(Node::ImportExpression) {
            return Some(
                NameFactsService
                    .nodes(tree, at)
                    .next()
                    .and_then(|source| NameFactsService.string(tree, symbols, source))
                    .unwrap_or_else(|| NameFactsService.unknown()),
            );
        }
        NameFactsService
            .nodes(tree, at)
            .find_map(|child| NameFactsService.string(tree, symbols, child))
    }
}
