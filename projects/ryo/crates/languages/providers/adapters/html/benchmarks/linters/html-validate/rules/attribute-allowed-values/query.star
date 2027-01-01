load("html/html-validate/element-enum-attrs.star", "ELEMENT_ENUM_ATTRS")
load("html/html-validate/element-enum-values.star", "ELEMENT_ENUM_VALUES")
load("html/html-validate/global-enum-attrs.star", "GLOBAL_ENUM_ATTRS")
load("html/html-validate/global-enum-values.star", "GLOBAL_ENUM_VALUES")
load("html/html-validate/html-validate-directives.star", "suppress")

ELEMENT_ENUM_ATTR_NAMES = [
    "as",
    "autocomplete",
    "blocking",
    "capture",
    "charset",
    "closedby",
    "colorspace",
    "crossorigin",
    "decoding",
    "enctype",
    "fetchpriority",
    "formenctype",
    "formmethod",
    "kind",
    "loading",
    "method",
    "popovertargetaction",
    "preload",
    "referrerpolicy",
    "scope",
    "shadowrootmode",
    "shadowrootslotassignment",
    "shape",
    "type",
    "wrap",
]

def arm0():
    a = select.ast("attribute")
    e = parent("element")
    return a.has(e.has(e.qualified_name.matches(r"^html:"))).has(a.static_name.is_(GLOBAL_ENUM_ATTRS), tuple_(a.static_name, lower(a.string_decoded)).is_(not_(GLOBAL_ENUM_VALUES)))

def arm1():
    a = select.ast("attribute")
    e = parent("element")
    return a.has(e.has(e.qualified_name.matches(r"^html:"))).has(a.static_name.is_(ELEMENT_ENUM_ATTR_NAMES), tuple_(e.static_name, a.static_name).is_(ELEMENT_ENUM_ATTRS), tuple_(e.static_name, a.static_name, lower(a.string_decoded)).is_(not_(ELEMENT_ENUM_VALUES)))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["attribute-allowed-values"]),
)
