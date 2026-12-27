from utils import load_definitions

DEFAULT_PATTERN = "rows"

# "key" is the formula the clients sort the pixels by
PATTERNS = load_definitions("patterns", ("key",))


def valid_pattern(pattern_id) -> str:
    """Return the given id if the pattern exists, the default pattern otherwise."""
    return pattern_id if pattern_id in PATTERNS else DEFAULT_PATTERN
