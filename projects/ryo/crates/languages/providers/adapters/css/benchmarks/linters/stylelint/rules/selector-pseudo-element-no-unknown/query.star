load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    pe = select.ast("ident-token")
    c1 = prev("colon-token")
    return pe.has(prev("colon-token").has(c1), ancestor("prelude").has(parent("qualified-rule"))).has(pe.static_name.starts_with(not_("-")), pe.static_name.matches(not_(r"(?i)^(?:after|backdrop|before|checkmark|clear-icon|color-swatch|content|cue|details-content|field-component|field-separator|field-text|file-selector-button|first-letter|first-line|grammar-error|highlight|marker|part|picker|picker-icon|placeholder|scroll-button|scroll-marker|scroll-marker-group|search-text|selection|shadow|slider-fill|slider-thumb|slider-track|slotted|spelling-error|step-control|step-down|step-up|target-text|view-transition|view-transition-group|view-transition-image-pair|view-transition-new|view-transition-old)$"))).emit(c1).span(c1, pe)

def arm1():
    f = select.ast("function")
    c1 = prev("colon-token")
    return f.has(prev("colon-token").has(c1), ancestor("prelude").has(parent("qualified-rule"))).has(f.static_name.starts_with(not_("-")), f.static_name.matches(not_(r"(?i)^(?:cue|highlight|part|picker|scroll-button|slotted|view-transition-group|view-transition-image-pair|view-transition-new|view-transition-old)$"))).emit(c1).span(c1, f)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["selector-pseudo-element-no-unknown"]),
)
