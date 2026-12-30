//! Grey functions (module "Серые функции"): reading without the «read» mark
//! (see `mark_read` in main.rs) and staying offline after sending.

use oxigram_core::actions;

use crate::{run, tg, with_app};

fn stays_offline() -> bool {
    with_app(|app| app.settings.ghost_stays_offline()).unwrap_or(false)
}

/// Tells Telegram the account went offline, when the module wants it.
pub fn go_offline() {
    if !stays_offline() {
        return;
    }
    run(async move { actions::set_offline(tg()).await }, |_| {});
}

/// Hands the switches the core acts on (deleted messages, edit history).
pub fn apply() {
    let (deleted, edits) =
        with_app(|app| (app.settings.ghost_keeps_deleted(), app.settings.ghost_keeps_edits())).unwrap_or((false, false));
    oxigram_core::ghost::set(deleted, edits);
}

/// The module or one of its switches changed.
pub fn changed() {
    apply();
    go_offline();
}

/// Whether a deletion Telegram reports leaves the message in the chat.
pub fn keeps_deleted() -> bool {
    oxigram_core::ghost::keeps_deleted()
}

/// "История изменений": the earlier texts of message `id` in a window.
pub fn show_edits(id: i32) {
    let Some(Some((peer, current))) =
        with_app(|app| Some((app.chat?, app.messages.iter().find(|m| m.id == id)?.text.clone())))
    else {
        return;
    };
    run(async move { oxigram_core::chats::edit_history(tg(), peer, id).await }, move |found| {
        let Some(ui) = crate::ui() else { return };
        match found {
            Ok(versions) if !versions.is_empty() => {
                let mut rows: Vec<crate::EditVersion> = versions
                    .into_iter()
                    .map(|(at, text)| crate::EditVersion {
                        when: oxigram_core::tr!("Until {}", crate::format::day_time(at)).into(),
                        text: text.into(),
                    })
                    .collect();
                rows.push(crate::EditVersion { when: oxigram_core::tr!("Now").into(), text: current.into() });
                ui.set_edit_versions(slint::ModelRc::new(slint::VecModel::from(rows)));
                ui.set_edit_history_open(true);
            }
            Ok(_) => crate::menus::toast(oxigram_core::tr!("No earlier versions were kept")),
            Err(err) => crate::menus::toast(crate::format::error(&err)),
        }
    });
}

/// After a message or a file went out in chat `peer`: Telegram shows
/// "в сети" for a while after sending, so the offline mark follows at once;
/// "Отмечать прочитанным после ответа" reads the chat.
pub fn after_send(peer: i64) {
    go_offline();
    if with_app(|app| app.settings.ghost_reads_on_send()).unwrap_or(false) {
        run(async move { oxigram_core::chats::mark_read(tg(), peer).await }, |_| {});
    }
}
