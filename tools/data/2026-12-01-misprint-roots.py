#!/usr/bin/env python3
"""2026-12-01: a misprint is no second root.

Reads lexicon.db and books.db read-only and writes the SQL fix, a TSV of every row it looked at and a TSV of the doubtful
ones with their reason, and prints the counts. Standard library only; deterministic (same dbs, same output).

    python3 -I tools/data/2026-12-01-misprint-roots.py LEXICON_DB BOOKS_DB OUT_SQL OUT_LOOKED_TSV OUT_DOUBTFUL_TSV

A word is under two roots only where the books list it under both, and a derivative row the db flags as a misprint
(تصحيف: `misprint`, with its `correct` form) is no such listing. So a two-roots placement (a word_roots row with
exception = 1) whose rows, the item's rows of that form, are all misprints is removed:
- the word stays under its other items: the placement's word_roots row goes; a form left under one item is no longer
  an exception (exception 0, no proof), one left under two or more keeps theirs;
- the misprint's row stays under its item as stored, with its misprint flag, without the two-roots one
  (derivatives.exception is its (form, item)'s word_roots.exception, 0 when the pair has none);
- the same_spelling links joining the misprint's rows to the form's other rows go (the build links an exception form's
  rows, one link for each two of its items).
A placement with a row that is no misprint (4) is a listing: it stays, looked at by hand. A placement is doubtful, and
stays as stored, when the misprint is not plain from the row's note, its correct form and its page:
- no other item of the form has a row that is no misprint (the word would be left under no root);
- a row with no correct form, or whose note does not say misprint, doubts it (تصحيف؟) or does not name the correct form;
- a bare row whose letters are the correct form's: as stored it misprints nothing (the misprint is a vowelling);
- no attestation of a row writes the form as a word at its place, nor does the placement's proof quote on its page;
- read by hand (HAND below): the note or the page shows a listing beside the misprint.
"""
import collections
import hashlib
import json
import re
import sqlite3
import sys
import unicodedata

# the build's misprint wording (the lexicon's build: scripts/lexicon/build.py MISPRINT)
MISPRINT = re.compile(r'misprint|misprinted|تصحيف|printed (?:with|so|without|for)', re.I)
# the attached particles a word may carry on the page (tools/data/2026-11-30-attached-particles.py COMBOS)
PARTICLES = ('', 'و', 'ف', 'ب', 'ل', 'ك', 'وب', 'ول', 'وك', 'فب', 'فل', 'فك')
# read by hand: the note or the page shows that the row is also a listing, or that the page writes no misprint
HAND = {
    43433: 'the note reads Jamhara\'s and Sihah\'s «بذا» as the masdar بذًّا, a listing of this root; only Bihar\'s is '
           'the misprint',
    861781: 'the page writes a word, not a misprint («وغَلَتِ القِدْرُ تغلي غَلْياً», Jamhara 2/962): the correct form '
            'is the form without its و',
}


def is_mark(c):
    """the build's marks and the tatweel (crates/sibawayh-db/src/text.rs is_mark)"""
    o = ord(c)
    return (0x0610 <= o <= 0x061A or 0x064B <= o <= 0x065F or o == 0x0670 or 0x06D6 <= o <= 0x06ED
            or 0x08D3 <= o <= 0x08FF or o == 0x0640)


def strip(s):
    return ''.join(c for c in unicodedata.normalize('NFC', s or '') if not is_mark(c))


def is_letter(c):
    return unicodedata.category(c).startswith('L')


def written_at(text, start, end, form):
    """the page writes the form as a word at [start, end): its letters, nothing of a word before (but an attached
    particle, و ف then ب ل ك: «ورفيع») or after it"""
    if start is None or strip(text[start:end]) != strip(form):
        return False
    i = start
    while i > 0 and (is_letter(text[i - 1]) or is_mark(text[i - 1])):
        i -= 1
    if strip(text[i:start]) not in PARTICLES:
        return False
    j = end
    while j < len(text) and is_mark(text[j]):
        j += 1
    return j == len(text) or not is_letter(text[j])


def written_in(text, form):
    """the form's letters as a word (or words) somewhere in text, marks off on both sides, an attached particle allowed"""
    bare = strip(form)
    particle = '|'.join(p for p in PARTICLES if p)
    return bare != '' and re.search(rf'(?<!\w)(?:{particle})?{re.escape(bare)}(?!\w)', strip(text)) is not None


def sha256(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for block in iter(lambda: f.read(1 << 20), b''):
            h.update(block)
    return h.hexdigest()


def main(lex_path, books_path, out_sql, out_looked, out_doubtful):
    con = sqlite3.connect(f'file:{lex_path}?mode=ro&immutable=1', uri=True)
    con.row_factory = sqlite3.Row
    pages = sqlite3.connect(f'file:{books_path}?mode=ro&immutable=1', uri=True)
    items = {r['id']: r['display'] for r in con.execute('SELECT id, display FROM items')}
    book_id = {r['name']: r['id'] for r in con.execute('SELECT id, name FROM books')}
    book_name = {v: k for k, v in book_id.items()}
    placements = collections.defaultdict(dict)  # form -> item -> proof
    for r in con.execute('SELECT form, item, proof FROM word_roots WHERE exception = 1 ORDER BY form, item'):
        placements[r['form']][r['item']] = json.loads(r['proof'])
    rows = collections.defaultdict(list)  # (form, item) -> rows
    for r in con.execute('SELECT id, form, item, misprint, correct, note, resolved, exception FROM derivatives '
                         'WHERE form IN (SELECT form FROM word_roots WHERE exception = 1) ORDER BY id'):
        rows[(r['form'], r['item'])].append(dict(r))

    def text(book, page):
        got = pages.execute('SELECT text FROM pages WHERE book = ? AND page_id = ?', (book, page)).fetchone()
        return got[0] if got else None

    looked, verdicts = [], {}  # verdicts: (form, item) -> ('fix' | 'doubtful' | 'mixed', reasons)
    for form in sorted(placements):
        its = placements[form]
        kind = {i: ('mis' if all(r['misprint'] for r in rows[(form, i)]) else
                    'mixed' if any(r['misprint'] for r in rows[(form, i)]) else 'real') for i in its}
        for item in sorted(its):
            if kind[item] == 'real':
                continue
            if kind[item] == 'mixed':
                verdicts[(form, item)] = ('mixed', ['a row of this item is no misprint: the books list it here'])
                continue
            reasons = []
            if not any(kind[j] != 'mis' for j in its if j != item):
                reasons.append('no other item lists the form but by misprint rows: it would be left under no root')
            proof = its[item]
            for r in rows[(form, item)]:
                note, correct = r['note'] or '', r['correct']
                why = []
                if correct is None:
                    why.append('no correct form (correct is NULL)')
                if not MISPRINT.search(note):
                    why.append('the note does not say misprint')
                elif 'تصحيف؟' in note:
                    why.append('the note doubts the misprint (تصحيف؟)')
                if correct is not None and strip(correct) not in strip(note):
                    why.append('the note does not name the correct form')
                if correct is not None and strip(form) == strip(correct) == form:
                    why.append('a bare form with the correct form\'s letters: as stored it misprints nothing')
                atts = con.execute('SELECT book, page, start_cp, end_cp FROM attestations WHERE derivative = ? '
                                   'ORDER BY id', (r['id'],)).fetchall()
                r['page'] = 'at its place' if any(written_at(text(b, p) or '', s, e, form) for b, p, s, e in atts) \
                    else ''
                if not r['page'] and proof.get('book') in book_id:
                    t = text(book_id[proof['book']], proof['page'])
                    quote = proof.get('quote') or ''
                    if t is not None and written_in(quote, form) and written_in(t, quote):
                        r['page'] = 'in the proof\'s quote'
                if not r['page']:
                    why.append('no page writes the form as a word at the row\'s place, nor in the proof\'s quote')
                if r['id'] in HAND:
                    why.append(HAND[r['id']])
                reasons += [f'row {r["id"]}: {w}' for w in why]
                r['pages'] = ','.join(f'{book_name[b]}:{p}' for b, p, _, _ in atts)
            verdicts[(form, item)] = ('doubtful' if reasons else 'fix', reasons)

    fixes = sorted(k for k, (v, _) in verdicts.items() if v == 'fix')
    fixed_rows = [r['id'] for k in fixes for r in rows[k]]
    summary = counts(con, placements, rows, verdicts, fixes)
    print('\n'.join(summary))
    write_tsv(out_looked, out_doubtful, placements, rows, items, verdicts)
    write_sql(out_sql, sha256(lex_path), con, rows, fixes, fixed_rows, summary)


def counts(con, placements, rows, verdicts, fixes):
    """the counts before and after, computed here; the check after applying compares them with the db"""
    by = collections.Counter(v for v, _ in verdicts.values())
    fixed = set(fixes)
    left = {}
    for form, its in placements.items():
        if any((form, i) in fixed for i in its):
            left[form] = [i for i in its if (form, i) not in fixed]
    one = sum(1 for its in left.values() if len(its) == 1)
    fixed_ids = {r['id'] for k in fixes for r in rows[k]}
    links = con.execute("SELECT count(*) FROM links WHERE kind = 'same_spelling' AND (from_derivative IN "
                        f"({','.join(map(str, fixed_ids))}) OR to_derivative IN ({','.join(map(str, fixed_ids))}))"
                        ).fetchone()[0]
    exc_rows = sum(1 for form, its in left.items() for i in placements[form]
                   for r in rows[(form, i)] if r['exception'] and (len(its) == 1 or (form, i) in fixed))
    wr, wr_exc = con.execute('SELECT count(*), sum(exception) FROM word_roots').fetchone()
    d_exc = con.execute('SELECT sum(exception) FROM derivatives').fetchone()[0]
    same = con.execute("SELECT count(*) FROM links WHERE kind = 'same_spelling'").fetchone()[0]
    exc_forms = con.execute('SELECT count(DISTINCT form) FROM word_roots WHERE exception = 1').fetchone()[0]
    reasons = collections.Counter(w.split(': ', 1)[1] if w.startswith('row ') else w
                                  for v, ws in verdicts.values() if v == 'doubtful' for w in ws)
    out = [f'placements whose rows are all misprints: {by["fix"] + by["doubtful"]} ({by["fix"]} fixed, '
           f'{by["doubtful"]} doubtful, left as stored); with a misprint row and a row that is none: {by["mixed"]} '
           '(stay)',
           f'forms fixed: {len(left)}, of them left under one item {one}, under two or more {len(left) - one}',
           f'rows of the fixed placements: {len(fixed_ids)}']
    out += [f'doubtful {n}: {w}' for w, n in sorted(reasons.items(), key=lambda x: (-x[1], x[0]))]
    out += [f'word_roots {wr} -> {wr - len(fixes)}; exception rows {wr_exc} -> {wr_exc - len(fixes) - one}; '
            f'exception forms {exc_forms} -> {exc_forms - one}',
            f'derivatives.exception {d_exc} -> {d_exc - exc_rows}',
            f'same_spelling links {same} -> {same - links}; the other tables keep their rows']
    return out


def write_tsv(out_looked, out_doubtful, placements, rows, items, verdicts):
    head = 'id\tform\titem\tdisplay\tmisprint\tcorrect\tverdict\tother_items\tproof\tpages\tpage_writes_it\treason\tnote\n'
    with open(out_looked, 'w', encoding='utf-8') as f, open(out_doubtful, 'w', encoding='utf-8') as g:
        f.write(head)
        g.write(head)
        for (form, item), (verdict, reasons) in sorted(verdicts.items()):
            p = placements[form][item]
            others = ' '.join(f'{items[i]}:{i}' for i in sorted(placements[form]) if i != item)
            for r in rows[(form, item)]:
                own = [w.split(': ', 1)[1] for w in reasons if w.startswith(f'row {r["id"]}: ')]
                why = '; '.join(own + [w for w in reasons if not w.startswith('row ')])
                line = (f'{r["id"]}\t{form}\t{item}\t{items[item]}\t{r["misprint"]}\t{r["correct"] or ""}\t{verdict}\t'
                        f'{others}\t{p.get("book")}:{p.get("page")}\t{r.get("pages", "")}\t{r.get("page", "")}\t{why}\t'
                        f'{(r["note"] or "").replace(chr(9), " ").replace(chr(10), " ")}\n')
                f.write(line)
                if verdict == 'doubtful':
                    g.write(line)


def write_sql(path, sha, con, rows, fixes, fixed_rows, summary):
    n_rows, n_wr = con.execute('SELECT (SELECT count(*) FROM derivatives), (SELECT count(*) FROM word_roots)').fetchone()
    f_len = sum(len(r['form']) for k in fixes for r in rows[k])
    ok = 'AND (SELECT ok FROM base)'
    out = [
        '-- The misprint fix: a misprint is no second root. A word is under two roots only where the',
        '-- books list it under both; a derivative row the db flags as a misprint (تصحيف) is no such listing.',
        f'-- Base: lexicon.db sha256 {sha} (data/SOURCE.md, 2026-11-30).',
        '-- Generated by tools/data/2026-12-01-misprint-roots.py, whose docstring holds the rule; it also lists every row',
        '-- it looked at, and the doubtful ones with their reason. They are left as they are.',
    ] + [f'-- {line}' for line in summary] + [
        '-- mis: the rows of the placements fixed, every row of their item and form, all misprints. Their placement',
        '--   (word_roots of their form and item) goes; a form left under one item is no longer an exception; each row',
        '--   of the forms takes its form and item\'s exception (0 with none); the same_spelling links of the rows go.',
        '-- Once, on the base db only: a guard checks the row counts and the fixed rows; on another db, or a second',
        '-- time, nothing changes. Apply: sqlite3 lexicon.db < this file',
        'PRAGMA foreign_keys = ON;',
        'BEGIN IMMEDIATE;',
        'CREATE TEMP TABLE mis(id INTEGER PRIMARY KEY) STRICT;',
        'INSERT INTO mis VALUES ' + ','.join(f'({i})' for i in sorted(fixed_rows)) + ';',
        'CREATE TEMP TABLE base(ok INTEGER NOT NULL CHECK (ok = 1)) STRICT;',
        'INSERT INTO base SELECT',
        f'  (SELECT count(*) FROM derivatives) = {n_rows} AND (SELECT count(*) FROM word_roots) = {n_wr}',
        f"  AND (SELECT count(*) || ':' || sum(length(d.form)) || ':' || sum(d.misprint) || ':' || sum(d.exception)",
        f"       FROM mis JOIN derivatives d USING (id)) = '{len(fixed_rows)}:{f_len}:{len(fixed_rows)}:{len(fixed_rows)}'",
        '  -- every row of their item and form is in mis, and their placements are exceptions',
        '  AND (SELECT count(*) FROM derivatives d WHERE (d.form, d.item) IN',
        f'       (SELECT form, item FROM mis JOIN derivatives USING (id))) = {len(fixed_rows)}',
        '  AND (SELECT count(*) FROM word_roots w WHERE w.exception = 1 AND (w.form, w.item) IN',
        f'       (SELECT form, item FROM mis JOIN derivatives USING (id))) = {len(fixes)};',
        'CREATE TEMP TABLE fix(form TEXT NOT NULL, item INTEGER NOT NULL, PRIMARY KEY (form, item)) STRICT, WITHOUT ROWID;',
        'INSERT INTO fix SELECT DISTINCT d.form, d.item FROM mis JOIN derivatives d USING (id) WHERE (SELECT ok FROM base);',
        '-- the same_spelling links of the misprints\' rows',
        "DELETE FROM links WHERE kind = 'same_spelling'",
        f'  AND (from_derivative IN (SELECT id FROM mis) OR to_derivative IN (SELECT id FROM mis)) {ok};',
        '-- word_roots: the placement goes; a form left under one item is no longer an exception',
        f'DELETE FROM word_roots WHERE (form, item) IN (SELECT form, item FROM fix) {ok};',
        'UPDATE word_roots SET exception = 0, proof = NULL WHERE exception = 1 AND form IN (SELECT form FROM fix)',
        f'  AND (SELECT count(*) FROM word_roots w WHERE w.form = word_roots.form) = 1 {ok};',
        '-- derivatives.exception: the row\'s form and item\'s word_roots.exception, 0 with none',
        'UPDATE derivatives SET exception = coalesce((SELECT w.exception FROM word_roots w',
        '                                             WHERE w.form = derivatives.form AND w.item = derivatives.item), 0)',
        '  WHERE form IN (SELECT form FROM fix) AND exception IS NOT coalesce((SELECT w.exception FROM word_roots w',
        f'                                             WHERE w.form = derivatives.form AND w.item = derivatives.item), 0) {ok};',
        'COMMIT;',
    ]
    with open(path, 'w', encoding='utf-8') as f:
        f.write('\n'.join(out) + '\n')


if __name__ == '__main__':
    main(*sys.argv[1:6])
