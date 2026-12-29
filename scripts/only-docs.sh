#!/bin/sh
# Reads file names, one per line. Ends well only when every one of them is a document, which no build or test reads.
# What is not on this list counts as code, so a new kind of file is never skipped by accident.
set -eu
names=$(cat)
[ -n "$names" ] || exit 1
! printf '%s\n' "$names" | grep -qvE '^(docs/.+|[^/]+\.md|\.github/ISSUE_TEMPLATE/.+|\.github/pull_request_template\.md)$'
