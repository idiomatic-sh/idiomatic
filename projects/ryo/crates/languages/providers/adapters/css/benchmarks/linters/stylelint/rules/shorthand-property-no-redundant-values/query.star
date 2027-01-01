load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    d = select.ast("declaration")
    v1 = field("value", not_(["whitespace-token", "comment"]))
    v2 = field("value", not_(["whitespace-token", "comment"]))
    return d.has(v1.first(), v2.last()).no(field("value", "function"), field("value", "simple-block")).count(field("value", not_(["whitespace-token", "comment"])), 2).has(d.static_name.matches(r"(?i)^(?:margin|margin-block|margin-inline|padding|padding-block|padding-inline|border-color|border-style|border-width|border-radius|border-block-color|border-block-style|border-block-width|border-inline-color|border-inline-style|border-inline-width|gap|grid-gap|overflow|overscroll-behavior|scroll-margin|scroll-margin-block|scroll-margin-inline|scroll-padding|scroll-padding-block|scroll-padding-inline|inset|inset-block|inset-inline)$"), v1.text.is_(v2.text)).emit(v1).span(v1, v2)

def arm1():
    d = select.ast("declaration")
    v1 = field("value", not_(["whitespace-token", "comment"]))
    v3 = field("value", not_(["whitespace-token", "comment"]))
    return d.has(v1.first(), v3.last()).no(field("value", "function"), field("value", "simple-block")).count(field("value", not_(["whitespace-token", "comment"])), 3).has(d.static_name.matches(r"(?i)^(?:margin|padding|border-color|border-style|border-width|border-radius|scroll-margin|scroll-padding|inset)$"), v1.text.is_(v3.text)).emit(v1).span(v1, v3)

def arm2():
    d = select.ast("declaration")
    v1 = field("value", not_(["whitespace-token", "comment"]))
    v2 = field("value", not_(["whitespace-token", "comment"]))
    v4 = field("value", not_(["whitespace-token", "comment"]))
    return d.has(v1.first(), v2.has(prior(not_(["whitespace-token", "comment"])).has(prior("colon-token"))), v4.last()).no(field("value", "function"), field("value", "simple-block")).count(field("value", not_(["whitespace-token", "comment"])), 4).has(d.static_name.matches(r"(?i)^(?:margin|padding|border-color|border-style|border-width|border-radius|scroll-margin|scroll-padding|inset)$"), v2.text.is_(v4.text)).emit(v1).span(v1, v4)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["shorthand-property-no-redundant-values"]),
)
