//! The `fields` service: implements `Fields` for TypeScript-ESTree property roles.

use super::interface::Fields;
use super::types::Field;
use ryo_language::{FieldCode, Instruments, NameText, field_code_from_le_bytes};
use strum::IntoEnumIterator as _;

/// Generates an exhaustive `Field -> FieldCode` mapping using typed `u16` literals.
macro_rules! field_codes {
    ($value:expr; $($variant:ident => $code:expr,)*) => {
        match $value {
            $(Field::$variant => field_code_from_le_bytes(u16::to_le_bytes($code)),)*
        }
    };
}

/// Stateless service implementing `Fields`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FieldsService;

/// Const conversion of `field` to its numeric `FieldCode` without `as` casts.
#[must_use = "returns the numeric field code for this grammar role"]
const fn field_bits_const(field: Field) -> FieldCode {
    field_codes!(field;
        None => 0_u16,
        Alternate => 1_u16,
        Argument => 2_u16,
        Arguments => 3_u16,
        Attributes => 4_u16,
        Block => 5_u16,
        Body => 6_u16,
        Callee => 7_u16,
        Cases => 8_u16,
        CheckType => 9_u16,
        Children => 10_u16,
        ClosingElement => 11_u16,
        ClosingFragment => 12_u16,
        Consequent => 13_u16,
        Constraint => 14_u16,
        Declaration => 15_u16,
        Declarations => 16_u16,
        Decorators => 17_u16,
        Default => 18_u16,
        Discriminant => 19_u16,
        ElementType => 20_u16,
        ElementTypes => 21_u16,
        Elements => 22_u16,
        Exported => 23_u16,
        ExprName => 24_u16,
        Expression => 25_u16,
        Expressions => 26_u16,
        Extends => 27_u16,
        ExtendsType => 28_u16,
        FalseType => 29_u16,
        Finalizer => 30_u16,
        Handler => 31_u16,
        Id => 32_u16,
        Implements => 33_u16,
        Imported => 34_u16,
        IndexType => 35_u16,
        Init => 36_u16,
        Initializer => 37_u16,
        Key => 38_u16,
        Label => 39_u16,
        Left => 40_u16,
        Literal => 41_u16,
        Local => 42_u16,
        Members => 43_u16,
        Meta => 44_u16,
        ModuleReference => 45_u16,
        Name => 46_u16,
        NameType => 47_u16,
        Namespace => 48_u16,
        Object => 49_u16,
        ObjectType => 50_u16,
        OpeningElement => 51_u16,
        OpeningFragment => 52_u16,
        Operator => 53_u16,
        Options => 54_u16,
        Param => 55_u16,
        Parameter => 56_u16,
        ParameterName => 57_u16,
        Parameters => 58_u16,
        Params => 59_u16,
        Properties => 60_u16,
        Property => 61_u16,
        Qualifier => 62_u16,
        Quasi => 63_u16,
        Quasis => 64_u16,
        ReturnType => 65_u16,
        Right => 66_u16,
        Source => 67_u16,
        Specifiers => 68_u16,
        SuperClass => 69_u16,
        SuperTypeArguments => 70_u16,
        Tag => 71_u16,
        Test => 72_u16,
        TrueType => 73_u16,
        TypeAnnotation => 74_u16,
        TypeArguments => 75_u16,
        TypeName => 76_u16,
        TypeParameter => 77_u16,
        TypeParameters => 78_u16,
        Types => 79_u16,
        Update => 80_u16,
        Value => 81_u16,
    )
}

impl Fields for FieldsService {
    fn field_bits(&self, field: Field) -> FieldCode {
        field_bits_const(field)
    }

    fn field_name(&self, field: Field) -> NameText<'static> {
        NameText::from(<&'static str>::from(field))
    }

    fn fields(&self) -> impl Iterator<Item = Field> {
        Field::iter()
    }
}

/// Worker-bound vocabulary, in the same order as the selected grammar.
#[derive(Debug)]
pub(super) struct OrderedFields<I, F> {
    /// The worker's recorder.
    instruments: I,
    /// Supplies the grammar's fields and spellings.
    fields: F,
}

impl<I, F> OrderedFields<I, F>
where
    I: Instruments,
    F: Fields,
{
    /// Store the selected dependencies for this worker.
    pub(super) const fn new(instruments: I, fields: F) -> Self {
        Self {
            instruments,
            fields,
        }
    }
}

impl<I, F> super::interface::OrderedFieldNames for OrderedFields<I, F>
where
    I: Instruments,
    F: Fields,
{
    fn names(&self) -> ryo_language::FieldNames {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OrderedFields.names)
            )));
        let names = ryo_language::FieldNames(
            self.fields
                .fields()
                .map(|field| self.fields.field_name(field))
                .collect(),
        );
        self.instruments.leave(start, &[]);
        names
    }
}
