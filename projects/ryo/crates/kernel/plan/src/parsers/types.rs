//! Plain data types for structured operator argument parsers.
use ryo_operators::operands::types::ConstantRow;
use ryo_operators::operands::types::ExtendedValue;
use ryo_operators::operands::types::OrderComparison;
use ryo_operators::operands::types::OutputColumn;

/// Ordered output column mappings decoded from a join `output` argument.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutputColumns(pub Vec<OutputColumn>);

impl core::ops::Deref for OutputColumns {
    type Target = Vec<OutputColumn>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for OutputColumns {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<OutputColumn>> for OutputColumns {
    fn from(value: Vec<OutputColumn>) -> Self {
        Self(value)
    }
}

impl From<OutputColumns> for Vec<OutputColumn> {
    fn from(value: OutputColumns) -> Self {
        value.0
    }
}

impl AsRef<[OutputColumn]> for OutputColumns {
    fn as_ref(&self) -> &[OutputColumn] {
        &self.0
    }
}

impl PartialEq<Vec<OutputColumn>> for OutputColumns {
    fn eq(&self, other: &Vec<OutputColumn>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[OutputColumn; N]> for OutputColumns {
    fn eq(&self, other: &[OutputColumn; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for OutputColumns {
    type Item = OutputColumn;
    type IntoIter = std::vec::IntoIter<OutputColumn>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a OutputColumns {
    type Item = &'a OutputColumn;
    type IntoIter = std::slice::Iter<'a, OutputColumn>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut OutputColumns {
    type Item = &'a mut OutputColumn;
    type IntoIter = std::slice::IterMut<'a, OutputColumn>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<OutputColumn> for OutputColumns {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = OutputColumn>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<OutputColumn> for OutputColumns {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = OutputColumn>,
    {
        self.0.extend(iter);
    }
}

/// Ordered column extensions decoded from an `extend` `values` map.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtendedValues(pub Vec<ExtendedValue>);

impl core::ops::Deref for ExtendedValues {
    type Target = Vec<ExtendedValue>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ExtendedValues {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<ExtendedValue>> for ExtendedValues {
    fn from(value: Vec<ExtendedValue>) -> Self {
        Self(value)
    }
}

impl From<ExtendedValues> for Vec<ExtendedValue> {
    fn from(value: ExtendedValues) -> Self {
        value.0
    }
}

impl AsRef<[ExtendedValue]> for ExtendedValues {
    fn as_ref(&self) -> &[ExtendedValue] {
        &self.0
    }
}

impl PartialEq<Vec<ExtendedValue>> for ExtendedValues {
    fn eq(&self, other: &Vec<ExtendedValue>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[ExtendedValue; N]> for ExtendedValues {
    fn eq(&self, other: &[ExtendedValue; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for ExtendedValues {
    type Item = ExtendedValue;
    type IntoIter = std::vec::IntoIter<ExtendedValue>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ExtendedValues {
    type Item = &'a ExtendedValue;
    type IntoIter = std::slice::Iter<'a, ExtendedValue>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut ExtendedValues {
    type Item = &'a mut ExtendedValue;
    type IntoIter = std::slice::IterMut<'a, ExtendedValue>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<ExtendedValue> for ExtendedValues {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = ExtendedValue>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<ExtendedValue> for ExtendedValues {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = ExtendedValue>,
    {
        self.0.extend(iter);
    }
}

/// Ordered constant rows decoded from a `rows` `from` argument.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConstantRows(pub Vec<ConstantRow>);

impl core::ops::Deref for ConstantRows {
    type Target = Vec<ConstantRow>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ConstantRows {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<ConstantRow>> for ConstantRows {
    fn from(value: Vec<ConstantRow>) -> Self {
        Self(value)
    }
}

impl From<ConstantRows> for Vec<ConstantRow> {
    fn from(value: ConstantRows) -> Self {
        value.0
    }
}

impl AsRef<[ConstantRow]> for ConstantRows {
    fn as_ref(&self) -> &[ConstantRow] {
        &self.0
    }
}

impl PartialEq<Vec<ConstantRow>> for ConstantRows {
    fn eq(&self, other: &Vec<ConstantRow>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[ConstantRow; N]> for ConstantRows {
    fn eq(&self, other: &[ConstantRow; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for ConstantRows {
    type Item = ConstantRow;
    type IntoIter = std::vec::IntoIter<ConstantRow>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ConstantRows {
    type Item = &'a ConstantRow;
    type IntoIter = std::slice::Iter<'a, ConstantRow>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut ConstantRows {
    type Item = &'a mut ConstantRow;
    type IntoIter = std::slice::IterMut<'a, ConstantRow>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<ConstantRow> for ConstantRows {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = ConstantRow>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<ConstantRow> for ConstantRows {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = ConstantRow>,
    {
        self.0.extend(iter);
    }
}

/// Ordered sort comparisons decoded from an `order` `by` argument.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrderComparisons(pub Vec<OrderComparison>);

impl core::ops::Deref for OrderComparisons {
    type Target = Vec<OrderComparison>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for OrderComparisons {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<OrderComparison>> for OrderComparisons {
    fn from(value: Vec<OrderComparison>) -> Self {
        Self(value)
    }
}

impl From<OrderComparisons> for Vec<OrderComparison> {
    fn from(value: OrderComparisons) -> Self {
        value.0
    }
}

impl AsRef<[OrderComparison]> for OrderComparisons {
    fn as_ref(&self) -> &[OrderComparison] {
        &self.0
    }
}

impl PartialEq<Vec<OrderComparison>> for OrderComparisons {
    fn eq(&self, other: &Vec<OrderComparison>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[OrderComparison; N]> for OrderComparisons {
    fn eq(&self, other: &[OrderComparison; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for OrderComparisons {
    type Item = OrderComparison;
    type IntoIter = std::vec::IntoIter<OrderComparison>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a OrderComparisons {
    type Item = &'a OrderComparison;
    type IntoIter = std::slice::Iter<'a, OrderComparison>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut OrderComparisons {
    type Item = &'a mut OrderComparison;
    type IntoIter = std::slice::IterMut<'a, OrderComparison>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<OrderComparison> for OrderComparisons {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = OrderComparison>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<OrderComparison> for OrderComparisons {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = OrderComparison>,
    {
        self.0.extend(iter);
    }
}
