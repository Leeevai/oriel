#!/bin/sh
# Prints what the changelog says about a version, such as: packaging/notes.sh 1.2.3
#
# Release pages break lines where the text does, so every paragraph comes in one line.
# If the changelog says nothing about it, this fails.
set -eu
cd "$(dirname "$0")/.."

awk -v version="$1" '
    function flush() { if (line != "") print line; line = "" }
    /^## / { on = index($0, "[" version "]"); next }
    !on || /^\[[^]]*\]: / { next }
    /^$/ { flush(); if (some) print ""; next }
    /^(#|- )/ { flush() }
    { some = 1; sub(/^ +/, ""); line = line == "" ? $0 : line " " $0 }
    END { flush(); exit !some }
' CHANGELOG.md
