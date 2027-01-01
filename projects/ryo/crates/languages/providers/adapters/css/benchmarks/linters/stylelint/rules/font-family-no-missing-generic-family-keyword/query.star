load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    d = select.ast("declaration")
    return d.no(parent("block").has(parent("at-rule", static_name = ["font-face", "font-palette-values", "FONT-FACE", "FONT-PALETTE-VALUES"])), field("value", "ident-token", static_name = ["serif", "sans-serif", "cursive", "fantasy", "monospace", "system-ui", "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded", "math", "emoji", "fangsong", "initial", "inherit", "revert", "revert-layer", "unset", "SERIF", "SANS-SERIF", "CURSIVE", "FANTASY", "MONOSPACE", "SYSTEM-UI", "UI-SERIF", "UI-SANS-SERIF", "UI-MONOSPACE", "UI-ROUNDED", "MATH", "EMOJI", "FANGSONG", "INITIAL", "INHERIT", "REVERT", "REVERT-LAYER", "UNSET"]), field("value", "function", static_name = ["var", "VAR"])).has(d.static_name.matches(r"(?i)^font-family$"))

def arm1():
    d = select.ast("declaration")
    return d.has(field("value", ["dimension-token", "percentage-token"])).no(parent("block").has(parent("at-rule", static_name = ["font-face", "font-palette-values", "FONT-FACE", "FONT-PALETTE-VALUES"])), field("value", "ident-token", static_name = ["serif", "sans-serif", "cursive", "fantasy", "monospace", "system-ui", "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded", "math", "emoji", "fangsong", "caption", "icon", "menu", "message-box", "small-caption", "status-bar", "initial", "inherit", "revert", "revert-layer", "unset"]), field("value", "function", static_name = ["var", "VAR"])).has(d.static_name.matches(r"(?i)^font$"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["font-family-no-missing-generic-family-keyword"]),
)
