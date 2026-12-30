//! Explicit boundary conversions for typed query-builder newtypes and anchor shapes.

use super::types::{
    ColumnName, DirectiveArg, ElementAnchor, FileAnchor, GlobPattern, KindName, LineAnchor,
    LineNumber, LiteralText, NodeAnchor, OperatorName, QueryCaptureName, QueryFieldName, QueryInt,
    QueryRegex, QueryRelationName, QueryRepeatCount, Shape, TokenAnchor,
};

/// Owned UTF-8 text atom carried by query-builder boundary newtypes.
type QueryTextAtom = Box<str>;

impl From<&str> for KindName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for KindName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<QueryTextAtom> for KindName {
    fn from(value: QueryTextAtom) -> Self {
        Self(value)
    }
}

impl From<&Self> for KindName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl AsRef<str> for KindName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for QueryFieldName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for QueryFieldName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<QueryTextAtom> for QueryFieldName {
    fn from(value: QueryTextAtom) -> Self {
        Self(value)
    }
}

impl From<&Self> for QueryFieldName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl AsRef<str> for QueryFieldName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for OperatorName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for OperatorName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<QueryTextAtom> for OperatorName {
    fn from(value: QueryTextAtom) -> Self {
        Self(value)
    }
}

impl From<&Self> for OperatorName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl AsRef<str> for OperatorName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for LiteralText {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for LiteralText {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<QueryTextAtom> for LiteralText {
    fn from(value: QueryTextAtom) -> Self {
        Self(value)
    }
}

impl From<&Self> for LiteralText {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl AsRef<str> for LiteralText {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for QueryRegex {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for QueryRegex {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<QueryTextAtom> for QueryRegex {
    fn from(value: QueryTextAtom) -> Self {
        Self(value)
    }
}

impl From<&Self> for QueryRegex {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl AsRef<str> for QueryRegex {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for GlobPattern {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for GlobPattern {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<QueryTextAtom> for GlobPattern {
    fn from(value: QueryTextAtom) -> Self {
        Self(value)
    }
}

impl From<&Self> for GlobPattern {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl AsRef<str> for GlobPattern {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for QueryCaptureName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for QueryCaptureName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<QueryTextAtom> for QueryCaptureName {
    fn from(value: QueryTextAtom) -> Self {
        Self(value)
    }
}

impl From<&Self> for QueryCaptureName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl AsRef<str> for QueryCaptureName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for QueryRelationName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for QueryRelationName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<QueryTextAtom> for QueryRelationName {
    fn from(value: QueryTextAtom) -> Self {
        Self(value)
    }
}

impl From<&Self> for QueryRelationName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl AsRef<str> for QueryRelationName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for ColumnName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for ColumnName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<QueryTextAtom> for ColumnName {
    fn from(value: QueryTextAtom) -> Self {
        Self(value)
    }
}

impl From<&Self> for ColumnName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl AsRef<str> for ColumnName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for DirectiveArg {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for DirectiveArg {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<QueryTextAtom> for DirectiveArg {
    fn from(value: QueryTextAtom) -> Self {
        Self(value)
    }
}

impl From<&Self> for DirectiveArg {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}

impl AsRef<str> for DirectiveArg {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<usize> for LineNumber {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<LineNumber> for usize {
    fn from(value: LineNumber) -> Self {
        value.0
    }
}

impl From<usize> for QueryRepeatCount {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<QueryRepeatCount> for usize {
    fn from(value: QueryRepeatCount) -> Self {
        value.0
    }
}

impl From<i64> for QueryInt {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<QueryInt> for i64 {
    fn from(value: QueryInt) -> Self {
        value.0
    }
}

impl From<NodeAnchor> for Shape {
    fn from(anchor: NodeAnchor) -> Self {
        Self::Node(Box::new(anchor))
    }
}

impl From<ElementAnchor> for Shape {
    fn from(anchor: ElementAnchor) -> Self {
        Self::Element(Box::new(anchor))
    }
}

impl From<TokenAnchor> for Shape {
    fn from(anchor: TokenAnchor) -> Self {
        Self::Token(Box::new(anchor))
    }
}

impl From<LineAnchor> for Shape {
    fn from(anchor: LineAnchor) -> Self {
        Self::Line(Box::new(anchor))
    }
}

impl From<FileAnchor> for Shape {
    fn from(anchor: FileAnchor) -> Self {
        Self::File(Box::new(anchor))
    }
}
