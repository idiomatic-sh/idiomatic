//! Compiler output shared by all provider-bound plans. Unrecognized shapes
//! fail before a source is opened.
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    #[serde(default)]
    pub keys: Vec<String>,
    pub directive: Option<String>,
    pub entry: Option<String>,
    pub clauses: Vec<Clause>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clause {
    pub nodes: Vec<Shape>,
    pub group: Option<usize>,
    #[serde(default)]
    pub conditions: Vec<Test>,
    #[serde(default)]
    pub any: Vec<Vec<Vec<Test>>>,
}

#[derive(Clone, Default, Deserialize, Debug, PartialEq, Eq, Hash)]
pub enum Via {
    #[default]
    Root,
    Child,
    Field(String),
    Parent,
    Ancestor,
    Descendant,
    After,
    Before,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum Seal {
    #[default]
    Exists,
    Absent,
    First,
    Last,
    Count(usize),
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    Equal,
    Unequal,
    Less,
    Greater,
    AtMost,
    AtLeast,
    In,
    NotIn,
    Matches,
    Excludes,
}

#[derive(Clone, Debug, Deserialize, Hash, Eq, PartialEq)]
pub enum Operand {
    Number(i64),
    Text(String),
    Set(std::collections::BTreeSet<String>),
    Read(usize, String),
}

#[derive(Clone, Debug, Deserialize, Hash, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Test {
    pub property: String,
    pub op: Op,
    pub rhs: Operand,
    pub slot: Option<usize>,
    #[serde(default)]
    pub prior: bool,
}

#[derive(Default, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    pub kinds: Vec<String>,
    #[serde(default)]
    pub via: Via,
    #[serde(default)]
    pub seal: Seal,
    #[serde(default)]
    pub token: bool,
    pub slot: Option<usize>,
    #[serde(default)]
    pub tests: Vec<Test>,
    #[serde(default)]
    pub edges: Vec<usize>,
    pub key: Option<(usize, usize, String)>,
    #[serde(default)]
    pub outside: Vec<String>,
    #[serde(skip)]
    pub parents: Vec<Vec<String>>,
    #[serde(skip)]
    pub capture: Option<(Column, String)>,
    #[serde(skip)]
    pub fold: Fold,
    #[serde(skip)]
    pub group: bool,
    #[serde(skip)]
    pub index: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Key,
    Detail,
    Index,
}

#[derive(Debug, Default)]
pub enum Fold {
    #[default]
    None,
    Only,
    Prior(String),
    Previous(String, Op),
    Distinct(String),
    Tuple,
    Conflict(std::collections::BTreeSet<String>),
    Except,
    Intersection,
}
