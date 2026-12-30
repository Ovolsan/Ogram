//! Grey functions: copies of messages Telegram reported deleted and the
//! earlier texts of edited messages. Unlike the message cache these tables
//! are never dropped by a schema change: they hold what Telegram no longer
//! has. Texts are encrypted like the rest of the cache (`enc` / `dec`).

use std::collections::HashSet;

use rusqlite::{Connection, params};

use super::chats::{MESSAGE_COLUMNS, MessageRow, message_from_sql};

/// Smallest dialog ID that is not a channel or supergroup (as in chats.rs).
const CHANNEL_ID_CEILING: i64 = -1_000_000_000_000;

/// Creates the two tables when they are missing.
pub fn ensure(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS kept_deleted (
            peer_id INTEGER NOT NULL,
            id INTEGER NOT NULL,
            deleted_at INTEGER NOT NULL,
            row TEXT NOT NULL,
            PRIMARY KEY (peer_id, id)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS edit_history (
            peer_id INTEGER NOT NULL,
            id INTEGER NOT NULL,
            edited_at INTEGER NOT NULL,
            text TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS edit_history_message ON edit_history (peer_id, id);",
    )
}

/// Copies the cached messages that are about to be deleted. Deletions
/// outside channels come without a chat, with account-wide IDs.
pub fn keep_deleted(conn: &mut Connection, channel_peer_id: Option<i64>, ids: &[i32], now: i64) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let mut kept = 0;
    {
        let in_channel = format!("SELECT {MESSAGE_COLUMNS} FROM messages WHERE peer_id = ?1 AND id = ?2");
        let elsewhere = format!("SELECT {MESSAGE_COLUMNS} FROM messages WHERE id = ?1 AND peer_id > ?2");
        let mut in_channel = tx.prepare(&in_channel)?;
        let mut elsewhere = tx.prepare(&elsewhere)?;
        let mut insert =
            tx.prepare("INSERT OR REPLACE INTO kept_deleted (peer_id, id, deleted_at, row) VALUES (?1, ?2, ?3, enc(?4))")?;
        for id in ids {
            let rows: Vec<MessageRow> = match channel_peer_id {
                Some(peer_id) => in_channel.query_map(params![peer_id, id], message_from_sql)?.collect::<Result<_, _>>()?,
                None => elsewhere
                    .query_map(params![id, CHANNEL_ID_CEILING], message_from_sql)?
                    .collect::<Result<_, _>>()?,
            };
            for row in rows {
                let json = serde_json::to_string(&row).unwrap_or_default();
                insert.execute(params![row.peer_id, row.id, now, json])?;
                kept += 1;
            }
        }
    }
    tx.commit()?;
    Ok(kept)
}

/// Kept deleted messages of a chat with `lower <= id < upper`, newest first,
/// marked `deleted`.
pub fn deleted_between(conn: &Connection, peer_id: i64, lower: i32, upper: i32) -> rusqlite::Result<Vec<MessageRow>> {
    let mut stmt =
        conn.prepare("SELECT dec(row) FROM kept_deleted WHERE peer_id = ?1 AND id >= ?2 AND id < ?3 ORDER BY id DESC")?;
    let rows = stmt
        .query_map(params![peer_id, lower, upper], |row| row.get::<_, String>(0))?
        .filter_map(Result::ok)
        .filter_map(|json| serde_json::from_str::<MessageRow>(&json).ok())
        .map(|mut row| {
            row.deleted = true;
            row
        })
        .collect();
    Ok(rows)
}

/// Adds the kept deleted messages that fall inside the span a page of
/// history covers, keeping the page newest first. `lower` is the page's
/// oldest ID (0 when it reaches the start of the chat), `upper` the ID it
/// was fetched before (`i32::MAX` for the newest page).
pub fn merge_deleted(conn: &Connection, peer_id: i64, lower: i32, upper: i32, rows: &mut Vec<MessageRow>) -> rusqlite::Result<()> {
    let present: HashSet<i32> = rows.iter().map(|r| r.id).collect();
    let extra: Vec<MessageRow> =
        deleted_between(conn, peer_id, lower, upper)?.into_iter().filter(|r| !present.contains(&r.id)).collect();
    if extra.is_empty() {
        return Ok(());
    }
    rows.extend(extra);
    rows.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(())
}

/// Forgets kept copies (the user deleted the messages here themselves).
pub fn forget_deleted(conn: &Connection, peer_id: i64, ids: &[i32]) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("DELETE FROM kept_deleted WHERE peer_id = ?1 AND id = ?2")?;
    for id in ids {
        stmt.execute(params![peer_id, id])?;
    }
    Ok(())
}

/// The cached text of a message, before an edit replaces it.
pub fn cached_text(conn: &Connection, peer_id: i64, id: i32) -> rusqlite::Result<Option<String>> {
    let mut stmt = conn.prepare("SELECT dec(text) FROM messages WHERE peer_id = ?1 AND id = ?2")?;
    let mut rows = stmt.query_map(params![peer_id, id], |row| row.get::<_, String>(0))?;
    rows.next().transpose()
}

/// Remembers the text a message had before an edit.
pub fn save_edit(conn: &Connection, peer_id: i64, id: i32, old_text: &str, at: i64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO edit_history (peer_id, id, edited_at, text) VALUES (?1, ?2, ?3, enc(?4))",
        params![peer_id, id, at, old_text],
    )?;
    Ok(())
}

/// Earlier texts of a message, oldest first: (when it was replaced, text).
pub fn edits(conn: &Connection, peer_id: i64, id: i32) -> rusqlite::Result<Vec<(i64, String)>> {
    let mut stmt =
        conn.prepare("SELECT edited_at, dec(text) FROM edit_history WHERE peer_id = ?1 AND id = ?2 ORDER BY edited_at, rowid")?;
    stmt.query_map(params![peer_id, id], |row| Ok((row.get(0)?, row.get(1)?)))?.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::chats;

    fn conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::store::crypt::use_key(&conn, None).unwrap();
        conn.execute_batch(chats::SCHEMA).unwrap();
        ensure(&conn).unwrap();
        let _ = &mut conn;
        conn
    }

    fn row(peer_id: i64, id: i32, text: &str) -> MessageRow {
        MessageRow {
            id,
            peer_id,
            sender_id: Some(5),
            sender_name: "Кот".into(),
            sender_photo: None,
            date: 100,
            text: text.into(),
            kind: "text".into(),
            outgoing: false,
            edited: false,
            image_w: 0,
            image_h: 0,
            file_name: String::new(),
            file_size: 0,
            playable: false,
            duration: 0,
            waveform: Vec::new(),
            track: String::new(),
            grouped_id: None,
            reactions: Vec::new(),
            reply_to_id: None,
            comments: 0,
            entities: Vec::new(),
            web: None,
            buttons: Vec::new(),
            deleted: false,
        }
    }

    #[test]
    fn deleted_messages_come_back_marked_in_their_page() {
        let mut conn = conn();
        chats::save_messages(&mut conn, &[row(7, 10, "первое"), row(7, 11, "второе"), row(-1_000_000_000_005, 11, "канал")])
            .unwrap();
        // A private chat: no chat in the deletion, account-wide IDs.
        assert_eq!(keep_deleted(&mut conn, None, &[11], 500).unwrap(), 1);
        chats::delete_messages(&mut conn, None, &[11]).unwrap();
        let mut page = vec![row(7, 12, "третье"), row(7, 10, "первое")];
        merge_deleted(&conn, 7, 0, i32::MAX, &mut page).unwrap();
        assert_eq!(page.iter().map(|r| r.id).collect::<Vec<_>>(), vec![12, 11, 10]);
        assert!(page[1].deleted);
        assert_eq!(page[1].text, "второе");
        // The channel's own message 11 was not touched.
        assert!(deleted_between(&conn, -1_000_000_000_005, 0, i32::MAX).unwrap().is_empty());
        forget_deleted(&conn, 7, &[11]).unwrap();
        assert!(deleted_between(&conn, 7, 0, i32::MAX).unwrap().is_empty());
    }

    #[test]
    fn edits_keep_the_old_texts_in_order() {
        let mut conn = conn();
        chats::save_messages(&mut conn, &[row(7, 10, "было")]).unwrap();
        let old = cached_text(&conn, 7, 10).unwrap().unwrap();
        save_edit(&conn, 7, 10, &old, 200).unwrap();
        save_edit(&conn, 7, 10, "стало", 300).unwrap();
        assert_eq!(edits(&conn, 7, 10).unwrap(), vec![(200, "было".to_owned()), (300, "стало".to_owned())]);
        assert_eq!(cached_text(&conn, 7, 99).unwrap(), None);
    }
}
