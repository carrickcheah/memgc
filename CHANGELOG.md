# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## v0.1.0 (planned) — Renamed to memgc

- **BREAKING**: Crate, package, and Python module renamed from `agentgc` to `memgc`
- Old names (`agentgc` on PyPI, npm, crates.io) deprecated; install via `uv add memgc` / `cargo add memgc` / `npm install memgc` instead.
- Schema unchanged. Migration: just upgrade dependencies to memgc.
