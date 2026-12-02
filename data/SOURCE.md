# The data

`lexicon.db` and `books.db` are built by a separate project and copied here as they are. They are not in git. Check a
copy from the repo's root with `sha256sum -c data/SOURCE.md`, which reads the two lines below (and warns about the
other lines). lexicon.db is 623,144,960 bytes, books.db 696,684,544.

    7b55dfb6e56edd09eb5248f145093b1f2cf4c0e5ada4d9275dc81499f80e39a9  data/lexicon.db
    2d73d3cc463da617a88dbc1293ba28ac2b35c2938d43c49b75808e48320bb257  data/books.db

lexicon.db has one fix applied on top of its build: `tools/data/2026-12-01-misprint-roots.sql`, made by the script
next to it. A misprinted form no longer counts as a second root: 99 of the 127 placements that rest only on misprints
are removed, and the 28 doubtful ones are kept. The other scripts in `tools/data/` are earlier fixes, which the build
now makes itself.

books.db holds 38 books, 85,031 pages: the 27 lexicons and 11 books on the rare words of the Quran and hadith.
