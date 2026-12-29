"""Settings for the server in Docker, gunicorn reads this file by itself."""
import os
import sys

address = os.environ.get("LISTEN") or "127.0.0.1"
if ":" in address:
    sys.exit("LISTEN in the .env file is only the address, without a port. E.g. LISTEN=\"0.0.0.0\"")

# With a known key, anyone who can reach the server can make themselves an admin
if address != "127.0.0.1" and len(os.environ.get("FLASK_SECRET_KEY", "")) < 32:
    sys.exit("FLASK_SECRET_KEY in the .env file is too short for a server that others can reach. "
             "Create one with: openssl rand -hex 32")

# Both folders come from the host, so their owner has to be the user of the container
for folder in ("instance", "static/uploads"):
    if not os.access(folder, os.W_OK | os.X_OK):
        sys.exit(f"The server runs as user {os.getuid()} and cannot write to server/{folder}, "
                 f"which belongs to user {os.stat(folder).st_uid}. Set PUID and PGID in the .env file "
                 "to your own IDs (id -u and id -g) and make sure the folder belongs to you.")

bind = [f"{address}:5000"]
if address not in ("127.0.0.1", "0.0.0.0"):
    bind.append("127.0.0.1:5000")  # For this computer and for HTTPS (Caddyfile)

# Exactly one worker: Socket.IO keeps its connections in memory. Every open dashboard uses one thread.
workers = 1
worker_class = "gthread"
threads = 100
graceful_timeout = 3
control_socket_disable = True
