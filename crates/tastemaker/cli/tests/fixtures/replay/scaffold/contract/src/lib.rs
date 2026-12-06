//! The scaffold test's language boundary.

pub enum OptionalCapability {}
pub enum SemanticAnswers<'a> {
    Absent,
    Present(&'a str),
}
pub enum AbsenceCause {
    NotYetRead,
}
pub enum Support<T> {
    Absent(AbsenceCause),
    Present(T),
}
pub struct Reader<R, F>(std::marker::PhantomData<(R, F)>);
pub enum IndentRegion {}
pub fn native_semantic_syntax() {}
pub fn native_semantic_child() {}
pub fn source_locations() {}
pub fn absent<T>(cause: AbsenceCause) -> Support<T> {
    Support::Absent(cause)
}

pub trait Parse {
    type FileModel;
    fn capabilities(&self) -> &'static [OptionalCapability];
    fn readers(&self);
    fn semantics(&self) -> SemanticAnswers<'_>;
    fn indent_region(&self) -> Support<Reader<IndentRegion, Self::FileModel>>;
}
