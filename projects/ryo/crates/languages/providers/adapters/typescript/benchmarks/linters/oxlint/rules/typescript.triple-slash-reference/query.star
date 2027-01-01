load("typescript/oxlint/eslint-directives.star", "suppress")

TS_GLOB = r"\.[cm]?tsx?$"

def arm0():
    n = select.glob("**", path_matches = TS_GLOB).ast("line", matches = r"^///\s*<reference\s+types=")
    s = field("source", "literal")
    return n.no(after(not_("expression-statement"))).has(
        parent("program").has(field("body", "import-declaration").has(s.has(child("string")))),
    ).has(
        s.start.is_(gt(n.start)),
        strip_prefix(strip_suffix(n.text, " />"), "/// <reference types=").is_(s.text),
    ).emit(n).keyed(s)

def arm1():
    n = select.glob("**", path_matches = TS_GLOB).ast("line", matches = r"^///\s*<reference\s+types=")
    s = field("expression", "literal")
    return n.no(after(not_("expression-statement"))).has(
        parent("program").has(
            field("body", "ts-import-equals-declaration").has(
                field("module-reference", "ts-external-module-reference").has(s.has(child("string"))),
            ),
        ),
    ).has(
        s.start.is_(gt(n.start)),
        strip_prefix(strip_suffix(n.text, " />"), "/// <reference types=").is_(s.text),
    ).emit(n).keyed(s)

QUERY = query(
    [
        select.glob("**", path_matches = TS_GLOB).ast(["line", "block"], matches = r"^/[/*]/\s*<reference\s+(?:no-default-lib=\x22true\x22\s+)?path=[\x22'][^\x22'=]+[\x22']\s*/>").no(after(not_("expression-statement"))),
        arm0(),
        arm1(),
    ],
    suppress = suppress(["triple-slash-reference"]),
)
