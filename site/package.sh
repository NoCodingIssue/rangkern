#!/bin/sh
set -eu

if [ "$#" -ne 1 ]; then
    printf '%s\n' 'Usage: sh site/package.sh <new-output-directory>' >&2
    exit 2
fi

case "$1" in
    /*) output=$1 ;;
    *) output="$PWD/$1" ;;
esac
cd "$(dirname "$0")/.."

mkdir -- "$output"
mkdir -p -- "$output/assets/branding" "$output/assets/readme"

install -m 0644 site/index.html site/landing.css site/landing.js site/sitemap.xml site/social-card.png site/googleb67dd1077ba5ec68.html "$output/"
install -m 0644 assets/branding/logo.svg assets/branding/logo-light.svg assets/branding/logo-dark.svg "$output/assets/branding/"
install -m 0644 assets/readme/hero.svg assets/readme/benchmark-latency.svg assets/readme/benchmark-mcp-wire.svg assets/readme/architecture.svg "$output/assets/readme/"
