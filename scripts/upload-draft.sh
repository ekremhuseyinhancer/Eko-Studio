#!/usr/bin/env bash
# Dosyaları "Son derlemeler (taslak)" adlı gizli taslak GitHub sürümüne yükler
# (aynı adlı eski dosya varsa değiştirir). Gerekli: GH_TOKEN, GH_REPO.
set -euo pipefail
name="Son derlemeler (taslak)"
id=$(gh api "repos/$GH_REPO/releases?per_page=100" --jq ".[] | select(.draft and .name == \"$name\") | .id" | head -n1)
if [ -z "$id" ]; then
  id=$(gh api -X POST "repos/$GH_REPO/releases" -f tag_name=son-derlemeler -f name="$name" -F draft=true \
    -f body="CI tarafından otomatik üretilir. Taslak: yalnızca depo sahibi görür." --jq .id)
fi
upload=$(gh api "repos/$GH_REPO/releases/$id" --jq '.upload_url' | sed 's/{.*}//')
for f in "$@"; do
  n=$(basename "$f" | sed 's/ /_/g')
  old=$(gh api "repos/$GH_REPO/releases/$id/assets?per_page=100" --jq ".[] | select(.name == \"$n\") | .id")
  [ -n "$old" ] && gh api -X DELETE "repos/$GH_REPO/releases/assets/$old"
  curl -sSf -X POST -H "Authorization: Bearer $GH_TOKEN" -H "Content-Type: application/octet-stream" \
    --data-binary @"$f" "$upload?name=$(python3 -c 'import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1]))' "$n")" >/dev/null
  echo "yüklendi: $n"
done
