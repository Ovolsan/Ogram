//! Emoji and Telegram sticker/GIF picker for the compose area.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use oxigram_core::actions::{self, ComposerMedia};
use oxigram_core::tr;
use slint::{Image, Model, ModelRc, SharedString, VecModel};

use crate::{AppWindow, PickerItem, PickerRow, format, menus, messages::Compose, run, tg, ui, with_app};

const EMOJI: &[&str] = &[
    "😀", "😃", "😄", "😁", "😅", "😂", "🤣", "🥲",
    "😊", "😇", "🙂", "🙃", "😉", "😍", "🥰", "😘",
    "😋", "😛", "😜", "🤪", "🤨", "🧐", "🤓", "😎",
    "🥳", "😏", "😒", "😞", "😔", "😟", "😕", "🙁",
    "🥺", "😢", "😭", "😤", "😠", "😡", "🤯", "😳",
    "🥵", "🥶", "😱", "😨", "🤔", "🤫", "🤭", "🫡",
    "😴", "🤤", "🥱", "🥴", "🤢", "🤮", "🤧", "😷",
    "👍", "👎", "👌", "✌️", "🤞", "🤟", "👋", "🙌",
    "👏", "🙏", "🤝", "💪", "❤️", "🧡", "💛", "💚",
    "💙", "💜", "🖤", "🤍", "💔", "🔥", "✨", "⭐",
    "🎉", "🎊", "👀", "💯", "✅", "❌", "⚠️", "💬",
    "🎵", "☕", "🍕", "🍔", "🐈", "🐕", "🌈", "🚀",
];

fn columns_for(tab: &str) -> usize {
    match tab {
        "stickers" => 4,
        "gifs" => 3,
        _ => 8,
    }
}

#[derive(Default)]
struct State {
    revision: u64,
    columns: usize,
    tab: String,
    assets: Vec<Arc<ComposerMedia>>,
    cached_stickers: Option<Vec<Arc<ComposerMedia>>>,
    cached_gifs: Option<Vec<Arc<ComposerMedia>>>,
    rows: Vec<Rc<VecModel<PickerItem>>>,
}

thread_local! {
    static PICKER: RefCell<State> = RefCell::new(State::default());
}

pub fn wire(window: &AppWindow) {
    window.on_picker_load(load);
    window.on_picker_pick(pick);
    window.on_picker_append(|text, emoji| {
        let mut text = text.to_string();
        text.push_str(&emoji);
        let len = text.len() as i32;
        if let Some(ui) = ui() {
            ui.invoke_insert_picker_text(text.into(), len);
        }
    });
    window.on_picker_thumb(|index| {
        slint::Timer::single_shot(Duration::ZERO, move || thumbnail(index));
    });
}

pub fn reset() {
    PICKER.with(|picker| {
        let mut state = picker.borrow_mut();
        state.revision = state.revision.wrapping_add(1);
        state.assets.clear();
        state.rows.clear();
    });
    if let Some(ui) = ui() {
        ui.set_picker_open(false);
        ui.set_picker_rows(Default::default());
        ui.set_picker_note(Default::default());
    }
}

fn show(tab: &str, assets: Vec<Arc<ComposerMedia>>, items: Vec<PickerItem>) {
    let Some(ui) = ui() else { return };
    let cols = columns_for(tab);
    let rows = items
        .chunks(cols)
        .map(|group| Rc::new(VecModel::from(group.to_vec())))
        .collect::<Vec<_>>();
    let model = rows
        .iter()
        .map(|row| PickerRow { items: ModelRc::from(row.clone()) })
        .collect::<Vec<_>>();
    PICKER.with(|picker| {
        let mut state = picker.borrow_mut();
        state.tab = tab.to_owned();
        state.columns = cols;
        state.assets = assets;
        state.rows = rows;
    });
    ui.set_picker_rows(ModelRc::new(VecModel::from(model)));
}

fn show_assets(tab: &str, assets: Vec<Arc<ComposerMedia>>) {
    let Some(ui) = ui() else { return };
    let stickers = tab == "stickers";
    let note = if assets.is_empty() {
        if stickers { tr!("No stickers found") } else { tr!("No saved GIFs") }
    } else {
        String::new()
    };
    let items = assets
        .iter()
        .enumerate()
        .map(|(index, asset)| PickerItem {
            index: index as i32,
            label: if stickers { asset.label.as_str().into() } else { "GIF".into() },
            remote: true,
            ..Default::default()
        })
        .collect();
    show(tab, assets, items);
    ui.set_picker_note(note.into());
}

#[cfg(test)]
pub fn preview_emoji(ui: &AppWindow) {
    ui.set_picker_tab("emoji".into());
    ui.set_picker_open(true);
    ui.set_picker_note(Default::default());
    let items: Vec<PickerItem> = EMOJI
        .iter()
        .map(|emoji| PickerItem { label: (*emoji).into(), ..Default::default() })
        .collect();
    let cols = columns_for("emoji");
    let rows = items
        .chunks(cols)
        .map(|group| PickerRow { items: ModelRc::new(VecModel::from(group.to_vec())) })
        .collect::<Vec<_>>();
    ui.set_picker_rows(ModelRc::new(VecModel::from(rows)));
}

fn load(tab: SharedString) {
    let Some(ui) = ui() else { return };
    let revision = PICKER.with(|picker| {
        let mut state = picker.borrow_mut();
        state.revision = state.revision.wrapping_add(1);
        state.revision
    });
    ui.set_picker_tab(tab.clone());
    ui.set_picker_open(true);
    ui.set_picker_note(Default::default());
    if tab == "emoji" {
        let items = EMOJI
            .iter()
            .map(|emoji| PickerItem { label: (*emoji).into(), ..Default::default() })
            .collect();
        show("emoji", Vec::new(), items);
        return;
    }
    let stickers = tab == "stickers";
    let cached = PICKER.with(|picker| {
        let state = picker.borrow();
        if stickers { state.cached_stickers.clone() } else { state.cached_gifs.clone() }
    });
    if let Some(assets) = cached {
        show_assets(tab.as_str(), assets);
        return;
    }
    show(tab.as_str(), Vec::new(), Vec::new());
    ui.set_picker_note(tr!("Loading…").into());
    run(
        async move { actions::composer_media(tg(), stickers).await },
        move |result| {
            let valid = PICKER.with(|picker| picker.borrow().revision == revision);
            let Some(ui) = crate::ui().filter(|ui| valid && ui.get_picker_open()) else {
                return;
            };
            match result {
                Ok(assets) => {
                    let assets: Vec<Arc<ComposerMedia>> = assets.into_iter().map(Arc::new).collect();
                    PICKER.with(|picker| {
                        let mut state = picker.borrow_mut();
                        if stickers {
                            state.cached_stickers = Some(assets.clone());
                        } else {
                            state.cached_gifs = Some(assets.clone());
                        }
                    });
                    show_assets(if stickers { "stickers" } else { "gifs" }, assets);
                }
                Err(err) => ui.set_picker_note(format::error(&err).into()),
            }
        },
    );
}

fn thumbnail(index: i32) {
    let Ok(index) = usize::try_from(index) else {
        return;
    };
    let job = PICKER.with(|picker| {
        let state = picker.borrow();
        let cols = state.columns.max(1);
        let asset = state.assets.get(index)?.clone();
        let row = state.rows.get(index / cols)?;
        let mut item = row.row_data(index % cols)?;
        if item.requested {
            return None;
        }
        item.requested = true;
        row.set_row_data(index % cols, item);
        let is_gif = state.tab == "gifs";
        Some((asset, state.revision, cols, is_gif))
    });
    let Some((asset, revision, cols, is_gif)) = job else { return };
    run(
        async move {
            let path = actions::composer_thumbnail(tg(), &asset).await.ok()?;
            tokio::task::spawn_blocking(move || {
                let image = crate::pictures::open_image(path).ok()?;
                let sized = if is_gif {
                    image.resize_to_fill(160, 112, image::imageops::FilterType::Triangle)
                } else {
                    image.thumbnail(128, 128)
                };
                Some(sized.to_rgba8())
            })
            .await
            .ok()
            .flatten()
        },
        move |result| {
            let Some(result) = result else { return };
            PICKER.with(|picker| {
                let state = picker.borrow();
                if state.revision != revision {
                    return;
                }
                let Some(row) = state.rows.get(index / cols) else {
                    return;
                };
                let Some(mut item) = row.row_data(index % cols) else {
                    return;
                };
                let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                    result.as_raw(),
                    result.width(),
                    result.height(),
                );
                item.image = Image::from_rgba8(pixels);
                item.ready = true;
                row.set_row_data(index % cols, item);
            });
        },
    );
}

fn pick(index: i32) {
    let Ok(index) = usize::try_from(index) else {
        return;
    };
    let Some(asset) = PICKER.with(|picker| picker.borrow().assets.get(index).cloned()) else {
        return;
    };
    let Some(Some((peer, generation, reply))) = with_app(|app| {
        let window = app.ui.upgrade()?;
        if !window.get_chat_can_post()
            || !window.get_picker_open()
            || matches!(app.compose, Compose::Edit(_))
        {
            return None;
        }
        let reply = match app.compose {
            Compose::Reply(id) => Some(id),
            _ => None,
        };
        window.set_picker_open(false);
        Some((app.chat?, app.generation, reply))
    }) else {
        return;
    };
    run(
        async move { actions::send_picker_media(tg(), peer, reply, &asset).await },
        move |result| match result {
            Ok(row) => with_app(|app| {
                if app.generation == generation && app.chat == Some(peer) {
                    app.add_message(row);
                    if reply.is_some_and(|id| matches!(app.compose, Compose::Reply(current) if current == id)) {
                        app.compose = Compose::None;
                        if let Some(ui) = app.ui.upgrade() {
                            ui.set_bar_mode(Default::default());
                        }
                    }
                }
            })
            .unwrap_or_default(),
            Err(err) => menus::toast(&format::error(&err)),
        },
    );
}
