#!/bin/bash
# Regenerates desktop/licences/rust-crates.txt from the dependency graph of attic-app.
# Usage: desktop/scripts/licences.sh
# Needs cargo-about: cargo install cargo-about --locked --features cli
# The accepted licences below are the ones compatible with distributing a GPL-3.0-or-later app;
# cargo-about fails on a crate whose expression cannot be satisfied from that list, and reports
# crates with no licence at all.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TERM_COLOR=never

if ! command -v cargo-about >/dev/null 2>&1; then
  echo "cargo-about is not installed; run: cargo install cargo-about --locked --features cli" >&2
  exit 1
fi

tmp=$(mktemp -d "${TMPDIR:-/tmp}/attic-licences.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

cat >"$tmp/about.toml" <<'CONFIG'
accepted = [
    "MIT",
    "Apache-2.0",
    "Apache-2.0 WITH LLVM-exception",
    "BSD-3-Clause",
    "BSD-2-Clause",
    "ISC",
    "Zlib",
    "MPL-2.0",
    "Unicode-3.0",
    "Unlicense",
    "0BSD",
    "BSL-1.0",
    "CC0-1.0",
    "CDLA-Permissive-2.0",
    "OFL-1.1",
    "Ubuntu-font-1.0",
    "GPL-3.0-or-later",
    "LGPL-2.1-or-later",
]
CONFIG

cat >"$tmp/crates.hbs" <<'TEMPLATE'
Rust crates linked into Attic
=============================

Attic links every crate in the dependency graph of attic-app, on macOS, Windows and Linux.
Versions come from Cargo.lock; the licence expression comes from each crate's Cargo.toml. The full
text of every distinct licence follows once, with the SPDX id and the name cargo-about gave it.

Crates
------
{{#each crates}}
{{{package.name}}} {{{package.version}}} - {{{license}}}
{{/each}}

Licence texts
-------------
{{#each licenses}}
{{{name}}} ({{{id}}})
--------------------------------------------------------------------------------
{{{text}}}
--------------------------------------------------------------------------------

{{/each}}
TEMPLATE

if ! cargo about generate \
  --manifest-path crates/attic-app/Cargo.toml \
  --config "$tmp/about.toml" \
  --target x86_64-apple-darwin \
  --target x86_64-pc-windows-msvc \
  --target x86_64-unknown-linux-gnu \
  --locked \
  --fail \
  --output-file "$tmp/rust-crates.txt" \
  "$tmp/crates.hbs" 2>"$tmp/diagnostics"; then
  echo "cargo about generate failed:" >&2
  cat "$tmp/diagnostics" >&2
  exit 1
fi

if [ -s "$tmp/diagnostics" ]; then
  cat "$tmp/diagnostics" >&2
fi

if ! grep -q '^attic-app ' "$tmp/rust-crates.txt"; then
  echo "generated licence list has no attic-app entry" >&2
  exit 1
fi

mv "$tmp/rust-crates.txt" licences/rust-crates.txt
echo "Wrote licences/rust-crates.txt ($(awk '/^Crates$/{on=1; next} /^Licence texts$/{on=0} on && / - /{n++} END{print n+0}' licences/rust-crates.txt) crates)"

# Binary notices are maintained by hand: cargo-about only sees Rust crates. The Windows bundle
# copies licences/vcruntime-NOTICE.txt for the VC++ runtime DLLs copied by bundle-windows.ps1.
if [ ! -f licences/vcruntime-NOTICE.txt ]; then
  echo "missing licences/vcruntime-NOTICE.txt for the Windows VC++ runtime" >&2
  exit 1
fi
echo "Extra notice: licences/vcruntime-NOTICE.txt (Visual C++ 2022 runtime)"
