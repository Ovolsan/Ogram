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

/// The module or one of its switches changed.
pub fn changed() {
    go_offline();
}

/// After a message, a file or a vote went out: Telegram shows "в сети"
/// for a while after sending, so the offline mark follows at once.
pub fn after_send() {
    go_offline();
}
