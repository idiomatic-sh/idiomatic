//! The `filesystem_line` relation: every line of each inventoried file, with its 1-based line number, byte span, and UTF-8 text.

use crate::cells::types::{FileId, Integer};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;

/// `filesystem_line`, one item of the `relations` collection.
#[derive(Clone, Copy, Debug)]
pub struct FilesystemLine;

/// The declaration of `filesystem_line`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! filesystem_line {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FilesystemLine,
            row {
                /// One row of `filesystem_line`.
                FilesystemLineRow
            },
            column {
                /// The columns of `filesystem_line`.
                FilesystemLineColumn
            },
            expected {
                /// One row of `filesystem_line` as a fixture states it.
                FilesystemLineExpectedRow
            },
            class Engine,
            scope File,
            notes Unneeded,
            form Filled(Whole),
            size PerElement,
            keys [File, Line],
            columns {
                /// The file.
                file File: FileId => File;
                /// 1-based line number within the file.
                line Line: Integer => Number;
                /// Byte span of the line (excluding trailing line break).
                span Span: ByteSpan => Span;
                /// UTF-8 text of the line.
                text Text: Symbol => Symbol;
            }
        }
    };
}

filesystem_line!(row_types, @for FilesystemLine;);
