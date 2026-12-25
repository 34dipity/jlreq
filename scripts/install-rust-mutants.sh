#!/bin/sh
# SPDX-FileCopyrightText: 2026 jlreq contributors
#
# SPDX-License-Identifier: MIT OR Apache-2.0

set -eu

exec cargo install --locked --force \
  --git https://github.com/34dipity/njutest \
  --rev f0084f1254dcfb1d0f6357a3a181a365609c7415 \
  rust-mutants-cli
