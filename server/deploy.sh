#!/bin/bash
# Zet de ontvanger van ideeën op de VPS (rnlab). -n = droogloop. Raakt sleutel, inbox en verwerkt niet aan.
set -euo pipefail
cd "$(dirname "$0")"
DROOG=""; [ "${1:-}" = "-n" ] && DROOG="-n"
rsync -av $DROOG idee-ontvang.py rnlab:/opt/pro-art-mail-idee/
[ -n "$DROOG" ] && exit 0
ssh rnlab 'python3 -m py_compile /opt/pro-art-mail-idee/idee-ontvang.py && sudo -n systemctl restart pro-art-mail-idee && sleep 1 && systemctl is-active pro-art-mail-idee'
