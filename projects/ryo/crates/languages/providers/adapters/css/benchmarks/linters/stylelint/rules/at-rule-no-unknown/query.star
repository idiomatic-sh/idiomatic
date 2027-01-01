load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    r = select.ast("at-rule")
    return r.has(field("prelude", "prelude")).has(r.static_name.starts_with(not_("-")), r.static_name.matches(not_(r"(?i)^(?:annotation|apply|bottom-center|bottom-left|bottom-left-corner|bottom-right|bottom-right-corner|character-variant|charset|container|counter-style|custom-media|custom-selector|document|font-face|font-feature-values|font-palette-values|function|historical-forms|import|keyframes|layer|left-bottom|left-middle|left-top|media|namespace|nest|ornaments|page|position-try|property|right-bottom|right-middle|right-top|scope|scroll-timeline|starting-style|styleset|stylistic|supports|swash|top-center|top-left|top-left-corner|top-right|top-right-corner|view-transition|viewport)$")))

def arm1():
    r = select.ast("at-rule")
    return r.has(field("block", "block")).no(field("prelude", "prelude")).has(r.static_name.starts_with(not_("-")), r.static_name.matches(not_(r"(?i)^(?:annotation|apply|bottom-center|bottom-left|bottom-left-corner|bottom-right|bottom-right-corner|character-variant|charset|container|counter-style|custom-media|custom-selector|document|font-face|font-feature-values|font-palette-values|function|historical-forms|import|keyframes|layer|left-bottom|left-middle|left-top|media|namespace|nest|ornaments|page|position-try|property|right-bottom|right-middle|right-top|scope|scroll-timeline|starting-style|styleset|stylistic|supports|swash|top-center|top-left|top-left-corner|top-right|top-right-corner|view-transition|viewport)$")))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["at-rule-no-unknown"]),
)
