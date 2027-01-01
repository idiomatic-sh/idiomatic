DIRECTIVE = r"^vale\s+(?:(?P<list>[A-Za-z0-9_.-]+)\s*=\s*)?(?:(?P<disable>off|NO)|(?P<enable>on|YES))\s*$"
ENTRY = r"(?P<name>[A-Za-z0-9_.-]+)"

def suppress(rules):
    return suppress_comments(rules, DIRECTIVE, ENTRY)

def audit(rules):
    return audit_comments(rules, DIRECTIVE, ENTRY)
