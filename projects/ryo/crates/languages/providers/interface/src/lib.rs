#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

// Provider vocabulary is limited to contracts and data. Implementation selection stays at the edge.
pub use instrumentation::{CountName, Instruments, MeasurementCount, OutcomeName, PointName};
pub use ryo_relations::cells::types::{Flag, Integer};
pub use ryo_relations::description::errors::UnknownFlowOperator;
pub use ryo_relations::description::schema::{
    FlowOperator, FlowOperatorSpelling, OptionalFlowOperatorSpelling,
};
pub use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, ChildOrdinal, DirectiveSupport, EscapeIntroducers,
    FieldCode, GrammarClosure, KindBits, LanguageName, MultiValuedFields, PropertyId,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxAcceptance,
    SyntaxProperty, SyntaxPropertyMask,
};
pub use ryo_relations::table::types::{ByteSpan, Count, NameText, Offset, Position};

pub mod author;
pub mod connection;
pub mod factory;
pub mod walk;
