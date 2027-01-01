load("html/html-validate/disallowed-html-descendants.star", "DISALLOWED_HTML_DESCENDANTS")
load("html/html-validate/empty-content-parents.star", "EMPTY_CONTENT_PARENTS")
load("html/html-validate/flow-content-parents.star", "FLOW_CONTENT_PARENTS")
load("html/html-validate/flow-extra-children.star", "FLOW_EXTRA_CHILDREN")
load("html/html-validate/flow-html-elements.star", "FLOW_HTML_ELEMENTS")
load("html/html-validate/html-validate-directives.star", "suppress")
load("html/html-validate/phrasing-content-parents.star", "PHRASING_CONTENT_PARENTS")
load("html/html-validate/phrasing-extra-children.star", "PHRASING_EXTRA_CHILDREN")
load("html/html-validate/phrasing-html-elements.star", "PHRASING_HTML_ELEMENTS")
load("html/html-validate/strict-content-parents.star", "STRICT_CONTENT_PARENTS")
load("html/html-validate/strict-permitted-children.star", "STRICT_PERMITTED_CHILDREN")

DISALLOWED_DESCENDANT_ANCESTORS = [
    "a",
    "address",
    "article",
    "aside",
    "audio",
    "button",
    "caption",
    "dfn",
    "dt",
    "footer",
    "form",
    "header",
    "hgroup",
    "label",
    "meter",
    "nav",
    "noscript",
    "progress",
    "th",
    "video",
]
DISALLOWED_DESCENDANT_CHILDREN = [
    "a",
    "address",
    "article",
    "aside",
    "audio",
    "blockquote",
    "button",
    "details",
    "dfn",
    "embed",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "iframe",
    "img",
    "input",
    "keygen",
    "label",
    "main",
    "meter",
    "nav",
    "noscript",
    "object",
    "progress",
    "section",
    "select",
    "table",
    "textarea",
    "video",
]

def arm0():
    e = select.ast("element")
    p = parent("element", static_name = PHRASING_CONTENT_PARENTS)
    return e.has(p.has(p.qualified_name.matches(r"^html:"))).has(e.static_name.is_(not_(PHRASING_HTML_ELEMENTS)), e.qualified_name.matches(r"^html:"), tuple_(p.static_name, e.static_name).is_(not_(PHRASING_EXTRA_CHILDREN)))

def arm1():
    e = select.ast("element")
    p = parent("element", static_name = FLOW_CONTENT_PARENTS)
    return e.has(p.has(p.qualified_name.matches(r"^html:"))).has(e.static_name.is_(not_(FLOW_HTML_ELEMENTS)), e.qualified_name.matches(r"^html:"), tuple_(p.static_name, e.static_name).is_(not_(FLOW_EXTRA_CHILDREN)))

def arm2():
    p = select.ast("element")
    e = child("element")
    return p.has(e.has(e.qualified_name.matches(r"^html:"))).has(p.static_name.is_(STRICT_CONTENT_PARENTS), p.qualified_name.matches(r"^html:"), tuple_(p.static_name, e.static_name).is_(not_(STRICT_PERMITTED_CHILDREN))).emit(e)

def arm3():
    p = select.ast("element")
    e = child("element")
    return p.has(e.has(e.qualified_name.matches(r"^html:"))).has(p.static_name.is_(EMPTY_CONTENT_PARENTS), p.qualified_name.matches(r"^html:")).emit(e)

def arm4():
    e = select.ast("element")
    anc = ancestor("element", static_name = DISALLOWED_DESCENDANT_ANCESTORS)
    return e.has(anc.has(anc.qualified_name.matches(r"^html:"))).has(e.static_name.is_(DISALLOWED_DESCENDANT_CHILDREN), e.qualified_name.matches(r"^html:"), tuple_(anc.static_name, e.static_name).is_(DISALLOWED_HTML_DESCENDANTS))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    suppress = suppress(["element-permitted-content"]),
)
