#!/bin/sh
# Builds the project page into site/dist. It publishes nothing.
#
#   scripts/page.sh           for the web: stops while the legal notice has gaps
#   scripts/page.sh --trial   to look at it, with the gaps marked
#
# The name and the address come from private/legal-notice.txt, one per line. The file stays out of the repository:
#
#   NAME=       first and last name
#   STREET=     where letters arrive, no PO box
#   TOWN=       with its postcode
#   COUNTRY_DE= in German
#   COUNTRY_EN= in English
#   MAIL=
#   PHONE=
set -eu
cd "$(dirname "$0")/.."

stop() {
    echo "$1" >&2
    exit 1
}

(cd web && npm ci && npm test && npm run site)

if [ "${1:-}" != --trial ] && gaps=$(grep -oh '\[\[[A-Z_]*\]\]' site/dist/*.html site/dist/*/*.html); then
    rm -r site/dist
    stop "The legal notice isn't complete: $(echo "$gaps" | sort -u | tr '\n' ' ')
Fill in private/legal-notice.txt, see the top of this script. A page without a legal notice mustn't go online."
fi
if grep -rnE '(src|srcset)="(https?:)?//|url\("?(https?:)?//|@import "?http' site/dist --include='*.html' --include='*.css'; then
    stop "The page may load nothing from other servers."
fi
# The films load only when somebody starts them.
size=$(($(du -sk site/dist | cut -f1) - $(du -sk site/dist/film | cut -f1)))
[ "$size" -le 6144 ] || stop "The page has $size kB. More than 6 MB are too many for a phone."
# GitHub should serve the files as they are.
touch site/dist/.nojekyll

echo "The page is in $PWD/site/dist, $size kB without the films. Look at it: cd web && npx vite preview --config site.config.ts"
