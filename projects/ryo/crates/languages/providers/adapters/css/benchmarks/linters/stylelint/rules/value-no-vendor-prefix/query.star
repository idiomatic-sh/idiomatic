load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    id = field("value", "ident-token")
    return select.ast("declaration").has(id).has(id.static_name.matches(r"(?i)^-(?:webkit|moz|ms|o)-(?:flex|inline-flex|grid|inline-grid|sticky|grab|grabbing|zoom-in|zoom-out|min-content|max-content|fit-content|fill-available)$")).emit(id)

def arm1():
    f = select.ast("function")
    return f.has(ancestor("declaration")).has(f.static_name.matches(r"(?i)^-(?:webkit|moz|ms|o)-(?:linear-gradient|radial-gradient|repeating-linear-gradient|repeating-radial-gradient|calc|image-set|cross-fade|element)$"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["value-no-vendor-prefix"]),
)
