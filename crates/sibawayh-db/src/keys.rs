//! Content keys and their UUIDs: the one place where a row of lexicon.db becomes an id.
//!
//! An item's key is `item:<grp>:<display>`, a derivative's `derivative:<derivatives.key>`; the UUID is the UUID v5 of
//! the key in the app's namespace, so the same key gives the same UUID on every machine, and the lexicon's build can
//! compute the same ones. A held item has no `grp`: its key says `held`, as the db's own identity of an item does
//! (`items_identity` on `coalesce(grp, 'held'), display`). Nothing else in the app builds a key or an id, so a later
//! key migration (a word moved by a correction) has this one place to hook in.

use uuid::Uuid;

/// The URL the namespace is named from: NS = uuid5(NAMESPACE_URL, this).
pub const NAMESPACE_URL: &str = "https://sibawayh.app/lexicon";

/// The app's namespace for its UUIDs.
pub fn namespace() -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, NAMESPACE_URL.as_bytes())
}

/// An item's content key: `item:<grp>:<display>`, `held` for an item with no group.
pub fn item_key(grp: Option<&str>, display: &str) -> String {
    format!("item:{}:{display}", grp.unwrap_or("held"))
}

/// A derivative's content key: `derivative:<derivatives.key>`.
pub fn derivative_key(key: &str) -> String {
    format!("derivative:{key}")
}

/// The UUID of a content key.
pub fn uuid(key: &str) -> Uuid {
    Uuid::new_v5(&namespace(), key.as_bytes())
}

/// An item's UUID.
pub fn item_uuid(grp: Option<&str>, display: &str) -> Uuid {
    uuid(&item_key(grp, display))
}

/// A derivative's UUID (rows sharing a key share it).
pub fn derivative_uuid(key: &str) -> Uuid {
    uuid(&derivative_key(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    // the expected values are Python's uuid.uuid5, which the lexicon's build would use: the same key, the same UUID
    #[test]
    fn i1_uuids_are_v5_of_the_content_keys() {
        assert_eq!(namespace().to_string(), "e443218b-814a-5996-898c-93c0605d4ecf");
        assert_eq!(item_key(Some("root"), "كتب"), "item:root:كتب");
        assert_eq!(item_uuid(Some("root"), "كتب").to_string(), "d5d1d200-721d-531f-bbb3-e41a2cd97160");
        assert_eq!(item_uuid(None, "x").to_string(), "4c89ed46-1959-51e3-90fd-1cd54e6e8f85");
        assert_eq!(derivative_uuid("root:كتب|+والكبه").to_string(), "ec4cbc34-4682-5c3c-b01c-3798e6024a51");
        assert_eq!(derivative_uuid("root:كتب|+والكبه").get_version_num(), 5);
    }
}
