from utils import load_definitions

DEFAULT_PROTOCOL = "tcp"

# "transport" is how the clients send (tcp, udp, http, ping), "template" is what they send per pixel.
# "rate" is the maximum of pixels per second and client, "width" and "height" are the canvas size.
PROTOCOLS = load_definitions("protocols", ("transport", "template"), ("rate", "width", "height"))


def valid_protocol(protocol_id) -> str:
    """Return the given id if the protocol exists, the default protocol otherwise."""
    return protocol_id if protocol_id in PROTOCOLS else DEFAULT_PROTOCOL
