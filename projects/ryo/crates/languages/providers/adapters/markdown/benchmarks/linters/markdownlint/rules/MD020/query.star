load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    t = select.ast("text-span", matches = r"^#+[^# \t].*#\s*$", line_head = True)
    return t.has(t.text.matches(not_(r"\\#\s*$")), parent("text").has(parent("paragraph")))

def arm1():
    h = select.ast("heading", tag = "atx-open")
    return h.has(child("atx-open")).has(h.string_decoded.matches(r"[^ \t\\]#+$"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["MD020", "no-missing-space-closed-atx"]),
)
