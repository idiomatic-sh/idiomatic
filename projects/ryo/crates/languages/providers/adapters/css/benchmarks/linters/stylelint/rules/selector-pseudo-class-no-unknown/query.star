load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    pc = select.ast("ident-token")
    c = prev("colon-token")
    return pc.has(c.no(prev("colon-token")), ancestor("prelude").has(parent("qualified-rule"))).has(pc.static_name.starts_with(not_("-")), pc.static_name.matches(not_(r"(?i)^(?:active|active-view-transition|active-view-transition-type|after|any-link|autofill|before|blank|buffering|checked|contains|current|default|defined|dir|disabled|drop|empty|enabled|even-less-good-value|first-child|first-letter|first-line|first-of-type|focus|focus-ring|focus-visible|focus-within|fullscreen|fullscreen-ancestor|future|has|has-slotted|heading|high-value|host|host-context|hover|in-range|indeterminate|invalid|is|lang|last-child|last-of-type|link|low-value|matches|modal|muted|not|nth-child|nth-column|nth-last-child|nth-last-column|nth-last-of-type|nth-of-type|only-child|only-of-type|open|optimal-value|optional|out-of-range|past|paused|picture-in-picture|placeholder-shown|playing|popover-open|popup-open|read-only|read-write|required|root|scope|seeking|stalled|state|suboptimal-value|target|top-layer|unchecked|unresolved|user-error|user-invalid|user-valid|valid|visited|volume-locked|where|window-inactive|corner-present|decrement|double-button|end|horizontal|increment|no-button|single-button|start|vertical)$"))).emit(c).span(c, pc)

def arm1():
    f = select.ast("function")
    c = prev("colon-token")
    return f.has(c.no(prev("colon-token")), ancestor("prelude").has(parent("qualified-rule"))).has(f.static_name.starts_with(not_("-")), f.static_name.matches(not_(r"(?i)^(?:active-view-transition-type|contains|current|dir|drop|has|heading|host|host-context|is|lang|matches|not|nth-child|nth-column|nth-last-child|nth-last-column|nth-last-of-type|nth-of-type|state|where)$"))).emit(c).span(c, f)

def arm2():
    pc = select.ast("ident-token")
    c = prev("colon-token")
    a = parent("at-rule")
    return pc.has(c.no(prev("colon-token")), ancestor("prelude").has(a)).has(a.static_name.matches(r"(?i)^page$"), pc.static_name.starts_with(not_("-")), pc.static_name.matches(not_(r"(?i)^(?:blank|first|left|nth|recto|right|verso)$"))).emit(c).span(c, pc)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["selector-pseudo-class-no-unknown"]),
)
