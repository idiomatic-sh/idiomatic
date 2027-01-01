load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    imp = field("important", "ident-token")
    a = ancestor("at-rule")
    return select.ast("declaration").has(imp, a).has(a.static_name.matches(r"(?i)^(?:-[a-z]+-)?keyframes$")).emit(imp)

QUERY = query(
    arm0(),
    suppress = suppress(["keyframe-declaration-no-important"]),
)
