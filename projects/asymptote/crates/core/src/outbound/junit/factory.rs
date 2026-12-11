//! Builds the junit adapters, one function each. A factory builds nothing else, chooses nothing, and is called only by
//! an edge.

/// The XML adapter: `JUnit` reports parsed directly from stdout text.
#[must_use]
pub fn xml() -> impl crate::outbound::junit::interface::JunitPort {
    super::adapters::xml::adapter::JunitXmlAdapter
}
