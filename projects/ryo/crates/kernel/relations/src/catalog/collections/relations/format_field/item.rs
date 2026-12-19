//! One conversion and its argument consumption in a parsed format string.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::FormatField;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = FormatField;
}

/// The declaration of `format-field`.
#[macro_export]
#[doc(hidden)]
macro_rules! format_field {
    (@marker) => {
        /// `format-field`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct FormatField;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FormatField,
            row { /// One conversion field in a parsed format string.
                FormatFieldRow },
            column { /// The columns of `format-field`.
                FormatFieldColumn },
            expected { /// One expected row of `format-field`.
                FormatFieldExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// The original format-string occurrence, joining this row to `format-parse`.
                id Id: NodeId => Node;
                /// Conversion order in the decoded format string, starting from zero.
                ordinal Ordinal: Integer => Number;
                /// `positional` or `mapping`.
                argument_kind ArgumentKind: Symbol => Symbol;
                /// Decoded mapping key, or empty when argument-kind is positional.
                mapping_key MappingKey: Symbol => Symbol;
                /// The conversion character.
                conversion Conversion: Symbol => Symbol;
                /// `none`, `fixed` or `star`.
                width_mode WidthMode: Symbol => Symbol;
                /// `none`, `dot`, `fixed` or `star`.
                precision_mode PrecisionMode: Symbol => Symbol;
                /// The source file containing the literal occurrence.
                file File: FileId => File;
                /// The whole literal occurrence's original source interval.
                span Span: ByteSpan => Span;
            }
        }
    };
}
