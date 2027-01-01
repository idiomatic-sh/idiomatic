load("html/html-validate/deprecated-attrs.star", "DEPRECATED_HTML_ATTRS")
load("html/html-validate/html-validate-directives.star", "suppress")

DEPRECATED_HTML_ATTR_NAMES_A = [
    "accept",
    "align",
    "alink",
    "allowtransparency",
    "archive",
    "axis",
    "background",
    "bgcolor",
    "border",
    "bordercolor",
    "cellpadding",
    "cellspacing",
    "char",
    "charoff",
    "charset",
    "classid",
    "clear",
    "code",
    "codebase",
    "codetype",
    "color",
    "compact",
    "coords",
    "datafld",
    "dataformatas",
    "datapagesize",
    "datasrc",
    "declare",
    "event",
    "for",
    "frame",
    "frameborder",
    "height",
    "hspace",
    "ismap",
]
DEPRECATED_HTML_ATTR_NAMES_B = [
    "language",
    "link",
    "lowsrc",
    "marginbottom",
    "marginheight",
    "marginleft",
    "marginright",
    "margintop",
    "marginwidth",
    "methods",
    "name",
    "nohref",
    "noshade",
    "nowrap",
    "profile",
    "rules",
    "scheme",
    "scope",
    "scrolling",
    "shape",
    "size",
    "standby",
    "summary",
    "target",
    "text",
    "type",
    "urn",
    "usemap",
    "valign",
    "valuetype",
    "version",
    "vlink",
    "vspace",
    "width",
]

def arm0():
    a = select.ast("attribute")
    e = parent("element")
    return a.has(e.has(e.qualified_name.matches(r"^html:"))).has(a.static_name.is_(["contextmenu", "dropzone", "onshow"]))

def arm1():
    a = select.ast("attribute")
    e = parent("element")
    return a.has(e.has(e.qualified_name.matches(r"^html:"))).has(a.static_name.is_(DEPRECATED_HTML_ATTR_NAMES_A), tuple_(e.static_name, a.static_name).is_(DEPRECATED_HTML_ATTRS))

def arm2():
    a = select.ast("attribute")
    e = parent("element")
    return a.has(e.has(e.qualified_name.matches(r"^html:"))).has(a.static_name.is_(DEPRECATED_HTML_ATTR_NAMES_B), tuple_(e.static_name, a.static_name).is_(DEPRECATED_HTML_ATTRS))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["no-deprecated-attr"]),
)
