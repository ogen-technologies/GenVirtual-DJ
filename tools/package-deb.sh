#!/bin/sh
set -eu
umask 022
cd -- "$(dirname -- "$0")/.."
export LC_ALL=C.UTF-8 TZ=UTC
export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-1798585200}"
exec python3 -B packaging/package.py "$@"
