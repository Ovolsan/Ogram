//! Grey functions that live in the core: keeping deleted messages and the
//! earlier texts of edited ones. The window sets the switches; the update
//! handler and the history reads look at them.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static KEEP_DELETED: AtomicBool = AtomicBool::new(false);
static KEEP_EDITS: AtomicBool = AtomicBool::new(false);
/// Messages the user deletes in this app: their deletion is not kept.
static OWN_DELETES: Mutex<Option<HashSet<(i64, i32)>>> = Mutex::new(None);

pub fn set(keep_deleted: bool, keep_edits: bool) {
    KEEP_DELETED.store(keep_deleted, Ordering::Relaxed);
    KEEP_EDITS.store(keep_edits, Ordering::Relaxed);
}

pub fn keeps_deleted() -> bool {
    KEEP_DELETED.load(Ordering::Relaxed)
}

pub fn keeps_edits() -> bool {
    KEEP_EDITS.load(Ordering::Relaxed)
}

/// Called before the user deletes messages in this app.
pub fn note_own_delete(peer_id: i64, ids: &[i32]) {
    let mut own = OWN_DELETES.lock().unwrap_or_else(|e| e.into_inner());
    let set = own.get_or_insert_with(HashSet::new);
    // A long session must not grow it forever.
    if set.len() > 10_000 {
        set.clear();
    }
    set.extend(ids.iter().map(|id| (peer_id, *id)));
}

/// Whether `id` was deleted by the user here (`peer_id` is `None` for
/// deletions outside channels, which come without a chat).
pub fn is_own_delete(peer_id: Option<i64>, id: i32) -> bool {
    let own = OWN_DELETES.lock().unwrap_or_else(|e| e.into_inner());
    own.as_ref()
        .is_some_and(|set| set.iter().any(|(peer, own_id)| *own_id == id && peer_id.is_none_or(|p| p == *peer)))
}
