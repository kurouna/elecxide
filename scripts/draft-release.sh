#!/bin/bash
# `scripts/package.py` の作ったものを、版のタグの下書きのリリースに付ける。`.github/workflows/package.yml` が呼ぶ。
#
#   GH_REPO=所有者/名前 bash scripts/draft-release.sh v0.1.0
set -euo pipefail
cd "$(dirname "$0")/.."
tag=$1
cd target/dist
# 名前には Cargo.toml の版が入る。タグと違えば、ここで無い
name=elecxide-${tag#v}
files=("$name-windows-x64-setup.exe" "$name-windows-x64.zip" "$name-macos-arm64.dmg" "$name-macos-x64.dmg"
  "$name-linux-x64.deb" "$name-linux-x64.AppImage" "$name-linux-arm64.deb" "$name-linux-arm64.AppImage")
for file in "${files[@]}"; do [ -f "$file" ] || { echo "$file is missing" >&2; exit 1; }; done
sha256sum "${files[@]}" | tee SHA256SUMS.txt
files+=(SHA256SUMS.txt)

# 下書きが 2 つできないように、あるかは一覧から調べる。タグの名前で引くと、下書きは見つからないことがある
all=$(gh api --paginate "repos/{owner}/{repo}/releases" --jq '.[] | [.tag_name, .draft] | @tsv')
state=$(TAG=$tag awk -F '\t' '$1 == ENVIRON["TAG"] { print $2 }' <<< "$all")
case $state in
  "") gh release create "$tag" --verify-tag --draft --title "$tag" --notes-file ../../.github/release-notes.md ;;
  true) echo "$tag: the draft is there; only its files are replaced" ;;
  *$'\n'*) echo "$tag has several releases or drafts; leave only one" >&2; exit 1 ;;
  # 使う人が落としたものと、後から食い違わせない
  *) echo "$tag is already published" >&2; exit 1 ;;
esac
# GitHub が一時的に断ることがある
for wait in 10 30 60 0; do
  gh release upload "$tag" --clobber "${files[@]}" && exit 0
  sleep "$wait"
done
exit 1
