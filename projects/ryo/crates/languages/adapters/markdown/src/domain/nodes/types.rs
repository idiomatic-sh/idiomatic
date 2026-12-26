//! Closed set of `CommonMark`, GFM, and YAML front matter AST production kinds.

/// Every structural production emitted in a Markdown syntax tree, serialized in kebab-case.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Node {
    /// Document root (`document`).
    Document,
    /// YAML metadata block (`--- ... ---`).
    FrontMatter,
    /// ATX or Setext heading (`heading`).
    Heading,
    /// Paragraph (`paragraph`).
    Paragraph,
    /// Block quote (`blockquote`).
    Blockquote,
    /// Ordered or unordered list (`list`).
    List,
    /// Single item inside a list (`list-item`).
    ListItem,
    /// Fenced code block (`fenced-code-block`).
    FencedCodeBlock,
    /// Indented code block (`indented-code-block`).
    IndentedCodeBlock,
    /// Raw HTML block (`html-block`).
    HtmlBlock,
    /// Thematic break / horizontal rule (`thematic-break`).
    ThematicBreak,
    /// GFM pipe table (`table`).
    Table,
    /// GFM table header row (`table-head`).
    TableHead,
    /// GFM table body row (`table-row`).
    TableRow,
    /// GFM table cell (`table-cell`).
    TableCell,
    /// `CommonMark` link reference definition (`[label]: dest`).
    LinkDefinition,
    /// GFM footnote definition (`[^label]: ...`).
    FootnoteDefinition,
    /// Emphasis (`*...*` or `_..._`).
    Emphasis,
    /// Strong emphasis (`**...**` or `__...__`).
    Strong,
    /// GFM strikethrough (`~~...~~`).
    Strikethrough,
    /// Link (`[text](dest)`, `[text][ref]`, `<autolink>`).
    Link,
    /// Image (`![alt](dest)`, `![alt][ref]`).
    Image,
    /// Inline code span (`` `...` ``).
    InlineCode,
    /// Inline raw HTML (`<tag>` or `<!-- ... -->`).
    InlineHtml,
    /// Inline text run (`text`).
    Text,
    /// Soft line break (`soft-break`).
    SoftBreak,
    /// Hard line break (`hard-break`).
    HardBreak,
    /// GFM footnote reference (`[^label]`).
    FootnoteReference,
    /// GFM task list checkbox marker (`[ ]` or `[x]`).
    TaskMarker,
}
