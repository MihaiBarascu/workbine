#!/usr/bin/env bash
set -euo pipefail

workbine migrate --force
exec "$@"
