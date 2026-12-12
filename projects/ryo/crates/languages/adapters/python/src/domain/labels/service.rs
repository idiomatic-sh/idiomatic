//! The `labels` service: free functions named by verb over the roles of the children of a Python tree, the fields of `Python.asdl`:
//! the number the element table holds for each, its name, and the whole vocabulary.

use super::interface::Labels;
use strum::IntoEnumIterator as _;

use super::types::Field;

/// Maps each `Field` variant to its stable numeric code without `as` casts.
const fn field_index(field: Field) -> ryo_language::FieldCode {
    let raw: u16 = match field {
        Field::None => 0_u16,
        Field::Body => 1_u16,
        Field::Name => 2_u16,
        Field::Args => 3_u16,
        Field::DecoratorList => 4_u16,
        Field::Returns => 5_u16,
        Field::TypeParams => 6_u16,
        Field::Bases => 7_u16,
        Field::Keywords => 8_u16,
        Field::Value => 9_u16,
        Field::Targets => 10_u16,
        Field::Target => 11_u16,
        Field::Op => 12_u16,
        Field::Annotation => 13_u16,
        Field::Iter => 14_u16,
        Field::Orelse => 15_u16,
        Field::Test => 16_u16,
        Field::Items => 17_u16,
        Field::ContextExpr => 18_u16,
        Field::OptionalVars => 19_u16,
        Field::Subject => 20_u16,
        Field::Cases => 21_u16,
        Field::Pattern => 22_u16,
        Field::Guard => 23_u16,
        Field::Exc => 24_u16,
        Field::Cause => 25_u16,
        Field::Handlers => 26_u16,
        Field::Finalbody => 27_u16,
        Field::Msg => 28_u16,
        Field::Names => 29_u16,
        Field::Module => 30_u16,
        Field::Level => 31_u16,
        Field::Values => 32_u16,
        Field::Left => 33_u16,
        Field::Right => 34_u16,
        Field::Operand => 35_u16,
        Field::Keys => 36_u16,
        Field::Elt => 37_u16,
        Field::Generators => 38_u16,
        Field::Key => 39_u16,
        Field::Ifs => 40_u16,
        Field::IsAsync => 41_u16,
        Field::Ops => 42_u16,
        Field::Comparators => 43_u16,
        Field::Func => 44_u16,
        Field::Conversion => 45_u16,
        Field::FormatSpec => 46_u16,
        Field::Attr => 47_u16,
        Field::Slice => 48_u16,
        Field::Id => 49_u16,
        Field::Elts => 50_u16,
        Field::Lower => 51_u16,
        Field::Upper => 52_u16,
        Field::Step => 53_u16,
        Field::Patterns => 54_u16,
        Field::Rest => 55_u16,
        Field::Cls => 56_u16,
        Field::KwdAttrs => 57_u16,
        Field::KwdPatterns => 58_u16,
        Field::Type => 59_u16,
        Field::Posonlyargs => 60_u16,
        Field::Vararg => 61_u16,
        Field::Kwonlyargs => 62_u16,
        Field::KwDefaults => 63_u16,
        Field::Kwarg => 64_u16,
        Field::Defaults => 65_u16,
        Field::Arg => 66_u16,
        Field::Bound => 67_u16,
        Field::DefaultValue => 68_u16,
        Field::Asname => 69_u16,
    };
    ryo_language::field_code_from_le_bytes(raw.to_le_bytes())
}

/// The `labels` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LabelsService;

impl Labels for LabelsService {
    type Vocabulary<'i, I: ryo_language::Instruments + 'i> = super::types::OrderedFields<'i, I>;
    fn vocabulary<'i, I>(&self, instruments: &'i I) -> Self::Vocabulary<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::OrderedFields { instruments }
    }

    fn field_bits(&self, field: Field) -> ryo_language::FieldCode {
        field_index(field)
    }

    fn field_name(&self, field: Field) -> ryo_language::NameText<'static> {
        let text: &'static str = field.into();
        ryo_language::NameText::from(text)
    }

    fn fields(&self) -> impl Iterator<Item = Field> {
        Field::iter()
    }
}

impl<I: ryo_language::Instruments> super::interface::OrderedFieldNames
    for super::types::OrderedFields<'_, I>
{
    fn names(&self) -> ryo_language::FieldNames {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OrderedFields.names)
            )));
        let names = ryo_language::FieldNames(
            LabelsService
                .fields()
                .map(|field| LabelsService.field_name(field))
                .collect(),
        );
        self.instruments.leave(mark, &[]);
        names
    }
}
