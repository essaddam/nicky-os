#!/bin/sh
set -eu
moli_mobile_root=$(CDPATH= cd -- "$(dirname -- "$0")/../../shared/mobile" && pwd)
exec npm --prefix "$moli_mobile_root" run android -- "$@"
