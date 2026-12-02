#!/usr/bin/env python3
"""2026-11-30: a derivative row is the word itself, without an attached particle.

Reads lexicon.db read-only and writes the SQL fix, a TSV of every row it looked at (fixed, doubtful, with the
reason), and prints the counts. Standard library only; deterministic (same db, same output).

    python3 -I tools/data/2026-11-30-attached-particles.py LEXICON_DB OUT_SQL OUT_TSV

The rule, every signal of a row agreeing (when they do not, the row is doubtful and left as it is):
- the particles: و or ف, then ب ل or ك, at least one letter (و ف ب ل ك وب ول وك فب فل فك); after ل, a second ل
  is the article with its alif dropped (للمكتب = ل + المكتب) and the alif is written back. The word keeps its ال.
- the pattern (derivatives.pattern, the build's analysis of the word): it must leave the particle letters out, or
  write them as letters of its own before its template; a row with no pattern, or whose pattern does not fit its
  form, is doubtful.
- the item: what remains holds the item's radicals in order (a weak or hamza radical may be another weak or hamza
  letter), or is the bare form of another row of the item. A radical the particle letters could be (و of وعد, و
  and ك of وكل, ل of لبس) must be written in what remains: never strip a radical.
- doubtful too: a particle item's row with ب ل or ك (كما، لما، بلا: may be a compound); a row whose whole form is
  an item or a spelling of one (بأبأ، كأنّ، فذلك); a misprint row; a word another item already lists (word_roots
  allows that only with a proof); a merge that would lose a note, a resolution, a secondary or linked flag, or join
  a row to itself by a link.
Then the row merges into the item's row of exactly that form (harakat included): the one sharing a book with it,
else the lowest id; with no such row the lowest-id row of that form is renamed and the others merge into it.
The same_spelling links (each joins rows of one form under two items) then follow the forms, as the lexicon's
build makes them (cross-checked 2026-11-30): one whose two rows are no longer spelled the same goes, and of the links
joining the same two items' rows of one form, the one there before the merges stays.
"""
import collections
import hashlib
import sqlite3
import sys
import unicodedata

LETTERS = set('وفبلك')
COMBOS = ('وب', 'ول', 'وك', 'فب', 'فل', 'فك', 'و', 'ف', 'ب', 'ل', 'ك')
WEAK_HAMZA = set('اأإآٱءؤئويى')
LITERAL = str.maketrans({'أ': 'ا', 'إ': 'ا', 'آ': 'ا', 'ٱ': 'ا', 'ء': 'ا', 'ؤ': 'ا', 'ئ': 'ا', 'ى': 'ي', 'ة': 'ه'})
FOLD = str.maketrans({'أ': 'ا', 'إ': 'ا', 'آ': 'ا', 'ٱ': 'ا', 'ى': 'ي', 'ة': 'ه'})


def is_mark(c):
    """the build's marks and the tatweel (crates/sibawayh-db/src/text.rs is_mark)"""
    o = ord(c)
    return (0x0610 <= o <= 0x061A or 0x064B <= o <= 0x065F or o == 0x0670 or 0x06D6 <= o <= 0x06ED
            or 0x08D3 <= o <= 0x08FF or o == 0x0640)


def strip(s):
    return ''.join(c for c in unicodedata.normalize('NFC', s) if not is_mark(c))


def fold(s):
    return strip(s).translate(FOLD)


def units(s):
    """s as its letters, each with the marks after it; None when s starts with a mark"""
    out = []
    for c in s:
        if is_mark(c):
            if not out:
                return None
            out[-1] += c
        else:
            out.append(c)
    return out


def cut(s, letters):
    """s without its first len(letters) letters and their marks, and the number of code points taken; None when s
    does not start with those letters"""
    u = units(s)
    n = len(letters)
    if u is None or len(u) < n or ''.join(x[0] for x in u[:n]) != letters:
        return None
    head = ''.join(u[:n])
    return s[len(head):], len(head)


def same_radical(c, r, literal=False):
    if c == r:
        return True
    return not literal and ((r in WEAK_HAMZA and c in WEAK_HAMZA) or (r == 'ه' and c == 'ة'))


def has_radicals(s, rad, literal):
    """the radicals in order in s, one letter for a doubled one; those in `literal` written as they are"""
    collapsed = [r for i, r in enumerate(rad) if i == 0 or rad[i - 1] != r]
    i = 0
    for c in s:
        if i < len(collapsed) and same_radical(c, collapsed[i], collapsed[i] in literal):
            i += 1
    return i == len(collapsed)


def align(b, pt, rad):
    """the pattern's letters against b's first ones: ف ع ل against the radicals by place, the others as written"""
    if len(b) < len(pt):
        return False
    for x, y in zip(pt, b):
        if x == 'ف':
            ok = y == x or same_radical(y, rad[0])
        elif x == 'ع':
            ok = y == x or (len(rad) > 1 and same_radical(y, rad[1]))
        elif x == 'ل':
            ok = y == x or any(same_radical(y, r) for r in rad[2:])
        else:
            ok = x.translate(LITERAL) == y.translate(LITERAL)
        if not ok:
            return False
    return True


def offset(bare, pt, rad):
    """where the pattern starts in the bare form: the place where it covers the form to its end, else the first
    place it fits (at most 3 letters in); آ is also read as ءا (آكل on فاعل); None when it fits nowhere"""
    for b in ([bare.replace('آ', 'ءا')] if 'آ' in bare else []) + [bare]:
        fits = [k for k in range(4) if align(b[k:], pt, rad)]
        if fits:
            whole = [k for k in fits if k + len(pt) == len(b)]
            return (whole or fits)[0]
    return None


def written_particle(pt, b):
    """the particle letters a pattern writes before its template, as the form b writes them: و ب ك, a ل before an
    ف or ع, an ف whose next ف or ع is an ف (ففعل, not the doubled فعفع)"""
    out = ''
    for j, x in enumerate(pt):
        rest = [c for c in pt[j + 1:] if c in 'فع']
        if j >= len(b) or b[j] != x:
            break
        if x in 'وبك' or (x == 'ل' and rest) or (x == 'ف' and rest[:1] == ['ف']):
            out += x
        else:
            break
    return out


def conflict(p, rad):
    """the radicals the particle letters could be: the longest end of p that the radicals start with"""
    for j in range(len(p)):
        tail = p[j:]
        if ''.join(rad[:len(tail)]) == tail:
            return set(tail)
    return set()


def readings(bare, pt, rad):
    """the particle readings of a row, longest first: (particle letters, article alif written back, letters of the
    particle the pattern writes); and the pattern's verdict"""
    if not pt:
        return [(p, False, '') for p in COMBOS if bare.startswith(p)] + \
               [(p, True, '') for p in COMBOS if p.endswith('ل') and bare.startswith(p + 'ل')], 'no pattern'
    k = offset(bare, pt, rad)
    if k is None:
        return [(p, False, '') for p in COMBOS if bare.startswith(p)], 'the pattern does not fit the form'
    left_out, written = bare[:k], written_particle(pt, bare[k:])
    out = []
    for j in range(len(written), -1, -1):
        p = left_out + written[:j]
        if not p or not bare.startswith(p):
            continue
        if p in COMBOS:
            out.append((p, False, written[:j]))
        elif p.endswith('ل') and p[:-1] in COMBOS and p[:-1].endswith('ل') and j > 0:
            # the article's ل, alif dropped after the particle ل: the pattern writes it
            out.append((p[:-1], True, written[:j - 1]))
    if not left_out and not written:
        return [], None
    if not out:
        return [], f'the letters before the pattern ({left_out + written}) are not a particle'
    return out, None


def classify(row, items, bares, names):
    """('fix', particle, article, written) | ('doubt', particle, article, reason) | ('none', ...)"""
    grp, display, rad = items[row['item']]
    bare = row['bare']
    found, pattern_doubt = readings(bare, strip(row['pattern']), rad)
    if not found:
        return ('doubt', '', False, pattern_doubt) if pattern_doubt and pattern_doubt.startswith('the letters') \
            else ('none', '', False, '')
    for p, article, written in found:
        stem = bare[len(p) + 1:] if article else bare[len(p):]
        if not stem:
            continue
        rest = ('ا' + bare[len(p):]) if article else bare[len(p):]
        literal = conflict(p, rad)
        ok = has_radicals(stem, rad, literal) or (not literal and rest in bares[row['item']])
        if not ok:
            continue
        if pattern_doubt:
            return ('doubt', p, article, pattern_doubt)
        if grp == 'particle' and set(p) & set('بلك'):
            return ('doubt', p, article, 'a particle item with ب ل or ك: may be a compound (كما، لما، بلا)')
        if row['folded'] in names:
            return ('doubt', p, article, 'the whole form is an item or a spelling of one (بأبأ، كأنّ، فذلك): '
                                         'it may be a word of its own')
        return ('fix', p, article, written)
    if pattern_doubt:
        return ('none', '', False, '')
    p, article, _ = found[0]
    lit = conflict(p, rad)
    why = (f'the radical {"".join(sorted(lit))} is not written after the particle: it may be the radical'
           if lit else 'what remains is not a form of the item (a radical missing)')
    return ('doubt', p, article, why)


def rewrite(row, items, p, article, written):
    """the row's columns without the particle; None and the reason when one does not follow"""
    if row['misprint']:
        # وبَنسيلٍ is printed for وببَسِيل: the correction's particle is not always the form's
        return None, 'a misprint row: its correction may hold another particle'
    n = len(p)
    alif = 'ا' if article else ''
    f = cut(row['form'], p)
    if f is None or unicodedata.normalize('NFC', row['form']) != row['form']:
        return None, 'the form does not start with the particle letters as written'
    new = {'form': alif + f[0], 'bare': alif + row['bare'][n:], 'folded': alif + row['folded'][n:]}
    if new['bare'] != strip(new['form']) or new['folded'] != fold(new['form']):
        return None, 'the bare or folded form would not follow the form'
    pat = row['pattern']
    if written:
        c = cut(pat, written)
        if c is None:
            return None, 'the pattern does not start with the particle letters'
        pat = c[0]
    new['pattern'] = (alif + pat) if article else pat
    if article and not (written + 'ل' == strip(row['pattern'])[:len(written) + 1]):
        return None, 'the pattern leaves out the article'
    grp, display, _ = items[row['item']]
    head = f'{grp}:{display}|'
    key = row['key']
    if not key.startswith(head):
        return None, 'the key is not the item\'s'
    rest = key[len(head):]
    if rest.startswith('+'):
        if not rest[1:].startswith(p):
            return None, 'the key does not start with the particle'
        new['key'] = head + '+' + alif + rest[1 + n:]
    else:
        parts = rest.split('|')
        if len(parts) != 3:
            return None, 'the key has no form, pattern and role'
        kf, kp, kr = parts
        cf = cut(kf, p)
        if cf is None or unicodedata.normalize('NFC', alif + cf[0]) != new['form']:
            return None, 'the key\'s form is not the form'
        if written:
            cp = cut(kp, written)
            if cp is None:
                return None, 'the key\'s pattern does not start with the particle'
            kp = cp[0]
        kp = (alif + kp) if article else kp
        if unicodedata.normalize('NFC', kp) != new['pattern']:
            return None, 'the key\'s pattern is not the pattern'
        new['key'] = f'{head}{alif}{cf[0]}|{kp}|{kr}'
    return new, None


def main(db, out_sql, out_tsv):
    con = sqlite3.connect(f'file:{db}?mode=ro&immutable=1', uri=True)
    con.row_factory = sqlite3.Row
    items = {}
    for r in con.execute('SELECT id, grp, display FROM items'):
        items[r['id']] = (r['grp'] or 'held', r['display'], list(strip(r['display'])))
    rows = {r['id']: dict(r) for r in con.execute(
        'SELECT id, key, item, form, bare, folded, pattern, role, secondary, linked, misprint, resolved, '
        'note FROM derivatives ORDER BY id')}
    bares = collections.defaultdict(set)
    by_form = collections.defaultdict(list)
    for r in rows.values():
        bares[r['item']].add(r['bare'])
        by_form[(r['item'], r['form'])].append(r['id'])
    book_cache = {}

    def books(did):
        if did not in book_cache:
            book_cache[did] = {b for (b,) in con.execute(
                'SELECT DISTINCT book FROM attestations WHERE derivative = ?', (did,))}
        return book_cache[did]

    form_items = collections.defaultdict(set)
    for form, item in con.execute('SELECT form, item FROM word_roots'):
        form_items[form].add(item)
    pairs = con.execute('SELECT from_derivative, to_derivative FROM links '
                        'WHERE from_derivative IS NOT NULL AND to_derivative IS NOT NULL ORDER BY id').fetchall()

    # the items' names and their other spellings, folded (items.search, variants.search)
    names = {s for (s,) in con.execute('SELECT search FROM items UNION SELECT search FROM variants')}
    looked = {}
    for r in rows.values():
        if r['bare'][:1] in LETTERS:
            looked[r['id']] = classify(r, items, bares, names)
    fixes = {}
    for did, (verdict, p, article, written) in looked.items():
        if verdict != 'fix':
            continue
        new, why = rewrite(rows[did], items, p, article, written)
        if new is None:
            looked[did] = ('doubt', p, article, why)
        else:
            fixes[did] = new

    # merge or rename; a row whose merge or rename would lose or break something is doubtful, until nothing changes
    while True:
        plan, changed = {}, False
        groups = collections.defaultdict(list)
        for did in sorted(fixes):
            r, new = rows[did], fixes[did]
            targets = [t for t in by_form[(r['item'], new['form'])] if t not in fixes]
            if len(targets) > 1:
                shared = [t for t in targets if books(t) & books(did)]
                plan[did] = ('merge', (shared or targets)[0], 'book' if shared else 'lowest id')
            elif targets:
                plan[did] = ('merge', targets[0], '')
            else:
                groups[(r['item'], new['form'])].append(did)
        new_items = collections.defaultdict(set)
        for (item, form), dids in groups.items():
            new_items[form].add(item)
            plan[dids[0]] = ('rename', None, '')
            for did in dids[1:]:
                plan[did] = ('merge', dids[0], 'renamed row')
        for did, (action, into, _) in sorted(plan.items()):
            r, new = rows[did], fixes[did]
            why = None
            if action == 'merge':
                t = rows[into]
                if t['misprint']:
                    why = 'the row it would merge into is flagged a misprint'
                elif (r['secondary'], r['linked']) != (t['secondary'], t['linked']):
                    why = 'a secondary or linked row: the row it would merge into is not'
                elif r['note'] is not None or r['resolved'] is not None:
                    why = 'the row has a note or a resolution a merge would lose'
            elif (form_items[new['form']] | new_items[new['form']]) - {r['item']}:
                why = 'the word is listed under another item: one word, one root needs a proof (word_roots)'
            if why:
                looked[did] = ('doubt', looked[did][1], looked[did][2], why)
                del fixes[did]
                changed = True

        def final(did):
            while did in fixes and plan[did][0] == 'merge':
                did = plan[did][1]
            return did

        for a, b in pairs:
            if a != b and (a in fixes or b in fixes) and final(a) == final(b):
                for did in (a, b):
                    if did in fixes and plan[did][0] == 'merge':
                        looked[did] = ('doubt', looked[did][1], looked[did][2],
                                       'a link joins it to the row it would merge into')
                        del fixes[did]
                        changed = True
        if not changed:
            break

    write_tsv(out_tsv, rows, items, looked, fixes, plan)
    summary = counts(con, rows, items, looked, fixes, plan)
    summary += link_effects(con, rows, fixes, plan)
    print('\n'.join(summary))
    h = hashlib.sha256()
    with open(db, 'rb') as f:
        for block in iter(lambda: f.read(1 << 20), b''):
            h.update(block)
    write_sql(out_sql, h.hexdigest(), rows, items, looked, fixes, plan, summary)


def link_effects(con, rows, fixes, plan):
    """what the merges do to links: a link between a row and the row it merges into would join a row to itself;
    a same_spelling link joins rows of one form under two items: a fix on one end only parts them (the link goes),
    and a merge can make it repeat a link of the same two items and form (it goes, the link there before stays)"""
    def final(did):
        while did in fixes and plan[did][0] == 'merge':
            did = plan[did][1]
        return did

    def form(did):
        return fixes[did]['form'] if did in fixes else rows[did]['form']

    loops, parted = collections.Counter(), 0
    # the same_spelling links left, by their two items and form: whether each was moved by a merge
    joined = collections.defaultdict(list)
    for kind, a, b in con.execute('SELECT kind, from_derivative, to_derivative FROM links '
                                  'WHERE from_derivative IS NOT NULL AND to_derivative IS NOT NULL ORDER BY id'):
        fa, fb = final(a), final(b)
        if a in fixes or b in fixes:
            if fa == fb:
                loops[kind] += 1
                continue
            if kind == 'same_spelling' and form(fa) != form(fb):
                parted += 1
                continue
        if kind == 'same_spelling':
            joined[(rows[fa]['item'], rows[fb]['item'], form(fa))].append((fa, fb) != (a, b))
    repeated = 0
    for moved in joined.values():
        if len(moved) > 1 and moved.count(False) != 1:
            raise SystemExit(f'{len(moved)} same_spelling links of two items and a form, {moved.count(False)} of '
                             'them there before the merges: the SQL keeps that one only')
        repeated += len(moved) - 1
    out = [f'links that would join a row to itself: {sum(loops.values())} '
           f'({", ".join(f"{k} {n}" for k, n in sorted(loops.items())) or "none"})',
           f'same_spelling links whose two rows would no longer be spelled the same (dropped): {parted}',
           f'same_spelling links a merge would make repeat one of the same two items and form (dropped): {repeated}']
    return out


def write_tsv(path, rows, items, looked, fixes, plan):
    with open(path, 'w', encoding='utf-8') as f:
        f.write('id\titem\tgrp\tdisplay\tform\tpattern\trole\tparticle\tverdict\tnew_form\tinto\treason\n')
        for did in sorted(looked):
            verdict, p, article, why = looked[did]
            if verdict == 'none':
                continue
            r = rows[did]
            grp, display, _ = items[r['item']]
            action, into, _ = plan[did] if did in fixes else (verdict, None, '')
            new_form = fixes[did]['form'] if did in fixes else ''
            reason = '' if verdict == 'fix' else why
            particle = p + ('+ال' if article else '')
            f.write(f'{did}\t{r["item"]}\t{grp}\t{display}\t{r["form"]}\t{r["pattern"]}\t{r["role"]}\t{particle}\t'
                    f'{action}\t{new_form}\t{into or ""}\t{reason}\n')


def counts(con, rows, items, looked, fixes, plan):
    by = collections.Counter()
    for did, (verdict, p, article, why) in looked.items():
        if verdict == 'none':
            continue
        key = p + ('+ال' if article else '')
        action = plan[did][0] if did in fixes else 'doubt'
        by[(key, action)] += 1
        by[(key, 'all')] += 1
        by[(items[rows[did]['item']][0], action)] += 1
    out = ['particle: rows, merged, renamed, doubtful']
    for key in sorted({k for k, _ in by if k not in ('root', 'noun', 'particle', 'unused', 'held')},
                      key=lambda k: (-by[(k, 'all')], k)):
        out.append(f'{key or "(no particle)"}: {by[(key, "all")]}, {by[(key, "merge")]}, {by[(key, "rename")]}, '
                   f'{by[(key, "doubt")]}')
    for grp in ('root', 'noun', 'particle', 'unused'):
        out.append(f'[{grp}] merged {by[(grp, "merge")]}, renamed {by[(grp, "rename")]}, '
                   f'doubtful {by[(grp, "doubt")]}')
    reasons = collections.Counter(why for v, _, _, why in looked.values() if v == 'doubt')
    for why, n in sorted(reasons.items(), key=lambda x: (-x[1], x[0])):
        out.append(f'doubtful {n}: {why}')
    merges = {did for did in fixes if plan[did][0] == 'merge'}
    moved = []
    for table, col in (('attestations', 'derivative'), ('meanings', 'derivative'), ('links', 'from_derivative'),
                       ('links', 'to_derivative'), ('cites', 'derivative')):
        n = sum(c for d, c in con.execute(
            f'SELECT {col}, count(*) FROM {table} WHERE {col} IS NOT NULL GROUP BY {col}') if d in merges)
        moved.append(f'{table}.{col} {n}')
    out.append('moved by the merges: ' + ', '.join(moved))
    how = collections.Counter(plan[did][2] for did in merges)
    out.append('merge target: ' + ', '.join(f'{k or "the only row of that form"} {n}' for k, n in
                                            sorted(how.items(), key=lambda x: -x[1])))
    return out


def renamed_by_sql(r, item, n, cut_, pcut, alif):
    """the rename's SQL expressions, run in Python: the generator checks them against rewrite()"""
    a = 'ا' if alif else ''
    grp, display, _ = item
    h = len(f'{grp}:{display}|')
    key = r['key']
    if key[h:h + 1] == '+':
        new_key = key[:h] + '+' + a + key[h + 1 + n:]
    else:
        p = key[h:].index('|') + 1
        new_key = key[:h] + a + key[h + cut_:h + p - 1] + '|' + a + key[h + p + pcut:]
    return {'form': a + r['form'][cut_:], 'bare': a + r['bare'][n:], 'folded': a + r['folded'][n:],
            'pattern': a + r['pattern'][pcut:], 'key': new_key}


def write_sql(path, sha, rows, items, looked, fixes, plan, summary):
    merges = sorted((did, plan[did][1]) for did in fixes if plan[did][0] == 'merge')
    renames = []
    for did in sorted(d for d in fixes if plan[d][0] == 'rename'):
        r, new = rows[did], fixes[did]
        _, p, article, written = looked[did]
        n, alif = len(p), 1 if article else 0
        cut_ = len(r['form']) - len(new['form']) + alif
        pcut = len(r['pattern']) - len(new['pattern']) + alif
        got = renamed_by_sql(r, items[r['item']], n, cut_, pcut, alif)
        want = {k: new[k] for k in got}
        if got != want:
            raise SystemExit(f'row {did}: the SQL would write {got}, not {want}')
        renames.append((did, n, cut_, pcut, alif))
    n_rows = len(rows)
    m_len = sum(len(rows[d]['form']) for d, _ in merges)
    r_len = sum(len(rows[d]['form']) for d, *_ in renames)
    ok = 'AND (SELECT ok FROM base)'
    out = [
        '-- The attached-particles fix: a derivative row is the word itself, without an attached particle',
        '-- (و ف ب ل ك, alone or combined; after ل the article\'s dropped alif written back: للمكتب -> المكتب).',
        f'-- Base: lexicon.db sha256 {sha} (the lexicon build at commit 09fd27b).',
        '-- Generated by tools/data/2026-11-30-attached-particles.py, whose docstring holds the rule (every signal of a row',
        '-- agreeing: its pattern, the item\'s radicals in order or its other rows, never a radical stripped); it also',
        '-- lists every row it looked at, the doubtful ones with their reason. They are left as they are.',
    ] + [f'-- {line}' for line in summary] + [
        '-- merge: what references the row (attestations, meanings, links at both ends, cites) moves to the item\'s row of',
        '--   that form, harakat included (the one sharing a book with it, else the lowest id), then the row is deleted.',
        '-- rename: form, bare, folded, pattern and key lose the particle (a misprint row is doubtful); the rows of one',
        '--   item and form with no row to merge into: the lowest id is renamed, the others merge into it.',
        '-- word_roots and derivatives.exception follow the forms. Attestation spans, meanings.of, links.of and the',
        '--   meanings\' keys are the pages\' text and stay.',
        '-- same_spelling links follow the forms, as a rebuild makes them: one whose two rows are no longer spelled the',
        '--   same goes; of the links joining the same two items\' rows of one form, the one there before the merges stays.',
        '-- Once, on the base db only: a guard checks the row count and the touched rows\' lengths; on another db, or a',
        '-- second time, nothing changes. Apply: sqlite3 lexicon.db < this file',
        'PRAGMA foreign_keys = ON;',
        'BEGIN IMMEDIATE;',
        'CREATE TEMP TABLE merge(id INTEGER PRIMARY KEY, target INTEGER NOT NULL) STRICT;',
    ]
    for i in range(0, len(merges), 500):
        out.append('INSERT INTO merge VALUES ' + ','.join(f'({a},{b})' for a, b in merges[i:i + 500]) + ';')
    out.append('CREATE TEMP TABLE rename(id INTEGER PRIMARY KEY, n INTEGER NOT NULL, cut INTEGER NOT NULL, '
               'pcut INTEGER NOT NULL, alif INTEGER NOT NULL) STRICT;')
    out.append('-- n: the particle\'s letters; cut, pcut: the code points they take in the form and in the pattern '
               '(0: the pattern leaves them out); alif: the article\'s alif written back')
    for i in range(0, len(renames), 500):
        out.append('INSERT INTO rename VALUES ' + ','.join(f'({a},{b},{c},{d},{e})' for a, b, c, d, e in
                                                         renames[i:i + 500]) + ';')
    out += [
        'CREATE TEMP TABLE base(ok INTEGER NOT NULL CHECK (ok = 1)) STRICT;',
        'INSERT INTO base SELECT',
        f'  (SELECT count(*) FROM derivatives) = {n_rows}',
        f"  AND (SELECT count(*) || ':' || sum(length(d.form)) FROM merge m JOIN derivatives d USING (id)) = "
        f"'{len(merges)}:{m_len}'",
        f"  AND (SELECT count(*) || ':' || sum(length(d.form)) FROM rename r JOIN derivatives d USING (id)) = "
        f"'{len(renames)}:{r_len}'",
        '  AND NOT EXISTS (SELECT 1 FROM merge m JOIN derivatives d USING (id) LEFT JOIN derivatives t ON t.id = m.target',
        '                   WHERE t.item IS NOT d.item);',
        '-- the forms the fixed rows write now, for word_roots',
        'CREATE TEMP TABLE gone(form TEXT NOT NULL, item INTEGER NOT NULL, PRIMARY KEY (form, item)) STRICT, WITHOUT ROWID;',
        'INSERT OR IGNORE INTO gone SELECT d.form, d.item FROM derivatives d',
        f'  WHERE d.id IN (SELECT id FROM merge UNION ALL SELECT id FROM rename) {ok};',
        '-- the same_spelling links a merge moves',
        'CREATE TEMP TABLE moved(id INTEGER PRIMARY KEY) STRICT;',
        "INSERT INTO moved SELECT id FROM links WHERE kind = 'same_spelling'",
        f'  AND (from_derivative IN (SELECT id FROM merge) OR to_derivative IN (SELECT id FROM merge)) {ok};',
        '-- merge',
        f'UPDATE attestations SET derivative = m.target FROM merge m WHERE attestations.derivative = m.id {ok};',
        f'UPDATE meanings SET derivative = m.target FROM merge m WHERE meanings.derivative = m.id {ok};',
        f'UPDATE links SET from_derivative = m.target FROM merge m WHERE links.from_derivative = m.id {ok};',
        f'UPDATE links SET to_derivative = m.target FROM merge m WHERE links.to_derivative = m.id {ok};',
        f'UPDATE cites SET derivative = m.target FROM merge m WHERE cites.derivative = m.id {ok};',
        f'DELETE FROM derivatives WHERE id IN (SELECT id FROM merge) {ok};',
        '-- rename (h: the length of the key\'s head, grp:display|; a key is head + form|pattern|role, or head + +folded)',
        'UPDATE derivatives SET',
        '  form = x.a || substr(form, x.cut + 1),',
        '  bare = x.a || substr(bare, x.n + 1),',
        '  folded = x.a || substr(folded, x.n + 1),',
        '  pattern = x.a || substr(pattern, x.pcut + 1),',
        "  key = iif(substr(key, x.h + 1, 1) = '+',",
        "            substr(key, 1, x.h) || '+' || x.a || substr(key, x.h + 2 + x.n),",
        "            substr(key, 1, x.h) || x.a || substr(key, x.h + 1 + x.cut, instr(substr(key, x.h + 1), '|') - 1 - x.cut)",
        "              || '|' || x.a || substr(key, x.h + 1 + instr(substr(key, x.h + 1), '|') + x.pcut)),",
        '  exception = 0',
        "FROM (SELECT r.id, r.n, r.cut, r.pcut, iif(r.alif, 'ا', '') AS a,",
        "             length(coalesce(i.grp, 'held') || ':' || i.display || '|') AS h",
        '        FROM rename r JOIN derivatives d USING (id) JOIN items i ON i.id = d.item) x',
        f'WHERE derivatives.id = x.id {ok};',
        '-- same_spelling links: the two rows spelled the same, and one link per two items and form',
        "DELETE FROM links WHERE kind = 'same_spelling'",
        '  AND (SELECT form FROM derivatives WHERE id = links.from_derivative)',
        f'    IS NOT (SELECT form FROM derivatives WHERE id = links.to_derivative) {ok};',
        'DELETE FROM links WHERE id IN (SELECT id FROM moved) AND EXISTS (',
        '  SELECT 1 FROM links o JOIN derivatives a ON a.id = o.from_derivative JOIN derivatives b ON b.id = o.to_derivative',
        '    JOIN derivatives x ON x.id = links.from_derivative JOIN derivatives y ON y.id = links.to_derivative',
        "   WHERE o.kind = 'same_spelling' AND o.id NOT IN (SELECT id FROM moved)",
        f'     AND a.item = x.item AND b.item = y.item AND a.form = x.form) {ok};',
    ]
    out += [
        '-- word_roots: a form no row writes leaves; a renamed row\'s form comes in (on its item only: the doubtful list',
        '-- holds the rows whose form another item has); a form left on one item is no longer an exception',
        'DELETE FROM word_roots WHERE (form, item) IN (SELECT form, item FROM gone)',
        f'  AND NOT EXISTS (SELECT 1 FROM derivatives d WHERE d.item = word_roots.item AND d.form = word_roots.form) {ok};',
        'INSERT INTO word_roots(form, item, exception, proof)',
        '  SELECT DISTINCT d.form, d.item, 0, NULL FROM rename r JOIN derivatives d USING (id)',
        f'   WHERE NOT EXISTS (SELECT 1 FROM word_roots w WHERE w.form = d.form AND w.item = d.item) {ok};',
        'UPDATE word_roots SET exception = 0, proof = NULL WHERE exception = 1 AND form IN (SELECT form FROM gone)',
        f'  AND (SELECT count(*) FROM word_roots w WHERE w.form = word_roots.form) = 1 {ok};',
        'UPDATE derivatives SET exception = 0 WHERE exception = 1',
        '  AND item IN (SELECT w.item FROM word_roots w WHERE w.form IN (SELECT form FROM gone))',
        '  AND (SELECT w.exception FROM word_roots w WHERE w.form = derivatives.form AND w.item = derivatives.item) = 0',
        f'  {ok};',
        'COMMIT;',
    ]
    with open(path, 'w', encoding='utf-8') as f:
        f.write('\n'.join(out) + '\n')


if __name__ == '__main__':
    main(*sys.argv[1:4])
