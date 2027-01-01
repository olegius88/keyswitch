#!/usr/bin/env bash
# Sends the files of a published release to VirusTotal and writes the links to the reports at the end of its notes.
#
#   GITHUB_REPOSITORY=olegius88/keyswitch VT_API_KEY=<key> packaging/virustotal.sh <tag>
#
# The files are the ones SHA256SUMS of the release names, and a link is made of the sum: it opens the report on that very
# file. A file VirusTotal knows is not sent again. A release publishes the files of its candidate byte for byte, so the
# reports made for the candidate are its reports too, and only the notes are left to write.
#
# Run again, it writes the links anew in place of the old ones. When a file has no report and cannot be sent, the notes stay
# as they are. A file is sent in one request, which VirusTotal takes up to 32 MB; the files of a release are half of that.
set -euo pipefail

tag="${1:?the tag of a release}"
repository="${GITHUB_REPOSITORY:?}"
key="${VT_API_KEY:?the key of a VirusTotal account}"
api="https://www.virustotal.com/api/v3/files"
heading="## VirusTotal"
# A free key is good for four requests a minute.
pause_seconds=16

folder="$(mktemp -d)"
trap 'rm -rf -- "$folder"' EXIT

# Prints the status of the answer and leaves its text in the folder.
ask() {
    sleep "$pause_seconds"
    curl --silent --show-error --retry 3 --retry-delay 60 --max-time 600 --header "x-apikey: $key" \
        --output "$folder/answer" --write-out '%{http_code}' "$@"
}

gh release download "$tag" --repo "$repository" --dir "$folder" --pattern SHA256SUMS
links=""
while read -r sum name; do
    status="$(ask "$api/$sum")"
    if [[ "$status" == 404 ]]; then
        gh release download "$tag" --repo "$repository" --dir "$folder" --pattern "$name"
        status="$(ask --form "file=@$folder/$name" "$api")"
        rm -- "$folder/$name"
    fi
    # 409 is the answer about a file sent a moment ago, whose first report is not ready yet.
    if [[ "$status" != 200 && "$status" != 409 ]]; then
        printf 'VirusTotal answered %s about %s:\n' "$status" "$name" >&2
        cat -- "$folder/answer" >&2
        exit 1
    fi
    printf '%s: %s\n' "$name" "$status"
    links+="- [\`$name\`](https://www.virustotal.com/gui/file/$sum)"$'\n'
done < "$folder/SHA256SUMS"

notes="$(gh release view "$tag" --repo "$repository" --json body --jq .body)"
printf '%s\n\n%s\n\n%s' "${notes%%$'\n\n'"$heading"$'\n'*}" "$heading" "$links" > "$folder/notes.md"
gh release edit "$tag" --repo "$repository" --notes-file "$folder/notes.md"
