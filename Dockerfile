FROM python:3.14-slim

ENV PYTHONDONTWRITEBYTECODE=1 PYTHONUNBUFFERED=1 LISTEN=127.0.0.1:5000
WORKDIR /app

COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt

COPY server/ .

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s \
    CMD ["python", "-c", "import os, urllib.request; urllib.request.urlopen('http://' + os.environ['LISTEN'], timeout=4)"]

# Exactly one worker: Socket.IO keeps its connections in memory. Every open dashboard uses one thread.
CMD ["sh", "-c", "exec gunicorn --bind \"$LISTEN\" --worker-class gthread --workers 1 --threads 100 --graceful-timeout 3 --no-control-socket wsgi:app"]
