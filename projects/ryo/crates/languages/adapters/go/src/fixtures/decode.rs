// Shared by unit tests and the independent integration runner.
use ryo_language::{
    ByteSlice, CellKind, CellWord, Cells as _, CellsService, Dictionary, FileColumns, FileId, Flag,
    Integer, Offset, Position, Symbol, SymbolTable as _, SymbolTableService, SymbolText, Symbols,
    Terms as _, TermsService, TextId, UnknownName, Value,
};

/// One-based line and column coordinate matching build-139 `Want` debug formatting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Point {
    /// One-based line number.
    pub(crate) line: u32,
    /// One-based column number.
    pub(crate) column: u32,
}

/// Decoded cell value for exact fixture and frozen-route comparisons.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Cell {
    /// Absent source location.
    Unlocated,
    /// Node position (or canonical hashed node id in frozen route digests).
    Node(u32),
    /// Interned symbol text.
    Name(String),
    /// Declared unknown reason name.
    Unknown(String),
    /// File path.
    File(String),
    /// Source span `(start, end)`.
    Span(Point, Point),
    /// Signed integer.
    Number(Integer),
    /// Boolean flag.
    Flag(bool),
}

/// Converts a byte offset in `bytes` to one-based `(line, column)`.
#[must_use = "converts a byte offset into a one-based line/column Point"]
pub(crate) fn offset_to_point(bytes: &[u8], offset: Offset) -> Point {
    let target = usize::try_from(u32::from(offset))
        .unwrap_or(bytes.len())
        .min(bytes.len());
    let mut line = 1_u32;
    let mut line_start = 0_usize;
    let mut idx = 0_usize;
    while idx < target {
        if bytes.get(idx) == Some(&b'\n') {
            line = line.saturating_add(1);
            line_start = idx + 1;
        }
        idx += 1;
    }
    let column =
        u32::try_from(target.saturating_sub(line_start).saturating_add(1)).unwrap_or(u32::MAX);
    Point { line, column }
}

/// Borrowed decoding context for `decode_word`.
struct DecodeContext<'a> {
    /// Optional symbol arena for `Project` rows.
    symbols: Option<&'a Symbols>,
    /// Optional frozen dictionary for `FactSource::fill` columns.
    lookup: Option<&'a Dictionary>,
    /// Source bytes for span calculation and symbol lookup.
    bytes: &'a [u8],
    /// Multi-file paths table for project reads.
    files: &'a [&'a str],
    /// Single-file display path when `files` is empty.
    shown: &'a str,
    /// Declared unknown reasons for symbol decoding.
    unknowns: &'a [UnknownName],
}

/// Decodes a `Symbol` cell using declared terms, unknown reasons, dictionary, or symbol arena.
fn decode_symbol(symbol: Symbol, context: &DecodeContext<'_>) -> Cell {
    if symbol == Symbol::NO_SYMBOL {
        return Cell::Name(String::new());
    }
    if let Some(term) = TermsService
        .declared_terms()
        .find(|each| each.symbol == symbol)
    {
        return Cell::Name(<&str>::from(term.text).to_owned());
    }
    for unknown in context.unknowns {
        if TermsService.unknown_symbol(unknown.reason) == symbol {
            return Cell::Unknown(<&str>::from(unknown.text).to_owned());
        }
    }
    if let Some(table) = context.lookup {
        let raw = <&[u8]>::from(ryo_language::TextBytes::from(
            &table[TextId::from(u32::from(symbol))],
        ));
        let text = String::from_utf8_lossy(raw).into_owned();
        Cell::Name(text)
    } else if let Some(table) = context.symbols {
        match SymbolTableService.text_of(table, ByteSlice::from(context.bytes), symbol) {
            SymbolText::Text(text) => Cell::Name(<&str>::from(text).to_owned()),
            SymbolText::NoBytes | SymbolText::NotUtf8 => Cell::Name(String::new()),
        }
    } else {
        Cell::Name(String::new())
    }
}

/// Decodes one `CellWord` of `kind` under `context`.
fn decode_word(kind: CellKind, word: CellWord, context: &DecodeContext<'_>) -> Cell {
    match CellsService.decode(kind, word) {
        Value::Node(node_id) => Cell::Node(u32::from(CellsService.node_position(node_id))),
        Value::Symbol(symbol) => decode_symbol(symbol, context),
        Value::Name(_) => Cell::Name(String::new()),
        Value::File(file_id) => {
            if file_id == FileId::NO_FILE {
                Cell::File(String::new())
            } else if context.files.is_empty() {
                Cell::File(context.shown.to_owned())
            } else {
                let idx = usize::try_from(u32::from(file_id)).unwrap_or(usize::MAX);
                Cell::File(
                    context
                        .files
                        .get(idx)
                        .copied()
                        .unwrap_or_default()
                        .to_owned(),
                )
            }
        }
        Value::Span(span_val) => {
            if span_val == ryo_language::ByteSpan::NO_SPAN {
                Cell::Unlocated
            } else {
                Cell::Span(
                    offset_to_point(context.bytes, span_val.start),
                    offset_to_point(context.bytes, span_val.end),
                )
            }
        }
        Value::Number(number_val) => Cell::Number(number_val),
        Value::Flag(flag_val) => Cell::Flag(flag_val == Flag::Raised),
    }
}

/// Decodes a columnar `ColumnSink` into sorted rows of `Cell`.
#[must_use = "decodes columnar cell words into sorted cell rows"]
pub(crate) fn decode_columns(
    columns: &[impl AsRef<[CellWord]>],
    kinds: &[CellKind],
    lookup: &Dictionary,
    text: &[u8],
    shown: &str,
    unknowns: &[UnknownName],
) -> Vec<Vec<Cell>> {
    let context = DecodeContext {
        symbols: None,
        lookup: Some(lookup),
        bytes: text,
        files: &[],
        shown,
        unknowns,
    };
    let row_count = columns.first().map_or(0, |column| column.as_ref().len());
    let mut rows = Vec::with_capacity(row_count);
    for row_idx in 0..row_count {
        let mut row = Vec::with_capacity(kinds.len());
        for (col_idx, kind) in kinds.iter().enumerate() {
            if let Some(word) = columns
                .get(col_idx)
                .and_then(|col| col.as_ref().get(row_idx))
            {
                row.push(decode_word(*kind, *word, &context));
            }
        }
        rows.push(row);
    }
    rows.sort();
    rows
}

/// Maps every `FileColumns` position to its DFS pre-order index (matching `expected.rs` node numbering).
pub(crate) fn dfs_order_map(tree: &FileColumns) -> Vec<u32> {
    let total = usize::from(ryo_language::FileSummary::from(tree).elements);
    let mut map = vec![0_u32; total];
    let mut next = 0_u32;
    let mut visited = vec![false; total];
    let mut stack: Vec<Position> = Vec::new();
    if total > 0 {
        stack.push(Position::from(0_u32));
    }
    while let Some(pos) = stack.pop() {
        let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
        if idx >= total || visited.get(idx).copied().unwrap_or(true) {
            continue;
        }
        if let Some(slot) = visited.get_mut(idx) {
            *slot = true;
        }
        if let Some(slot) = map.get_mut(idx) {
            *slot = next;
        }
        next = next.saturating_add(1);
        for &child in ryo_language::Element::from((tree, pos))
            .children
            .iter()
            .rev()
        {
            stack.push(child);
        }
    }
    for raw in 0..total {
        if visited.get(raw).copied().unwrap_or(true) {
            continue;
        }
        let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
        let parent = ryo_language::Element::from((tree, pos)).parent;
        let parent_idx = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
        if parent == pos || visited.get(parent_idx).copied().unwrap_or(false) {
            stack.push(pos);
            while let Some(cur) = stack.pop() {
                let idx = usize::try_from(u32::from(cur)).unwrap_or(usize::MAX);
                if idx >= total || visited.get(idx).copied().unwrap_or(true) {
                    continue;
                }
                if let Some(slot) = visited.get_mut(idx) {
                    *slot = true;
                }
                if let Some(slot) = map.get_mut(idx) {
                    *slot = next;
                }
                next = next.saturating_add(1);
                for &child in ryo_language::Element::from((tree, cur))
                    .children
                    .iter()
                    .rev()
                {
                    stack.push(child);
                }
            }
        }
    }
    map
}

/// Remaps `Cell::Node(pos)` cells in `rows` through `dfs_map` and sorts the resulting rows.
pub(crate) fn remap_nodes(rows: Vec<Vec<Cell>>, dfs_map: &[u32]) -> Vec<Vec<Cell>> {
    let mut out: Vec<Vec<Cell>> = rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| match cell {
                    Cell::Node(pos) => {
                        if pos & 0x8000_0000 != 0 {
                            Cell::Node(pos)
                        } else {
                            let idx = usize::try_from(pos).unwrap_or(usize::MAX);
                            assert!(
                                idx < dfs_map.len(),
                                "unmapped node position {pos} (tree has {} elements)",
                                dfs_map.len()
                            );
                            let mapped = dfs_map.get(idx).copied().unwrap_or(pos);
                            Cell::Node(mapped)
                        }
                    }
                    Cell::Unlocated
                    | Cell::Name(_)
                    | Cell::Unknown(_)
                    | Cell::File(_)
                    | Cell::Span(_, _)
                    | Cell::Number(_)
                    | Cell::Flag(_) => cell,
                })
                .collect()
        })
        .collect();
    out.sort();
    out
}
