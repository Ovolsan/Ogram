//! Windows that plugins open: a text field (`ogram.prompt`), a text to read
//! and copy (`ogram.show_text`) and a list of chats to jump to
//! (`ogram.show_chats`).

use std::cell::RefCell;

use slint::{ModelRc, VecModel};

use crate::{AppWindow, ui, with_app};

pub struct Prompt {
    pub title: String,
    pub note: String,
    pub value: String,
    pub ok: String,
    pub multiline: bool,
    pub callback: u64,
}

thread_local! {
    /// The function waiting for the open text field.
    static PROMPT: RefCell<Option<u64>> = const { RefCell::new(None) };
    /// The chats of the open list, by row.
    static CHATS: RefCell<Vec<i64>> = const { RefCell::new(Vec::new()) };
}

pub fn prompt(p: Prompt) {
    let Some(ui) = ui() else { return };
    // A second field replaces the first, which counts as cancelled.
    if let Some(old) = PROMPT.with(|s| s.borrow_mut().replace(p.callback)) {
        crate::plugins::prompt_done(old, None);
    }
    ui.set_prompt_title(p.title.into());
    ui.set_prompt_note(p.note.into());
    ui.set_prompt_value(p.value.into());
    ui.set_prompt_ok(if p.ok.is_empty() { oxigram_core::tr!("Save") } else { p.ok }.into());
    ui.set_prompt_multiline(p.multiline);
    ui.set_prompt_open(true);
}

fn prompt_done(ok: bool, text: slint::SharedString) {
    if let Some(ui) = ui() {
        ui.set_prompt_open(false);
    }
    if let Some(callback) = PROMPT.with(|s| s.borrow_mut().take()) {
        crate::plugins::prompt_done(callback, ok.then(|| text.to_string()));
    }
}

pub fn show_text(title: &str, text: &str) {
    let Some(ui) = ui() else { return };
    ui.set_textview_title(title.into());
    ui.set_textview_body(text.into());
    ui.set_textview_open(true);
}

pub fn show_chats(title: &str, peers: Vec<i64>) {
    let Some(ui) = ui() else { return };
    let Some(items) = with_app(|app| {
        let mut shown = Vec::new();
        let mut items = Vec::new();
        for peer in peers {
            if let Some(d) = app.dialog(peer) {
                items.push(app.dialog_item(d));
                shown.push(peer);
            }
        }
        CHATS.with(|c| *c.borrow_mut() = shown);
        items
    }) else {
        return;
    };
    if items.is_empty() {
        crate::menus::toast(oxigram_core::tr!("No chats yet"));
        return;
    }
    ui.set_chatpick_title(title.into());
    ui.set_chatpick_items(ModelRc::new(VecModel::from(items)));
    ui.set_chatpick_open(true);
}

fn pick(index: i32) {
    let peer = CHATS.with(|c| c.borrow().get(index as usize).copied());
    if let Some(ui) = ui() {
        ui.set_chatpick_open(false);
    }
    if let Some(peer) = peer {
        crate::open_chat(peer);
    }
}

fn want_avatar(index: i32) {
    if let Some(peer) = CHATS.with(|c| c.borrow().get(index as usize).copied()) {
        crate::request_avatar(peer);
    }
}

pub fn wire(window: &AppWindow) {
    window.on_prompt_done(prompt_done);
    window.on_textview_copy(|| {
        if let Some(ui) = ui() {
            ui.invoke_copy_text(ui.get_textview_body());
            crate::menus::toast(oxigram_core::tr!("Text copied"));
        }
    });
    window.on_chatpick_pick(pick);
    window.on_chatpick_avatar(want_avatar);
}
