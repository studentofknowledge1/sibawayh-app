# Changelog

Each version's changes. A release's notes on GitHub are its section here.

## 1.0.2 — 2026-12-04

- **One app at a time.** Opening the app while it is already open now brings its window forward. Before, a second copy started alongside the first; on Windows it then stopped with «تعذّر تجهيز البيانات» (os error 32: the data's files in use), most often when the app was opened twice during its first start.
- **Under the hood.** A dependency withdrawn from crates.io (pin-project-lite 0.2.18) replaced by its next version; the tests brought up to date with the tree's order since 1.0.1.

## 1.0.1 — 2026-12-03

- **Your search first in the tree.** Opening a root, the words you searched for come first, then the others; each group with the most meanings first.

## 1.0.0 — 2026-12-02

- The first release: the lexicons, word to root, each meaning with its quotes, book and page; 38 books; Windows, macOS and Linux.
