//! The `walked_values` service: file writers and value readers implementing `WalkedValues` over a finished HTML `FileTree`.

use super::interface::WalkedValues;
use super::types::Gap;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{HtmlFile, TextBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    ANCHOR, ARTICLE, ASIDE, BREAK, CODE, HEADINGS, HTML_NAMESPACE, ID, INLINE, NAME, NAV, SCRIPT,
    SECTION, STYLE, TEMPLATE, WORD_SPACE,
};
use crate::domain::syntax::interface::Attributes;
use crate::domain::syntax::service::kind_name;
use crate::domain::syntax::types::{
    Anchor, Defined, Flow, Kind, Property, Readability, Reference, Rootness, Section, Wording,
};
use ryo_language::{DeclarationKind, DefinesRow, NameText, ProseRow, ReferenceRow, ScopeRow};
use ryo_language::{FileTree, Position};

/// HTML document readers bound once for the lifetime of the walk.
#[derive(Debug)]
pub(crate) struct WalkedValuesService<V, I, A> {
    /// Classifies URL-valued attributes.
    attributes: A,
    /// Operations on the walked DOM.
    view: V,
    /// Instruments selected when linking the provider.
    instruments: I,
}

impl<V: FileView, I: ryo_language::Instruments, A: Attributes> WalkedValues
    for WalkedValuesService<V, I, A>
{
    fn defines_rows(
        &self,
        file: &mut HtmlFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<DefinesRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedValuesService.defines_rows)
            )));
        let tree = file.tree;
        let scratch = &mut *file.text_scratch;
        for at in self.view.elements(tree) {
            let elem_kind = self.view.kind(tree, at);
            if !matches!(elem_kind, Kind::Node(Node::Element | Node::Attribute)) {
                continue;
            }
            let (declared, name) = match self.defined(tree, at) {
                Defined::Section(heading) => {
                    self.section_name_into(tree, heading, scratch);
                    (
                        DeclarationKind::Section,
                        self.view.word(words, NameText::from(scratch.0.as_str())),
                    )
                }
                Defined::Label => (
                    DeclarationKind::Label,
                    self.view
                        .word(words, self.view.property(tree, at, Property::Value)),
                ),
                Defined::Nothing => continue,
            };
            let refinement = self.view.word(words, kind_name(elem_kind));
            rows.write(DefinesRow {
                id: self.view.node_cell(file.file, at),
                kind: declared,
                refinement,
                name,
                owner: self.view.node_cell(file.file, self.owner(tree, at)),
                file: file.file,
                span: self.view.span_at(tree, at),
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn prose_rows(
        &self,
        file: &mut HtmlFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ProseRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedValuesService.prose_rows)
            )));
        let tree = file.tree;
        let scratch = &mut *file.text_scratch;
        for at in self.view.elements(tree) {
            if self.view.kind(tree, at) == Kind::Node(Node::Element)
                && self.run_words(tree, at) == Wording::Words
            {
                self.run_name_into(tree, at, scratch);
                rows.write(ProseRow {
                    id: self.view.node_cell(file.file, at),
                    owner: self.view.node_cell(file.file, self.run_owner(tree, at)),
                    text: self.view.word(words, NameText::from(scratch.0.as_str())),
                    file: file.file,
                    span: self.view.span_at(tree, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn scope_rows(
        &self,
        file: &HtmlFile<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ScopeRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedValuesService.scope_rows)
            )));
        let tree = file.tree;
        for at in self.view.elements(tree) {
            if matches!(
                self.view.kind(tree, at),
                Kind::Node(Node::SourceFile | Node::Element)
            ) && (self.is_root(tree, at) == Rootness::Root
                || self.section(tree, at) == Section::Section)
            {
                rows.write(ScopeRow {
                    parent: self.view.node_cell(file.file, self.owner(tree, at)),
                    child: self.view.node_cell(file.file, at),
                    file: file.file,
                    span: self.view.span_at(tree, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn reference_rows(
        &self,
        file: &HtmlFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ReferenceRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedValuesService.reference_rows)
            )));
        let tree = file.tree;
        for at in self.view.elements(tree) {
            if self.view.kind(tree, at) == Kind::Node(Node::Attribute)
                && self.reference(tree, at) == Reference::Url
            {
                rows.write(ReferenceRow {
                    occurrence: self.view.node_cell(file.file, at),
                    owner: self.view.node_cell(file.file, self.owner(tree, at)),
                    target: self.view.word(words, self.view.target(tree, at)),
                    file: file.file,
                    span: self.view.span_at(tree, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn is_root(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Rootness {
        if self.view.parent(tree, at) == at {
            Rootness::Root
        } else {
            Rootness::Inner
        }
    }

    fn section(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Section {
        if self.view.kind(tree, at) == Kind::Node(Node::Element)
            && matches!(
                <&str>::from(self.view.property(tree, at, Property::Name)),
                ARTICLE | ASIDE | NAV | SECTION
            )
        {
            Section::Section
        } else {
            Section::Other
        }
    }

    fn owner(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Position {
        let mut cursor = self.view.parent(tree, at);
        while cursor != self.view.parent(tree, cursor)
            && self.section(tree, cursor) != Section::Section
        {
            cursor = self.view.parent(tree, cursor);
        }
        cursor
    }

    fn defined(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Defined {
        if self.anchor(tree, at) == Anchor::Definition {
            return Defined::Label;
        }
        if self.section(tree, at) == Section::Section
            && let Some(heading) = self.title(tree, at)
        {
            return Defined::Section(heading);
        }
        Defined::Nothing
    }

    fn section_name_into(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        heading: Position,
        out: &mut TextBuffer,
    ) {
        out.0.clear();
        let mut any = Wording::Silent;
        self.title_words(tree, heading, out, &mut any);
    }

    fn reference(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        at: Position,
    ) -> Reference {
        let element = self.view.parent(tree, at);
        self.attributes.url_valued(
            [
                self.view.property(tree, element, Property::Namespace),
                self.view.property(tree, element, Property::Name),
            ],
            [
                self.view.property(tree, at, Property::Namespace),
                self.view.property(tree, at, Property::Name),
            ],
        )
    }

    fn run_owner(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Position {
        if self.section(tree, at) == Section::Section {
            at
        } else {
            self.owner(tree, at)
        }
    }

    fn run_words(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Wording {
        if self.view.kind(tree, at) != Kind::Node(Node::Element)
            || self.flow(tree, at) == Flow::Inline
            || self.readable(tree, at) == Readability::Excluded
        {
            return Wording::Silent;
        }
        let mut any = Wording::Silent;
        self.gather(tree, None, at, &mut any, &mut Gap::Closed);
        any
    }

    fn run_name_into(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        at: Position,
        out: &mut TextBuffer,
    ) {
        out.0.clear();
        let mut any = Wording::Silent;
        self.gather(tree, Some(out), at, &mut any, &mut Gap::Closed);
    }
}

impl<V: FileView, I: ryo_language::Instruments, A: Attributes> WalkedValuesService<V, I, A> {
    /// Bind DOM reads and relation measurements.
    pub(crate) const fn new(view: V, instruments: I, attributes: A) -> Self {
        Self {
            attributes,
            view,
            instruments,
        }
    }
    /// An HTML identifier attribute defines an anchor.
    fn anchor(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Anchor {
        if !<&str>::from(self.view.property(tree, at, Property::Namespace)).is_empty()
            || <&str>::from(self.view.property(tree, at, Property::Value)).is_empty()
        {
            return Anchor::Other;
        }
        let name = <&str>::from(self.view.property(tree, at, Property::Name));
        let element = self.view.parent(tree, at);
        if name == ID
            || (name == NAME
                && <&str>::from(self.view.property(tree, element, Property::Name)) == ANCHOR
                && <&str>::from(self.view.property(tree, element, Property::Namespace))
                    == HTML_NAMESPACE)
        {
            Anchor::Definition
        } else {
            Anchor::Other
        }
    }

    /// The heading that titles the section at `at`: the first `h1` to `h6` it holds, outside the sections it holds.
    fn title(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        self.view.children(tree, at).find_map(|child| {
            if self.view.kind(tree, child) != Kind::Node(Node::Element)
                || self.section(tree, child) == Section::Section
            {
                return None;
            }
            if HEADINGS.contains(&<&str>::from(self.view.property(
                tree,
                child,
                Property::Name,
            ))) {
                return Some(child);
            }
            self.title(tree, child)
        })
    }

    /// Writes the words of the text the element at `at` holds, one space apart.
    fn title_words(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        at: Position,
        name: &mut TextBuffer,
        any: &mut Wording,
    ) {
        let space = <&str>::from(WORD_SPACE);
        for child in self.view.children(tree, at) {
            match self.view.kind(tree, child) {
                Kind::Node(Node::Text) => {
                    for word in <&str>::from(self.view.property(tree, child, Property::Value))
                        .split_whitespace()
                    {
                        if *any == Wording::Words {
                            name.0.push_str(space);
                        }
                        name.0.push_str(word);
                        *any = Wording::Words;
                    }
                }
                Kind::Node(Node::Element) => self.title_words(tree, child, name, any),
                Kind::Node(
                    Node::SourceFile
                    | Node::Document
                    | Node::DocumentType
                    | Node::Attribute
                    | Node::Comment
                    | Node::DocumentFragment
                    | Node::Name
                    | Node::Namespace
                    | Node::Prefix
                    | Node::Value
                    | Node::PublicId
                    | Node::SystemId
                    | Node::DocumentMode,
                )
                | Kind::Token(_)
                | Kind::Extra(_) => {}
            }
        }
    }

    /// Human-readable text excludes script and style data and template contents: the element at `at` and what it sits in.
    fn readable(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        at: Position,
    ) -> Readability {
        let mut cursor = at;
        loop {
            if matches!(
                <&str>::from(self.view.property(tree, cursor, Property::Name)),
                SCRIPT | STYLE | TEMPLATE
            ) {
                return Readability::Excluded;
            }
            if cursor == self.view.parent(tree, cursor) {
                return Readability::Prose;
            }
            cursor = self.view.parent(tree, cursor);
        }
    }

    /// Whether the element at `at` is part of the run around it or holds a run of its own.
    fn flow(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Flow {
        if INLINE.contains(&<&str>::from(self.view.property(tree, at, Property::Name))) {
            Flow::Inline
        } else {
            Flow::Block
        }
    }

    /// Walks the text of the run at `at`, writing each word into `name` when it is given, and noting in `any` that a word was read.
    fn gather(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        mut name: Option<&mut TextBuffer>,
        at: Position,
        any: &mut Wording,
        gap: &mut Gap,
    ) {
        let space = <&str>::from(WORD_SPACE);
        for child in self.view.children(tree, at) {
            match self.view.kind(tree, child) {
                Kind::Node(Node::Text) => {
                    let text = <&str>::from(self.view.property(tree, child, Property::Value));
                    if text.starts_with(char::is_whitespace) {
                        *gap = Gap::Open;
                    }
                    let mut words = text.split_whitespace().peekable();
                    while let Some(word) = words.next() {
                        if let Some(buffer) = name.as_deref_mut() {
                            if *gap == Gap::Open && *any == Wording::Words {
                                buffer.0.push_str(space);
                            }
                            buffer.0.push_str(word);
                        }
                        *any = Wording::Words;
                        *gap = if words.peek().is_some() || text.ends_with(char::is_whitespace) {
                            Gap::Open
                        } else {
                            Gap::Closed
                        };
                    }
                }
                Kind::Node(Node::Element) => {
                    let tag = <&str>::from(self.view.property(tree, child, Property::Name));
                    if tag == CODE || tag == BREAK || self.flow(tree, child) == Flow::Block {
                        *gap = Gap::Open;
                    } else if self.readable(tree, child) == Readability::Prose {
                        self.gather(tree, name.as_deref_mut(), child, any, gap);
                    } else {
                        // Excluded subtrees (script/style/template) contribute neither words nor gaps.
                    }
                }
                Kind::Node(
                    Node::SourceFile
                    | Node::Document
                    | Node::DocumentType
                    | Node::Attribute
                    | Node::Comment
                    | Node::DocumentFragment
                    | Node::Name
                    | Node::Namespace
                    | Node::Prefix
                    | Node::Value
                    | Node::PublicId
                    | Node::SystemId
                    | Node::DocumentMode,
                )
                | Kind::Token(_)
                | Kind::Extra(_) => {}
            }
        }
    }
}
