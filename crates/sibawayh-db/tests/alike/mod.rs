//! What the tests of links share: when two link rows read alike, and the check that no two links, and
//! no two references of a link, show alike.

use sibawayh_db::{Link, Target};

/// A link row `l` as its reference reads, in SQL; NULL where a LEFT JOIN found no link. Its target word `t`
/// (`LEFT JOIN derivatives t ON t.id = l.to_derivative`) counts by its key, rows sharing a key being one word.
/// Link rows with one reading show as one reference: `count(DISTINCT READING)` is what a list of links shows.
pub const READING: &str = "CASE WHEN l.id IS NOT NULL THEN json_array(l.kind, t.key, l.to_item, l.to_text, l.book,
    l.page, l.end_page, l.quote, l.start_b, l.end_b, l.misprint, l.correct) END";

/// No two of `links` alike (one kind and one target, and one text where no word), none holding two references alike
/// (one quote and one text), and a link with no target word holding only references of its own text; `what`
/// names the list in a failure.
pub fn none(links: &[Link], what: &str) {
    for (i, a) in links.iter().enumerate() {
        let word = matches!(a.target, Some(Target::Word(_)));
        assert!(word || a.references.iter().all(|r| r.text == a.head), "{what}: {a:?}");
        for b in &links[i + 1..] {
            let same = a.kind == b.kind && a.target == b.target && (word || a.head == b.head);
            assert!(!same, "{what}: {a:?} / {b:?}");
        }
        for (j, r) in a.references.iter().enumerate() {
            let twice = a.references[j + 1..].iter().any(|s| s.quote == r.quote && s.text == r.text);
            assert!(!twice, "{what}: a reference twice in {a:?}");
        }
    }
}
