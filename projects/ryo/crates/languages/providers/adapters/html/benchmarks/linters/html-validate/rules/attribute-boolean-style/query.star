load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    e = parent("element")
    return a.has(e).has(e.qualified_name.starts_with("html:"), a.static_name.is_(["alpha", "async", "autofocus", "autoplay", "checked", "controls", "default", "defer", "disabled", "formnovalidate", "inert", "ismap", "itemscope", "loop", "multiple", "muted", "nomodule", "novalidate", "open", "playsinline", "readonly", "required", "reversed", "selected"]), a.string_decoded.matches(r"^"))

QUERY = query(
    arm0(),
    suppress = suppress(["attribute-boolean-style"]),
)
