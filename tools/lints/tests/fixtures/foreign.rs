pub struct Count(pub u32);
pub struct Name(pub String);
pub enum Failure {
    Invalid,
}
pub type Amount = Count;
pub type Raw = u32;
pub type Text = String;
pub type Values = Vec<Count>;
pub struct Primitive;
pub trait Carrier {
    type Value;
}
impl Carrier for Primitive {
    type Value = u32;
}
pub trait ForeignNominal {
    type Start;
}
impl ForeignNominal for Count {
    type Start = usize;
}
pub trait ForeignMixed {}
impl ForeignMixed for Count {}
impl ForeignMixed for u32 {}
