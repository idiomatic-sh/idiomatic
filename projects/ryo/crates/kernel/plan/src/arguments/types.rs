//! Call arguments shared by the reader, parser and operator builder.
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::ColumnName;

/// Owned call argument name stored in a lowered argument bag.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ArgKey(pub String);

/// Borrowed call argument name looked up in an argument bag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ArgKeyRef<'a>(pub &'a str);

/// Borrowed operator spelling for refusal diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperatorSpelling<'a>(pub &'a str);

/// Whether an argument name is present in a [`GivenArgs`] bag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GivenArgPresence {
    /// Argument is present.
    Present,
    /// Argument is absent.
    Absent,
}
/// One lowered call argument before operator parsing.
#[derive(Debug)]
pub struct LoweredArg {
    /// Written argument name.
    pub name: ArgKey,
    /// Either a lowered relation step or a constant value.
    pub value: LoweredArgValue,
}

/// Payload of a lowered call argument.
#[derive(Debug)]
pub enum LoweredArgValue {
    /// A step input.
    Step(StepNumber),
    /// A constant value.
    Constant(PlanConstant),
}

/// Mutable operator argument bag shared with the selected readers and parsers.
///
/// Readers remove each consumed value from `arguments`. Preserve `operator` for
/// diagnostics and `written_inputs` for operators whose input order matters.
/// The builder rejects any arguments left over after constructing a call.
#[derive(Debug)]
pub struct GivenArgs<'a> {
    /// Operator name for refusal diagnostics.
    pub operator: OperatorSpelling<'a>,
    /// Remaining unconsumed arguments in written order.
    pub arguments: Vec<LoweredArg>,
    /// Relation input steps in written order.
    pub written_inputs: Vec<StepNumber>,
}

/// Ordered list of literal text arguments.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiteralTexts(pub Vec<LiteralText>);

impl core::ops::Deref for LiteralTexts {
    type Target = Vec<LiteralText>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for LiteralTexts {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<LiteralText>> for LiteralTexts {
    fn from(value: Vec<LiteralText>) -> Self {
        Self(value)
    }
}

impl From<LiteralTexts> for Vec<LiteralText> {
    fn from(value: LiteralTexts) -> Self {
        value.0
    }
}

impl AsRef<[LiteralText]> for LiteralTexts {
    fn as_ref(&self) -> &[LiteralText] {
        &self.0
    }
}

impl PartialEq<Vec<LiteralText>> for LiteralTexts {
    fn eq(&self, other: &Vec<LiteralText>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[LiteralText; N]> for LiteralTexts {
    fn eq(&self, other: &[LiteralText; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for LiteralTexts {
    type Item = LiteralText;
    type IntoIter = std::vec::IntoIter<LiteralText>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a LiteralTexts {
    type Item = &'a LiteralText;
    type IntoIter = std::slice::Iter<'a, LiteralText>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut LiteralTexts {
    type Item = &'a mut LiteralText;
    type IntoIter = std::slice::IterMut<'a, LiteralText>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<LiteralText> for LiteralTexts {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = LiteralText>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<LiteralText> for LiteralTexts {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = LiteralText>,
    {
        self.0.extend(iter);
    }
}

/// Ordered list of column names.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnNames(pub Vec<ColumnName>);

impl core::ops::Deref for ColumnNames {
    type Target = Vec<ColumnName>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ColumnNames {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<ColumnName>> for ColumnNames {
    fn from(value: Vec<ColumnName>) -> Self {
        Self(value)
    }
}

impl From<ColumnNames> for Vec<ColumnName> {
    fn from(value: ColumnNames) -> Self {
        value.0
    }
}

impl AsRef<[ColumnName]> for ColumnNames {
    fn as_ref(&self) -> &[ColumnName] {
        &self.0
    }
}

impl PartialEq<Vec<ColumnName>> for ColumnNames {
    fn eq(&self, other: &Vec<ColumnName>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[ColumnName; N]> for ColumnNames {
    fn eq(&self, other: &[ColumnName; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for ColumnNames {
    type Item = ColumnName;
    type IntoIter = std::vec::IntoIter<ColumnName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ColumnNames {
    type Item = &'a ColumnName;
    type IntoIter = std::slice::Iter<'a, ColumnName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut ColumnNames {
    type Item = &'a mut ColumnName;
    type IntoIter = std::slice::IterMut<'a, ColumnName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<ColumnName> for ColumnNames {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = ColumnName>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<ColumnName> for ColumnNames {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = ColumnName>,
    {
        self.0.extend(iter);
    }
}

/// Ordered lowered call arguments submitted to an operator builder.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct LoweredArgs(pub Vec<LoweredArg>);

impl core::ops::Deref for LoweredArgs {
    type Target = Vec<LoweredArg>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for LoweredArgs {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<LoweredArg>> for LoweredArgs {
    fn from(value: Vec<LoweredArg>) -> Self {
        Self(value)
    }
}

impl From<LoweredArgs> for Vec<LoweredArg> {
    fn from(value: LoweredArgs) -> Self {
        value.0
    }
}

impl AsRef<[LoweredArg]> for LoweredArgs {
    fn as_ref(&self) -> &[LoweredArg] {
        &self.0
    }
}

impl IntoIterator for LoweredArgs {
    type Item = LoweredArg;
    type IntoIter = std::vec::IntoIter<LoweredArg>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a LoweredArgs {
    type Item = &'a LoweredArg;
    type IntoIter = std::slice::Iter<'a, LoweredArg>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut LoweredArgs {
    type Item = &'a mut LoweredArg;
    type IntoIter = std::slice::IterMut<'a, LoweredArg>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<LoweredArg> for LoweredArgs {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = LoweredArg>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<LoweredArg> for LoweredArgs {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = LoweredArg>,
    {
        self.0.extend(iter);
    }
}
