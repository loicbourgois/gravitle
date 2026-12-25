#!/bin/sh
set -eu

cd "$(dirname "$0")"

exec uv run \
  --no-project \
  --with-requirements requirements.txt \
  python -m uvicorn main:app \
  --app-dir . \
  --host 0.0.0.0 \
  --port "${PORT:-8000}" \
  --reload \
  --reload-dir .