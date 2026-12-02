#!/usr/bin/env bash
# Cuts the committed test db (testdata/lexicon.db, testdata/books.db) from the real dbs in data/: the items the
# tests name (كتب، قول، روح، ريح، فتح، أبو، حوج، بصم، إذا، ج ف ق) and يرر (its root meaning in six books,
# Maqāyīs not the earliest: the lead), with every row that hangs on them,
# the rows their links and attestations point to, the pages their quotes are on (with the pages before and after), and
# a few Lisān pages that use تحتاج (stage two) and one of a gharib book; ورد (a meaning recorded on وارد and on وارِدُ); and for the links
# the noun أدف (links on its rows), أبك (a link on the root itself) and أثث (a link to a misprinted row); for the word opened نور
# (rows sharing a UUID and a form: النُّور; نُورٌ with no meaning but its pages) and كثع (كَثْعَاءُ: no meaning, no
# link, no page); for a word with nothing the particle لا (no meaning, no link: its entries are its references, their first pages
# with ج ف ق's). Rows are copied verbatim;
# the schema is the real one.
# Usage: tools/cut-test-db.sh [data dir] [out dir]
set -euo pipefail
src=$(realpath "${1:-data}")
out=$(realpath -m "${2:-testdata}")
mkdir -p "$out"
rm -f "$out/lexicon.db" "$out/books.db"

# the schema of a db, tables first (the FTS shadow tables come with their virtual table), then the indexes
schema() {
  sqlite3 -readonly "file:$1?immutable=1" \
    "SELECT sql || ';' FROM sqlite_schema WHERE type = '$2' AND sql IS NOT NULL AND name NOT LIKE 'sqlite_%'
       AND name NOT GLOB '*_fts_*' ORDER BY rowid"
}

{
  schema "$src/lexicon.db" table
  cat <<SQL
ATTACH 'file:$src/lexicon.db?mode=ro&immutable=1' AS s;
BEGIN;
CREATE TEMP TABLE i0 AS SELECT id FROM s.items WHERE (grp, display) IN (VALUES ('root', 'كتب'), ('root', 'قول'),
  ('root', 'روح'), ('root', 'ريح'), ('root', 'فتح'), ('root', 'أبو'), ('root', 'حوج'), ('noun', 'بصم'),
  ('particle', 'إذا'), ('unused', 'ج ف ق'), ('root', 'يرر'), ('root', 'ورد'), ('noun', 'أدف'), ('root', 'أبك'),
  ('root', 'أثث'), ('root', 'نور'), ('root', 'كثع'), ('particle', 'لا'));
CREATE TEMP TABLE d0 AS SELECT id FROM s.derivatives WHERE item IN (SELECT id FROM i0);
CREATE TEMP TABLE a0 AS SELECT id FROM s.attestations WHERE item IN (SELECT id FROM i0) OR derivative IN (SELECT id FROM d0);
CREATE TEMP TABLE m0 AS SELECT id FROM s.meanings WHERE item IN (SELECT id FROM i0) OR derivative IN (SELECT id FROM d0)
  OR attestation IN (SELECT id FROM a0);
CREATE TEMP TABLE l0 AS SELECT id FROM s.links WHERE from_item IN (SELECT id FROM i0)
  OR from_derivative IN (SELECT id FROM d0) OR from_attestation IN (SELECT id FROM a0);
-- what the rows point to: the derivatives and items of the links' targets and of the attestations
CREATE TEMP TABLE d1 AS SELECT id FROM d0 UNION SELECT to_derivative FROM s.links WHERE id IN (SELECT id FROM l0)
  AND to_derivative IS NOT NULL UNION SELECT derivative FROM s.attestations WHERE id IN (SELECT id FROM a0)
  AND derivative IS NOT NULL;
CREATE TEMP TABLE i1 AS SELECT id FROM i0 UNION SELECT item FROM s.derivatives WHERE id IN (SELECT id FROM d1)
  UNION SELECT to_item FROM s.links WHERE id IN (SELECT id FROM l0) AND to_item IS NOT NULL
  UNION SELECT item FROM s.attestations WHERE id IN (SELECT id FROM a0)
  UNION SELECT form_of FROM s.items WHERE id IN (SELECT id FROM i0) AND form_of IS NOT NULL;
INSERT INTO books SELECT * FROM s.books;
INSERT INTO items SELECT * FROM s.items WHERE id IN (SELECT id FROM i1) ORDER BY id;
INSERT INTO variants SELECT * FROM s.variants WHERE item IN (SELECT id FROM i0);
INSERT INTO entries SELECT * FROM s.entries WHERE item IN (SELECT id FROM i0)
  OR id IN (SELECT entry FROM s.attestations WHERE id IN (SELECT id FROM a0)) ORDER BY id;
INSERT INTO derivatives SELECT * FROM s.derivatives WHERE id IN (SELECT id FROM d1) ORDER BY id;
INSERT INTO word_roots SELECT * FROM s.word_roots WHERE item IN (SELECT id FROM i0);
INSERT INTO attestations SELECT * FROM s.attestations WHERE id IN (SELECT id FROM a0) ORDER BY id;
INSERT INTO meanings SELECT * FROM s.meanings WHERE id IN (SELECT id FROM m0) ORDER BY id;
INSERT INTO links SELECT * FROM s.links WHERE id IN (SELECT id FROM l0) ORDER BY id;
INSERT INTO cites SELECT * FROM s.cites WHERE meaning IN (SELECT id FROM m0) OR link IN (SELECT id FROM l0)
  OR derivative IN (SELECT id FROM d1) ORDER BY id;
COMMIT;
DETACH s;
SQL
  schema "$src/lexicon.db" index
  cat <<SQL
INSERT INTO meanings_fts(meanings_fts) VALUES ('rebuild');
PRAGMA user_version = $(sqlite3 -readonly "file:$src/lexicon.db?immutable=1" "PRAGMA user_version");
PRAGMA application_id = $(sqlite3 -readonly "file:$src/lexicon.db?immutable=1" "PRAGMA application_id");
ANALYZE;
VACUUM;
SQL
} | sqlite3 -bail "$out/lexicon.db"

{
  schema "$src/books.db" table
  cat <<SQL
ATTACH 'file:$src/books.db?mode=ro&immutable=1' AS s;
ATTACH 'file:$out/lexicon.db?mode=ro' AS l;
BEGIN;
CREATE TEMP TABLE q(book INTEGER, page_id INTEGER, PRIMARY KEY(book, page_id)) WITHOUT ROWID;
-- every page a quote starts or ends on
INSERT OR IGNORE INTO q SELECT book, page FROM l.meanings UNION SELECT book, end_page FROM l.meanings
  UNION SELECT book, page FROM l.cites UNION SELECT book, end_page FROM l.cites
  UNION SELECT book, page FROM l.links WHERE page IS NOT NULL UNION SELECT book, end_page FROM l.links WHERE end_page IS NOT NULL
  UNION SELECT book, page FROM l.attestations;
-- the first page of each entry shown as a reference: ج ف ق's and لا's
INSERT OR IGNORE INTO q SELECT e.book, e.first_page FROM l.entries e JOIN l.items i ON i.id = e.item
  WHERE (i.grp, i.display) IN (VALUES ('unused', 'ج ف ق'), ('particle', 'لا'));
-- a few pages of Lisān using تحتاج, a word the lexicon does not explain (stage two)
INSERT OR IGNORE INTO q SELECT p.book, p.page_id FROM s.pages_fts f JOIN s.pages p ON p.rowid_ = f.rowid
  WHERE pages_fts MATCH '"تحتاج"' AND p.book = (SELECT id FROM s.books WHERE name = 'lisan') ORDER BY p.ord LIMIT 5;
-- and one of a gharib book (kind quran-hadith), which the app does not show
INSERT OR IGNORE INTO q SELECT p.book, p.page_id FROM s.pages_fts f JOIN s.pages p ON p.rowid_ = f.rowid
  WHERE pages_fts MATCH '"تحتاج"' AND p.book IN (SELECT id FROM s.books WHERE kind = 'quran-hadith') ORDER BY p.rowid_
  LIMIT 1;
-- the pages before and after the root meanings' pages, to turn
CREATE TEMP TABLE o AS SELECT p.book, p.ord FROM s.pages p JOIN q USING (book, page_id);
CREATE TEMP TABLE t AS SELECT p.book, p.ord FROM s.pages p
  JOIN (SELECT book, page AS page_id FROM l.meanings WHERE item IS NOT NULL) USING (book, page_id);
INSERT INTO books SELECT * FROM s.books;
INSERT INTO pages SELECT * FROM s.pages WHERE (book, ord) IN (SELECT book, ord FROM o UNION SELECT book, ord - 1 FROM t
  UNION SELECT book, ord + 1 FROM t) ORDER BY book, page_id;
INSERT INTO toc SELECT * FROM s.toc WHERE (book, page_id) IN (SELECT book, page_id FROM pages);
COMMIT;
DETACH s;
DETACH l;
SQL
  schema "$src/books.db" index
  cat <<SQL
INSERT INTO pages_fts(pages_fts) VALUES ('rebuild');
PRAGMA user_version = $(sqlite3 -readonly "file:$src/books.db?immutable=1" "PRAGMA user_version");
PRAGMA application_id = $(sqlite3 -readonly "file:$src/books.db?immutable=1" "PRAGMA application_id");
ANALYZE;
VACUUM;
SQL
} | sqlite3 -bail "$out/books.db"

ls -l "$out"
