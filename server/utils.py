import hashlib
import json
import logging
import os
import re
import secrets

logger = logging.getLogger()

def generate_random(length=64) -> str:
    """
    @brief Generate a secure random token.

    @param length The length of the token. Defaults to 64.

    @return str: Secure random token.
    """

    return secrets.token_urlsafe(length)

def hash_token(token: str) -> str:
    """Hash of a random token. It can't be guessed, so it needs no salt or slow hash like a password."""
    return hashlib.sha256(token.encode()).hexdigest()

def sanitize_string(content:str, extend_allowd_chars=False, allow_colon=False):
    """
    Remove all characters that are not whitelisted.

    Args:
        content (str): The string to sanitize.

    Returns:
        str: sanitized string.
    """
    pattern = r'a-zA-Z0-9_\-.' # RE pattern with whitelisted chars
    if extend_allowd_chars: pattern = r"a-zA-Z0-9_\-.\s"
    if allow_colon: pattern += ":"
    # Replace chars that aren't whitelisted
    sanitized_content = re.sub(f'[^{pattern}]', "", content)
    return sanitized_content


def positive_int(content):
    """Return the content as whole number from 1 to 4294967295 (what the clients can read), None if it isn't one."""
    try:
        number = int(content)
    except (TypeError, ValueError):
        return None
    return number if 1 <= number <= 0xFFFFFFFF else None


def is_valid_discord_id(content: str) -> bool:
    return bool(re.fullmatch(r'[0-9]{17,20}', content))


def is_valid_ip(ip_string: str) -> bool:
    """
    Check if a given string is a valid IPv4 or IPv6 address.

    :param ip_string: The string to check.
    :return: True if the string is a valid IP, False otherwise.
    """
    # IPv4 regex
    ipv4_regex = r'\b(?:(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9]?[0-9])\.){3}(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9]?[0-9])\b'

    # IPv6 regex
    ipv6_regex = r'\b(?:[0-9a-fA-F]{1,4}:){7}[0-9a-fA-F]{1,4}\b|::(?:[0-9a-fA-F]{1,4}:?)*[0-9a-fA-F]{1,4}?\b'

    # Combined regex for IPv4 and IPv6
    ip_regex = f'(?:{ipv4_regex})|(?:{ipv6_regex})'

    return bool(re.fullmatch(ip_regex, ip_string))


def load_definitions(folder: str, fields: tuple, optional: dict = {}) -> dict:
    """
    Load a folder of JSON files, every file <id>.json is one definition.

    :param folder: Folder name next to this file.
    :param fields: Fields every definition must have, "name" is always required.
    :param optional: {field: check} of fields a definition can have, None if missing.
                     check(value) returns the value to use or None if it is invalid.
    :return: {id: {field: value}} sorted by name. Broken files are logged and skipped.
    """
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), folder)
    definitions = {}
    for file in os.listdir(path):
        definition_id, extension = os.path.splitext(file)
        if extension != ".json":
            continue
        try:
            with open(os.path.join(path, file), encoding="utf-8") as f:
                data = json.load(f)
            definition = {field: str(data[field]) for field in ("name", *fields)}
            for field, check in optional.items():
                definition[field] = None
                if data.get(field) is not None:
                    definition[field] = check(data[field])
                    if definition[field] is None:
                        raise ValueError(f"invalid value for {field}: {data[field]!r}")
            definitions[definition_id] = definition
        except (OSError, ValueError, KeyError, TypeError) as e:
            logger.error(f"Skipping {folder}/{file}: {e!r}")
    return dict(sorted(definitions.items(), key=lambda item: item[1]["name"].lower()))
