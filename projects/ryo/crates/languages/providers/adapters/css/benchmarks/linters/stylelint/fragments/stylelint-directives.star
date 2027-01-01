DIRECTIVE = r"^\s*(?:(?P<same>stylelint-disable-line)|(?P<next>stylelint-disable-next-line)|(?P<disable>stylelint-disable)|(?P<enable>stylelint-enable))(?:\s+(?P<list>[a-zA-Z0-9_/-]+(?:\s*,\s*[a-zA-Z0-9_/-]+)*))?(?:\s+--.*)?\s*$"
ENTRY = r"(?:^|,)\s*(?P<name>[a-zA-Z0-9_/-]+)\s*"

def suppress(rules):
    return suppress_comments(rules, DIRECTIVE, ENTRY)

def audit(rules):
    return audit_comments(rules, DIRECTIVE, ENTRY)
