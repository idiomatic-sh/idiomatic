load("html/html-validate/aria-checked-attrs.star", "ARIA_CHECKED_ATTRS")
load("html/html-validate/aria-concrete-roles.star", "ARIA_CONCRETE_ROLES")
load("html/html-validate/aria-role-allowed-attrs.star", "ARIA_ROLE_ALLOWED_ATTRS")
load("html/html-validate/html-element-allowed-aria-attrs.star", "HTML_ELEMENT_ALLOWED_ARIA_ATTRS")
load("html/html-validate/html-static-role-elements.star", "HTML_STATIC_ROLE_ELEMENTS")
load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    r = field("attribute", "attribute", static_name = "role")
    a = field("attribute", "attribute", static_name = ARIA_CHECKED_ATTRS)
    return e.has(r.first(), a).has(e.qualified_name.starts_with("html:"), lower(r.string_decoded).is_(ARIA_CONCRETE_ROLES), tuple_(lower(r.string_decoded), a.static_name).is_(not_(ARIA_ROLE_ALLOWED_ATTRS))).emit(a)

def arm1():
    e = select.ast("element")
    a = field("attribute", "attribute", static_name = ARIA_CHECKED_ATTRS)
    return e.has(a).no(field("attribute", "attribute", static_name = "role")).has(e.qualified_name.starts_with("html:"), e.static_name.is_(HTML_STATIC_ROLE_ELEMENTS), tuple_(e.static_name, a.static_name).is_(not_(HTML_ELEMENT_ALLOWED_ARIA_ATTRS))).emit(a)

def arm2():
    e = select.ast("element")
    a = field("attribute", "attribute", static_name = ARIA_CHECKED_ATTRS)
    return e.has(field("attribute", "attribute", static_name = "href").first(), a).no(field("attribute", "attribute", static_name = "role")).has(e.qualified_name.is_(["html:a", "html:area"]), tuple_("link", a.static_name).is_(not_(ARIA_ROLE_ALLOWED_ATTRS))).emit(a)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["aria-allowed-attr"]),
)
