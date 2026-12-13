//! Implementation of `Visibilities`: reads `export` and class member accessibility modifiers.

use super::constants::{ACCESSIBILITIES, SPACE};
use super::interface::Visibilities;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use super::types::{Declaring, Visible};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, NameText, Position, Symbol};

/// Whole-file visibility writer and its syntax readers.
#[derive(Debug)]
pub(crate) struct VisibilitiesService<'i, I> {
    /// Kit selected when linking the provider.
    instruments: &'i I,
}

impl<'i, I> VisibilitiesService<'i, I> {
    /// Borrow the worker kit for a requested file batch.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

/// Whether node `at` produces a `defines` row of its own.
fn defined(tree: &TypeScriptFile<'_, impl ryo_language::Instruments>, at: Position) -> Declaring {
    if NameFactsService.declared(tree, at).next().is_some() {
        Declaring::Declares
    } else {
        Declaring::Silent
    }
}

/// Whether node `at` is a declaration an export can hold with its own `defines` row.
fn declaration(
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
        defined(tree, at)
    } else {
        Declaring::Silent
    }
}

/// Declarations held by an export statement.
fn exported<'a>(
    tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
    at: Position,
) -> impl Iterator<Item = Position> + 'a {
    let held = NameFactsService
        .nodes(tree, at)
        .find(|child| SyntaxReadingService.kind(tree, *child) != Kind::Node(Node::Decorator));
    let variables = held.filter(|each| {
        SyntaxReadingService.kind(tree, *each) == Kind::Node(Node::VariableDeclaration)
    });
    let own =
        held.filter(|each| variables.is_none() && declaration(tree, *each) == Declaring::Declares);
    own.into_iter()
        .chain(variables.into_iter().flat_map(move |list| {
            NameFactsService.nodes(tree, list).filter(move |each| {
                SyntaxReadingService.kind(tree, *each) == Kind::Node(Node::VariableDeclarator)
                    && defined(tree, *each) == Declaring::Declares
            })
        }))
}

/// Keyword tokens forming the visibility modifier(s) of `at`.
fn keywords<'a>(
    tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
    at: Position,
) -> impl Iterator<Item = Position> + 'a {
    let export = matches!(
        SyntaxReadingService.kind(tree, at),
        Kind::Node(Node::ExportNamedDeclaration | Node::ExportDefaultDeclaration)
    );
    let held = NameFactsService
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
                    ACCESSIBILITIES.contains(&NameFactsService.text(tree, *child).0)
                }
        })
}

impl<I: ryo_language::Instruments> Visibilities for VisibilitiesService<'_, I> {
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
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Visible> + 'a {
        let first = keywords(tree, at).next();
        let last = keywords(tree, at).last();
        let export = matches!(
            SyntaxReadingService.kind(tree, at),
            Kind::Node(Node::ExportNamedDeclaration | Node::ExportDefaultDeclaration)
        );
        let member = (!export && defined(tree, at) == Declaring::Declares).then_some(at);
        let declarations = export
            .then(|| exported(tree, at))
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
        for (place, keyword) in keywords(tree, visible.holder).enumerate() {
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
