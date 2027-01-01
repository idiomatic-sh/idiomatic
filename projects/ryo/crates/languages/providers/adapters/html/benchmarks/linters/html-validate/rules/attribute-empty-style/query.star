load("html/html-validate/empty-style-attrs.star", "ELEMENT_OMIT_ATTRS")
load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    e = parent("element")
    return a.has(e.has(e.qualified_name.matches(r"^html:"))).has(a.static_name.is_(["autocorrect", "contenteditable", "hidden", "popover", "spellcheck", "translate", "writingsuggestions"]), a.string_decoded.is_(""))

def arm1():
    a = select.ast("attribute")
    e = parent("element")
    return a.has(e.has(e.qualified_name.matches(r"^html:"))).has(a.static_name.is_(["capture", "closedby", "crossorigin", "download", "fetchpriority", "kind", "loading", "preload"]), a.string_decoded.is_(""), concat(concat(e.static_name, "@"), a.static_name).is_(ELEMENT_OMIT_ATTRS))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["attribute-empty-style"]),
)
