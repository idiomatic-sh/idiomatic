//! Transfer tables from one source file into the worker's destination number space.

use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, PackTables, PackedColumn, RowNumber,
    StoredRead as _, TableColumns as _, TableError,
};

/// The packing capability and numbering for this source and destination.
pub(crate) struct WorkerTransfer<'a, S, N> {
    store: &'a mut S,
    numbers: &'a mut N,
}

impl<'a, S: PackTables, N: CarryNumbers> WorkerTransfer<'a, S, N> {
    /// Bind the worker resources once for the tables produced by this source.
    pub(crate) fn new(store: &'a mut S, numbers: &'a mut N) -> Self {
        Self { store, numbers }
    }

    /// Publish each packed block before requesting another table from this source.
    ///
    /// # Errors
    ///
    /// Returns the first packing error. Earlier blocks remain published.
    pub(crate) fn carry<'t, B>(
        &mut self,
        home: CellWord,
        blocks: impl IntoIterator<Item = (B, &'t S::Table, &'t [ColumnNumber])>,
        mut publish: impl FnMut(B, S::Packed),
    ) -> Result<(), TableError>
    where
        S::Table: 't,
    {
        for (block, table, retained) in blocks {
            publish(block, self.pack(table, home, retained)?);
        }
        Ok(())
    }

    /// Translate only retained identifiers, then give the columns to their representation owner.
    pub(crate) fn pack(
        &mut self,
        table: &S::Table,
        home: CellWord,
        retained: &[ColumnNumber],
    ) -> Result<S::Packed, TableError> {
        let origin = self.numbers.file(home)?;
        let reader = self.store.columns(table);
        let width = usize::from(reader.width());
        let rows = usize::from(reader.rows());
        let absent = CellWord::from(u64::MAX);
        if rows == 0 {
            let columns = std::iter::repeat_n(absent, width).map(PackedColumn::Constant);
            return self.store.pack(table, 0.into(), columns);
        }
        let mut columns = Vec::with_capacity(width);
        columns.resize_with(width, || PackedColumn::Constant(absent));
        for &requested in retained {
            if let Ok(index) = usize::try_from(u32::from(requested))
                && let Some(slot) = columns.get_mut(index)
            {
                *slot = PackedColumn::Original;
            }
        }
        for (ordinal, slot) in (0..=u32::MAX).zip(&mut columns) {
            if !matches!(slot, PackedColumn::Original) {
                continue;
            }
            let column = ColumnNumber::from(ordinal);
            let kind = reader.kind(column);
            if matches!(kind, CellKind::Span | CellKind::Number | CellKind::Flag) {
                continue;
            }
            let last = u32::try_from(rows - 1).map_err(|_| TableError::TooManyRows)?;
            let cursor = reader.column(column);
            let ordinals = (0..=last).map(RowNumber::from);
            if kind == CellKind::File && ordinals.clone().all(|row| cursor.at(row) == home) {
                *slot = PackedColumn::Constant(origin);
                continue;
            }
            let mut translated = Vec::with_capacity(rows);
            for row in ordinals {
                let word = cursor.at(row);
                let mapped = match kind {
                    _ if word == absent => word,
                    CellKind::File if word == home => origin,
                    CellKind::File => self.numbers.file(word)?,
                    CellKind::Symbol => self.numbers.word(word)?,
                    CellKind::Node => {
                        let node = u32::try_from(u64::from(word))
                            .map_err(|_| TableError::UnboundNode { node: word })?;
                        CellWord::from((u64::from(origin) << 32) | u64::from(node))
                    }
                    CellKind::Span | CellKind::Number | CellKind::Flag => word,
                };
                translated.push(mapped);
            }
            *slot = PackedColumn::Translated(translated);
        }
        self.store.pack(table, origin, columns)
    }
}

/// The worker's numbering for one source in the current destination.
pub(crate) trait CarryNumbers {
    /// Resolve the source path in the transfer world, reusing its id or assigning one on first use.
    ///
    /// # Errors
    ///
    /// Returns a handoff error when the source file cannot be resolved.
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError>;
    /// Resolve the source spelling or reserved absent id in the destination; propagate either word refusal.
    ///
    /// # Errors
    ///
    /// Returns a handoff error when the source word cannot be resolved.
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError>;
}
