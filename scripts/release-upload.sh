#!/usr/bin/env bash
# Dosyaları RELEASE_ID numaralı GitHub sürümüne yükler (aynı adlı eski dosyayı değiştirir).
# Dosya adlarındaki boşluklar "_" olur. Gerekli: GH_TOKEN, GH_REPO, RELEASE_ID.
set -euo pipefail
: "${RELEASE_ID:?RELEASE_ID gerekli}"
upload=$(gh api "repos/$GH_REPO/releases/$RELEASE_ID" --jq '.upload_url' | sed 's/{.*}//')
for f in "$@"; do
  n=$(basename "$f" | sed 's/ /_/g')
  old=$(gh api "repos/$GH_REPO/releases/$RELEASE_ID/assets?per_page=100" --jq ".[] | select(.name == \"$n\") | .id")
  [ -n "$old" ] && gh api -X DELETE "repos/$GH_REPO/releases/assets/$old"
  for try in 1 2 3; do
    if curl -sSf -X POST -H "Authorization: Bearer $GH_TOKEN" -H "Content-Type: application/octet-stream" \
      --data-binary @"$f" "$upload?name=$(python3 -c 'import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1]))' "$n")" >/dev/null; then
      echo "yüklendi: $n"
      continue 2
    fi
    echo "yükleme başarısız ($try/3): $n"
    sleep $((try * 10))
    # yarım kalan yükleme "starter" durumunda kalabilir; silip yeniden dene
    old=$(gh api "repos/$GH_REPO/releases/$RELEASE_ID/assets?per_page=100" --jq ".[] | select(.name == \"$n\") | .id")
    [ -n "$old" ] && gh api -X DELETE "repos/$GH_REPO/releases/assets/$old"
  done
  echo "yüklenemedi: $n" >&2
  exit 1
done
