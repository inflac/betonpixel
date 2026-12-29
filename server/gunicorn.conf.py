"""Settings for the server in Docker, gunicorn reads this file by itself."""
import ipaddress
import os
import sys

try:
    addresses = [ipaddress.ip_address(address) for address in os.environ.get("LISTEN", "").split()]
except ValueError as e:
    sys.exit(f"LISTEN in the .env file: {e}. It needs IP addresses without a port or brackets, "
             "e.g. LISTEN=\"0.0.0.0\" or LISTEN=\"::\"")

# With a known key, anyone who can reach the server can make themselves an admin
if not all(address.is_loopback for address in addresses) and len(os.environ.get("FLASK_SECRET_KEY", "")) < 32:
    sys.exit("FLASK_SECRET_KEY in the .env file is too short for a server that others can reach. "
             "Create one with: openssl rand -hex 32")

# Both folders come from the host, so their owner has to be the user of the container.
# In rootless Docker, user 0 in here is the user who runs Docker, not the root of the host.
with open("/proc/self/uid_map") as uid_map:
    rootless = uid_map.read().split()[2] != "4294967295"
ids = "PUID=0 and PGID=0 (Docker is rootless, so 0 is your own user)" if rootless \
    else "PUID and PGID to your own IDs (id -u and id -g)"
for folder in ("instance", "static/uploads"):
    if not os.access(folder, os.W_OK | os.X_OK):
        sys.exit(f"The server cannot write to server/{folder}. "
                 f"Set {ids} in the .env file and make sure the folder belongs to you.")

# 127.0.0.1 is for this computer and for HTTPS (Caddyfile), 0.0.0.0 and :: already include it
if not any(address.is_unspecified for address in addresses):
    addresses.append(ipaddress.ip_address("127.0.0.1"))
bind = sorted({f"[{address}]:5000" if address.version == 6 else f"{address}:5000" for address in addresses})

# Only the proxy on this computer may say that a request came in with HTTPS. The last address is
# what 127.0.0.1 looks like if the server listens on ::
forwarded_allow_ips = "127.0.0.1,::1,::ffff:127.0.0.1"

# Exactly one worker: Socket.IO keeps its connections in memory. Every open dashboard uses one thread.
workers = 1
worker_class = "gthread"
threads = 100
graceful_timeout = 3
control_socket_disable = True
