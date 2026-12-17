//! Write numbered syntax events, buffering each declaration until the roles of its parts are known.
use super::constants::EMPTY;
use super::types::HoldState;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{
    DeclPart, Decodings, HeldOp, OpIndex, TextBuffer, TextIndex, TextRange,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{BANG, IMPORTANT};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{
    ColonPresence, Field, Importance, Kind, NamePresence, Word, WordPosition, WordTotal,
};
use crate::domain::tokens::types::Token as Lexeme;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;

/// Reports whether `(bang, word)` forms CSS `!important`.
#[must_use = "discarding the returned value drops computed data"]
fn is_important_pair(bang: Word<'_>, word: Word<'_>) -> Importance {
    let bang_text: &str = bang.spelled.into();
    let word_text: &str = word.decoded.unwrap_or(word.spelled).into();
    if bang.kind == Kind::Token(Lexeme::Delim)
        && bang_text == BANG
        && word.kind == Kind::Token(Lexeme::Ident)
        && word_text.eq_ignore_ascii_case(IMPORTANT)
    {
        Importance::Important
    } else {
        Importance::Regular
    }
}

/// Returns the field role of the `place`-th non-trivia word of a declaration.
#[must_use = "discarding the returned value drops computed data"]
const fn declaration_word_field(
    place: WordPosition,
    word_count: WordTotal,
    name: NamePresence,
    colon: ColonPresence,
    importance: Importance,
) -> Field {
    let value_end = match importance {
        Importance::Important => word_count.0.saturating_sub(2),
        Importance::Regular => word_count.0,
    };
    if place.0 == 0 && matches!(name, NamePresence::Present) {
        Field::Name
    } else if matches!(importance, Importance::Important) && place.0 + 1 == word_count.0 {
        Field::Important
    } else if place.0 >= 2 && place.0 < value_end && matches!(colon, ColonPresence::Present) {
        Field::Value
    } else {
        Field::None
    }
}

/// Reusable declaration-buffering slices borrowed from `ParserScratch`.
pub(super) struct HeldBuffers<'a> {
    /// Buffered operations inside the currently open declaration.
    pub(super) ops: &'a mut Vec<HeldOp>,
    /// Concatenated decoded token text for buffered declarations.
    pub(super) text: &'a mut TextBuffer,
    /// Top-level non-trivia parts of the declaration being flushed.
    pub(super) parts: &'a mut Vec<DeclPart>,
    /// Per-op field roles indexed by `place` in `ops`.
    pub(super) roles: &'a mut Vec<Field>,
}

/// The tree written into the builder of a file's tree.
pub(super) struct Numbered<'b, 't, 'd, Tree, V> {
    /// Worker-bound decoder for direct and buffered tokens.
    view: &'d V,
    /// What the tree is written through.
    pub(super) builder: &'b mut Tree,
    /// The bytes of the file, which a token's text is read from.
    text: ByteSlice<'t>,
    /// How many diagnostics have been recorded for the file.
    pub(super) said: Count,
    /// Whether a declaration is currently open and buffering operations.
    holding: HoldState,
    /// Number of nested nodes open inside the buffered declaration.
    held_depth: Count,
    /// Reusable declaration buffering storage.
    held: HeldBuffers<'d>,
    /// What the library decoded of the tokens, kept beside the tree.
    decodings: &'d mut Decodings,
}

/// Returns the UTF-8 text of `from..to` in `text`, or empty when out of range / non-UTF-8.
fn spelled_slice(text: ByteSlice<'_>, from: Offset, to: Offset) -> NameText<'_> {
    NameText::from(SymbolText::from((text, from, to)))
}

/// Builds a `Word` view for `part` using `source` and `held_text`.
fn word_of<'a>(source: ByteSlice<'a>, held_text: &'a TextBuffer, part: DeclPart) -> Word<'a> {
    let spelled = if part.from == Offset::from(0_u32) && part.to == Offset::from(0_u32) {
        NameText::from(EMPTY)
    } else {
        spelled_slice(source, part.from, part.to)
    };
    let decoded = part
        .decoded
        .and_then(|range| held_text.0.get(range.start.0..range.end.0))
        .map(NameText::from);
    Word {
        kind: part.kind,
        spelled,
        decoded,
    }
}

impl<'b, 't, 'd, Tree: TreeRead, V: FileViewServicePort> Numbered<'b, 't, 'd, Tree, V> {
    /// A tree written through `builder`, whose stylesheet node is open, over the bytes `text` of the file.
    pub(super) fn new(
        builder: &'b mut Tree,
        text: ByteSlice<'t>,
        decodings: &'d mut Decodings,
        held: HeldBuffers<'d>,
        view: &'d V,
    ) -> Self {
        held.ops.clear();
        held.text.0.clear();
        held.parts.clear();
        held.roles.clear();
        Self {
            builder,
            view,
            text,
            said: Count::from(0_usize),
            holding: HoldState::Direct,
            held_depth: Count::from(0_usize),
            held,
            decodings,
        }
    }

    /// Collects the top-level non-trivia parts of the buffered declaration and assigns their field roles.
    fn assign_roles(&mut self) {
        let mut depth = 0_usize;
        self.held.parts.clear();
        for (place, op) in self.held.ops.iter().enumerate() {
            match *op {
                HeldOp::Enter(kind, _) => {
                    if depth == 0 {
                        self.held.parts.push(DeclPart {
                            place: OpIndex(place),
                            kind,
                            from: Offset::from(0_u32),
                            to: Offset::from(0_u32),
                            decoded: None,
                        });
                    }
                    depth += 1;
                }
                HeldOp::Leave(_) => depth = depth.saturating_sub(1),
                HeldOp::Token(kind, from, to, decoded) => {
                    if depth == 0
                        && !matches!(
                            kind,
                            Kind::Token(Lexeme::Whitespace) | Kind::Extra(Extra::Comment)
                        )
                    {
                        self.held.parts.push(DeclPart {
                            place: OpIndex(place),
                            kind,
                            from,
                            to,
                            decoded,
                        });
                    }
                }
            }
        }
        let word_count = WordTotal(self.held.parts.len());
        let name = if self
            .held
            .parts
            .first()
            .is_some_and(|part| part.kind == Kind::Token(Lexeme::Ident))
        {
            NamePresence::Present
        } else {
            NamePresence::Absent
        };
        let colon = if self
            .held
            .parts
            .get(1)
            .is_some_and(|part| part.kind == Kind::Token(Lexeme::Colon))
        {
            ColonPresence::Present
        } else {
            ColonPresence::Absent
        };
        let importance = if let [.., bang, word] = self.held.parts.as_slice() {
            is_important_pair(
                word_of(self.text, self.held.text, *bang),
                word_of(self.text, self.held.text, *word),
            )
        } else {
            Importance::Regular
        };
        self.held.roles.clear();
        self.held.roles.resize(self.held.ops.len(), Field::None);
        for (word_idx, part) in self.held.parts.iter().enumerate() {
            if let Some(slot) = self.held.roles.get_mut(part.place.0) {
                *slot = declaration_word_field(
                    WordPosition(word_idx),
                    word_count,
                    name,
                    colon,
                    importance,
                );
            }
        }
    }

    /// Writes what a closed declaration held, each of its parts in its role, and closes it at `at`.
    fn flush(&mut self, at: Offset) {
        self.assign_roles();
        for (place, op) in self.held.ops.iter().enumerate() {
            let field = FieldCode::from(self.held.roles.get(place).copied().unwrap_or(Field::None));
            match *op {
                HeldOp::Enter(kind, start) => {
                    self.builder
                        .enter_node(syntax_types::kind_bits(kind), field, start);
                }
                HeldOp::Leave(end) => self.builder.leave_node(end),
                HeldOp::Token(kind, from, to, None) => {
                    self.builder
                        .token(syntax_types::kind_bits(kind), field, from, to);
                }
                HeldOp::Token(kind, from, to, Some(range)) => {
                    self.builder
                        .token(syntax_types::kind_bits(kind), field, from, to);
                    if let Some(decoded) = self.held.text.0.get(range.start.0..range.end.0) {
                        self.view
                            .record(self.decodings, from, to, NameText::from(decoded));
                    }
                }
            }
        }
        self.held.ops.clear();
        self.held.text.0.clear();
        self.builder.leave_node(at);
    }
}

impl<Tree: TreeRead, V: FileViewServicePort> Numbered<'_, '_, '_, Tree, V> {
    /// Open a node, holding its children until declaration roles are available.
    pub(super) fn enter(&mut self, kind: Kind, at: Offset) {
        if self.holding == HoldState::Buffering {
            self.held.ops.push(HeldOp::Enter(kind, at));
            self.held_depth = Count::from(usize::from(self.held_depth).saturating_add(1));
            return;
        }
        self.builder.enter_node(
            syntax_types::kind_bits(kind),
            FieldCode::from(Field::None),
            at,
        );
        if kind == Kind::Node(Node::Declaration) {
            self.holding = HoldState::Buffering;
            self.held_depth = Count::from(0_usize);
            self.held.ops.clear();
            self.held.text.0.clear();
        }
    }

    /// Close a node and flush a complete declaration.
    pub(super) fn leave(&mut self, at: Offset) {
        if self.holding == HoldState::Buffering {
            let depth = usize::from(self.held_depth);
            if depth > 0 {
                self.held.ops.push(HeldOp::Leave(at));
                self.held_depth = Count::from(depth.saturating_sub(1));
            } else {
                self.holding = HoldState::Direct;
                self.flush(at);
            }
            return;
        }
        self.builder.leave_node(at);
    }

    /// Record a token and its decoded spelling when available.
    pub(super) fn token(
        &mut self,
        kind: Kind,
        from: Offset,
        to: Offset,
        decoded: Option<NameText<'_>>,
    ) {
        if self.holding == HoldState::Buffering {
            let range = decoded.map(|text| {
                let start_idx = TextIndex(self.held.text.0.len());
                self.held.text.0.push_str(<&str>::from(text));
                TextRange {
                    start: start_idx,
                    end: TextIndex(self.held.text.0.len()),
                }
            });
            self.held.ops.push(HeldOp::Token(kind, from, to, range));
            return;
        }
        let field = FieldCode::from(Field::None);
        self.builder
            .token(syntax_types::kind_bits(kind), field, from, to);
        if let Some(text) = decoded {
            self.view.record(self.decodings, from, to, text);
        }
    }

    /// Record one diagnostic against the original byte range.
    pub(super) fn diagnose(&mut self, message: NameText<'_>, from: Offset, to: Offset) {
        self.builder.diagnose(from, to, message);
        self.said = Count::from(usize::from(self.said).saturating_add(1));
    }
}
