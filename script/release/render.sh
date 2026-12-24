#!/usr/bin/env bash
# Render the music that `check.sh` compares between platforms.
#
#     render.sh PROGRAM FOLDER
set -euo pipefail
"$1" render --scene pulse --seed 7 --length 20 --mix --midi --out "$2"
