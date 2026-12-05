# Changelog

All notable changes to Spares are documented in this file.

Spares follows [Semantic Versioning](https://semver.org/) starting with `1.0.0`. Collection databases, account databases, note files, and config files remain forward-compatible across `1.x` releases via automatic SQLite migrations and forward-safe synced settings. The CLI's JSON output (`--json`) only gains fields across `1.x`; the HTTP API under `/api/` belongs to the web app its host serves, and may change in any release. A release whose notes say to update hosts and devices together (a new `SYNC_PROTOCOL_VERSION`, or a new cloze option that older versions can't render) needs every host and every CLI that syncs with it updated before they sync again; the web app updates with its host.

## [Unreleased]

What will be 1.0.0, the first release of Spares — a file-based spaced repetition system built for programmers. The README and the manual describe what it does. Nothing was released before it, so there is nothing to upgrade from.
