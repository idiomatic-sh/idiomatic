//! Implementation of `Visibilities`: reads `export` and class member accessibility modifiers.

use super::constants::{ACCESSIBILITIES, SPACE};
use super::interface::Visibilities;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use super::types::{Declaring, Visible};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, NameText, Position, Symbol};

/// Whole-file visibility writer and its syntax readers.
#[derive(Debug)]
pub(crate) struct VisibilitiesService<'i, I, N> {
    /// Kit selected when linking the provider.
    instruments: &'i I,
    /// Name operations selected at the provider root.
    names: &'i N,
}

impl<'i, I: ryo_language::Instruments, N: NameFacts> VisibilitiesService<'i, I, N> {
    /// Borrow the worker kit for a requested file batch.
    pub(crate) const fn new(instruments: &'i I, names: &'i N) -> Self {
        Self { instruments, names }
    }
    /// Whether node `at` produces a `defines` row of its own.
    fn defined(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Declaring {
        if self.names.declared(tree, at).next().is_some() {
            Declaring::Declares
        } else {
            Declaring::Silent
        }
    }

    /// Whether node `at` is a declaration an export can hold with its own `defines` row.
    fn declaration(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Declaring {
        let is_decl = matches!(
            SyntaxReadingService.kind(tree, at),
            Kind::Node(
                Node::FunctionDeclaration
                    | Node::TSDeclareFunction
                    | Node::ClassDeclaration
                    | Node::TSInterfaceDeclaration
                    | Node::TSTypeAliasDeclaration
                    | Node::TSEnumDeclaration
                    | Node::TSModuleDeclaration
            )
        );
        if is_decl {
            self.defined(tree, at)
        } else {
            Declaring::Silent
        }
    }

    /// Declarations held by an export statement.
    fn exported<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let held = self
            .names
            .nodes(tree, at)
            .find(|child| SyntaxReadingService.kind(tree, *child) != Kind::Node(Node::Decorator));
        let variables = held.filter(|each| {
            SyntaxReadingService.kind(tree, *each) == Kind::Node(Node::VariableDeclaration)
        });
        let own = held.filter(|each| {
            variables.is_none() && self.declaration(tree, *each) == Declaring::Declares
        });
        own.into_iter()
            .chain(variables.into_iter().flat_map(move |list| {
                self.names.nodes(tree, list).filter(move |each| {
                    SyntaxReadingService.kind(tree, *each) == Kind::Node(Node::VariableDeclarator)
                        && self.defined(tree, *each) == Declaring::Declares
                })
            }))
    }

    /// Keyword tokens forming the visibility modifier(s) of `at`.
    fn keywords<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let export = matches!(
            SyntaxReadingService.kind(tree, at),
            Kind::Node(Node::ExportNamedDeclaration | Node::ExportDefaultDeclaration)
        );
        let held = self
            .names
            .nodes(tree, at)
            .find(|child| SyntaxReadingService.kind(tree, *child) != Kind::Node(Node::Decorator))
            .map_or_else(
                || SyntaxReadingService.end_of(tree, at),
                |child| SyntaxReadingService.start_of(tree, child),
            );
        SyntaxReadingService
            .children(tree, at)
            .filter(move |child| {
                SyntaxReadingService.kind(tree, *child) == Kind::Token(Token::Keyword)
                    && if export {
                        SyntaxReadingService.end_of(tree, *child) <= held
                    } else {
                        ACCESSIBILITIES.contains(&self.names.text(tree, *child).0)
                    }
            })
    }
}

impl<I: ryo_language::Instruments, N: NameFacts> Visibilities for VisibilitiesService<'_, I, N> {
    fn visibility_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::VisibilityRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(VisibilitiesService.visibility_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(
                file,
                &[
                    Kind::Node(Node::ExportNamedDeclaration),
                    Kind::Node(Node::ExportDefaultDeclaration),
                    Kind::Node(Node::MethodDefinition),
                    Kind::Node(Node::PropertyDefinition),
                    Kind::Node(Node::AccessorProperty),
                ],
            ) {
                for visible in self.visible(file, at) {
                    rows.write(ryo_language::VisibilityRow {
                        occurrence: FileViewService.node_cell(file, visible.occurrence),
                        declaration: FileViewService.node_cell(file, visible.declaration),
                        text: self.written(file, &mut words, &visible),
                        file: file.file,
                        span: self.span(&visible),
                    });
                }
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn visible<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Visible> + 'a {
        let first = self.keywords(tree, at).next();
        let last = self.keywords(tree, at).last();
        let export = matches!(
            SyntaxReadingService.kind(tree, at),
            Kind::Node(Node::ExportNamedDeclaration | Node::ExportDefaultDeclaration)
        );
        let member = (!export && self.defined(tree, at) == Declaring::Declares).then_some(at);
        let declarations = export
            .then(|| self.exported(tree, at))
            .into_iter()
            .flatten()
            .chain(member);
        let pair = first.zip(last);
        declarations.filter_map(move |declaration| {
            pair.map(|(opening, closing)| Visible {
                holder: at,
                occurrence: opening,
                declaration,
                from: SyntaxReadingService.start_of(tree, opening),
                to: SyntaxReadingService.end_of(tree, closing),
            })
        })
    }

    fn span(&self, visible: &Visible) -> ByteSpan {
        ByteSpan {
            start: visible.from,
            end: visible.to,
        }
    }

    fn written(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        visible: &Visible,
    ) -> Symbol {
        let begun = SyntaxReadingService.begin_name(symbols);
        for (place, keyword) in self.keywords(tree, visible.holder).enumerate() {
            if place > 0 {
                SyntaxReadingService.push_text(symbols, NameText::from(SPACE));
            }
            SyntaxReadingService.push_span(
                symbols,
                tree.source,
                SyntaxReadingService.start_of(tree, keyword),
                SyntaxReadingService.end_of(tree, keyword),
            );
        }
        SyntaxReadingService.end_name(symbols, begun)
    }
}
