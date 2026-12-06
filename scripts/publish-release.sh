#!/usr/bin/env bash
set -euo pipefail

tag="$(node scripts/release-version.mjs --tag)"
version="${tag#v}"
expected=(
  "CFDeck-$version-android-arm64-v8a.apk"
  "CFDeck-$version-macos-arm64.dmg"
  "CFDeck-$version-windows-x64.exe"
  "CFDeck-$version-windows-x64.msi"
)
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
for file in "${expected[@]}"; do
  [[ -s "dist-release/$file" ]] || { echo "::error::Missing installer $file"; exit 1; }
done
shopt -s nullglob dotglob
assets=(dist-release/*)
[[ "${#assets[@]}" -eq "${#expected[@]}" ]] || { echo "::error::Unexpected artifacts in the release set."; exit 1; }
(
  cd dist-release
  sha256sum "${expected[@]}" > SHA256SUMS
  sha256sum --check SHA256SUMS
)

awk -v heading="## [$version]" '
  index($0, heading) == 1 && (length($0) == length(heading) || substr($0, length(heading) + 1, 1) == " ") { entry = 1; next }
  entry && /^## / { exit }
  entry { print }
' CHANGELOG.md > "$work/changes.md"
grep -q '[[:alnum:]]' "$work/changes.md" || { echo "::error::Missing CHANGELOG.md entry for $tag."; exit 1; }
release_marker="<!-- cfdeck-release:$GITHUB_SHA -->"
printf '%s\n\n' "$release_marker" > "$work/notes.md"
cat "$work/changes.md" >> "$work/notes.md"
printf '\n\n%s\n' 'Installers: macOS Apple Silicon (ad-hoc signed, not notarized), Windows 11 x64 (unsigned), and Android arm64-v8a (signed with the CFDeck project key). You may see an OS warning on first install. Compare SHA256SUMS after downloading.' >> "$work/notes.md"

if [[ "${1:-}" == '--prepare' ]]; then
  cat "$work/notes.md"
  exit 0
fi

verify_pushed_tag() {
  [[ "$(gh api "repos/$GITHUB_REPOSITORY/commits/$tag" --jq '.sha')" == "$(git rev-parse HEAD)" ]] || {
    echo "::error::The remote release tag does not resolve to the built commit."
    exit 1
  }
}

verify_pushed_tag
if ! gh release view "$tag" --json databaseId,isDraft,body > "$work/release.json"; then
  gh release create "$tag" --verify-tag --draft --title "CFDeck $tag" --notes-file "$work/notes.md"
  gh release view "$tag" --json databaseId,isDraft,body > "$work/release.json"
fi
jq -e --arg marker "$release_marker" '.body | contains($marker)' "$work/release.json" >/dev/null
release_id="$(jq -er '.databaseId' "$work/release.json")"
if jq -e '.isDraft' "$work/release.json" >/dev/null; then
  gh release upload "$tag" dist-release/{CFDeck-*,SHA256SUMS} --clobber
fi
gh api --paginate --slurp "repos/$GITHUB_REPOSITORY/releases/$release_id/assets" > "$work/assets.json"
jq -r 'flatten | .[] | "\(.digest)  \(.name)"' "$work/assets.json" | LC_ALL=C sort > "$work/remote"
(
  cd dist-release
  sha256sum "${expected[@]}" SHA256SUMS | sed 's/^/sha256:/' | LC_ALL=C sort
) > "$work/local"
diff -u "$work/local" "$work/remote"

if jq -e '.isDraft' "$work/release.json" >/dev/null; then
  verify_pushed_tag
  gh release edit "$tag" --draft=false --latest
fi
gh release view "$tag" --json isDraft,tagName,url | jq -e --arg tag "$tag" 'select(.isDraft == false and .tagName == $tag) | .url'
