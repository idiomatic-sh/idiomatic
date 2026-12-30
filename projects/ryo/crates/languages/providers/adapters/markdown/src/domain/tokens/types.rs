//! Closed set of `CommonMark` and GFM lexical token kinds.

/// Every lexical token emitted by the Markdown syntax tree adapter.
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
pub(crate) enum Token {
    /// Opening ATX heading hashes (`#`..`######`).
    AtxOpen,
    /// Closing ATX heading hashes on a closed ATX heading.
    AtxClose,
    /// Setext heading underline (`===` or `---`).
    SetextUnderline,
    /// Opening or closing fenced code delimiter (`` ``` `` or `~~~`).
    CodeFence,
    /// Fenced code block info string / language tag.
    InfoString,
    /// Single body line inside a fenced or indented code block.
    CodeLine,
    /// Single line inside an HTML block.
    HtmlLine,
    /// Single line inside a YAML front matter block.
    FrontMatterLine,
    /// Block quote marker (`>`).
    BlockquoteMarker,
    /// Unordered list item marker (`-`, `*`, or `+`).
    BulletMarker,
    /// Ordered list item marker (`1.`, `2)`, etc.).
    OrderedMarker,
    /// Emphasis delimiter (`*` or `_`).
    EmphasisDelim,
    /// Strong emphasis delimiter (`**` or `__`).
    StrongDelim,
    /// Inline code backtick delimiter.
    CodeDelim,
    /// Raw inline code span (`` `...` ``).
    InlineCodeSpan,
    /// Raw inline HTML span (`<tag>`, `<!-- ... -->`).
    InlineHtmlSpan,
    /// Raw inline text span.
    TextSpan,
    /// Trimmed thematic break line span (`---`, `***`, `___`).
    ThematicBreakSpan,
    /// Raw source line of a table header or body row.
    TableRowSpan,
    /// Raw delimiter row (`| --- | --- |`) of a GFM table.
    TableDelimiterRow,
    /// Link or image destination URL token.
    LinkDest,
    /// Raw bracketed label/text span `[...]` of a link or image.
    LinkLabel,
    /// Inline link form (`[text](dest)`).
    InlineLink,
    /// Full reference link form (`[text][label]`).
    ReferenceLink,
    /// Collapsed reference link form (`[text][]`).
    CollapsedLink,
    /// Shortcut reference link form (`[text]`).
    ShortcutLink,
    /// URI autolink form (`<https://...>`).
    Autolink,
    /// Email autolink form (`<user@example.com>`).
    EmailAutolink,
    /// Blank (whitespace-only) line outside verbatim code/HTML/front-matter blocks.
    BlankLine,
    /// Malformed or fallback lexical token kind.
    ErrorLex,
}
