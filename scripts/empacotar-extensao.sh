#!/bin/sh
# Gera dist/cofresenhas-<versao>.xpi (zip da pasta extension/, manifest na raiz).
set -e
cd "$(dirname "$0")/.."
versao=$(python3 -c 'import json;print(json.load(open("extension/manifest.json"))["version"])')
mkdir -p dist
saida="dist/cofresenhas-$versao.xpi"
rm -f "$saida"
python3 - "$saida" <<'P'
import sys, os, zipfile
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as z:
    for raiz, _, arqs in os.walk("extension"):
        if "screenshots" in raiz: continue
        for a in sorted(arqs):
            p = os.path.join(raiz, a)
            z.write(p, os.path.relpath(p, "extension"))
P
echo "$saida"
