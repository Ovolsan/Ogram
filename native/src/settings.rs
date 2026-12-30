//! "Экономия памяти": what costs memory and traffic, each switchable. Kept in
//! `native-settings.json` next to the keys, but never inside `config.json`,
//! which holds the API keys and is not ours to rewrite.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use oxigram_core::tr;
use serde::{Deserialize, Serialize};
use slint::{ModelRc, VecModel};

use crate::{AppWindow, SaverOption, menus, ui, with_app};

const FILE: &str = "native-settings.json";
/// How many chats from the top get their history fetched ahead of time.
pub const PREFETCH_CHATS: usize = 10;
/// Matches the first page a chat loads when opened.
pub const PREFETCH_PAGE: usize = 50;

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Remembers the config folder; call once at startup.
pub fn set_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// The config folder, once `set_dir` has run.
pub fn dir() -> Option<&'static Path> {
    DIR.get().map(PathBuf::as_path)
}

/// Same keys and defaults as the WebView client's settings.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub avatars: bool,
    #[serde(rename = "autoloadImages")]
    pub autoload_images: bool,
    #[serde(rename = "autoplayGifs")]
    pub autoplay_gifs: bool,
    #[serde(rename = "loadStickers")]
    pub load_stickers: bool,
    #[serde(rename = "customEmoji")]
    pub custom_emoji: bool,
    #[serde(rename = "prefetchChats")]
    pub prefetch_chats: bool,
    /// OpenGL renderer instead of the software one; read once at start-up.
    #[serde(rename = "gpuRender")]
    pub gpu_render: bool,
    /// "Выключить все уведомления": no system notifications at all.
    #[serde(rename = "muteAll")]
    pub mute_all: bool,
    /// Start with the system, hidden in the tray.
    pub autostart: bool,
    /// The light look (as in the WebView build); dark by default.
    #[serde(rename = "lightTheme")]
    pub light_theme: bool,
    /// Telegram Web K look (graphite panels + lavender-purple accent).
    #[serde(rename = "webkTheme")]
    pub webk_theme: bool,
    /// The look of Best-keyboard, Best-Inventory and HTML Note (dark panels,
    /// one blue accent, no rounded corners); wins over Web K.
    #[serde(rename = "bestTheme")]
    pub best_theme: bool,
    /// "small", "normal" or "large" message text.
    #[serde(rename = "textSize")]
    pub text_size: String,
    /// "Проверять обновления автоматически": one request a day to GitHub.
    #[serde(rename = "autoUpdate")]
    pub auto_update: bool,
    /// When the last check ran (Unix seconds).
    #[serde(rename = "updateChecked")]
    pub update_checked: i64,
    /// A version the user chose to skip: no badge or dot for it.
    #[serde(rename = "updateSkip")]
    pub update_skip: String,
    /// Minutes of idle time before the passcode locks the app (0 = never).
    #[serde(rename = "autoLock")]
    pub auto_lock: u32,
    /// "" (the system's), "en", "ru" or "uk".
    pub language: String,
    /// Player volume (0.0..=1.0), remembered across runs.
    #[serde(rename = "playerVolume")]
    pub player_volume: f32,
    /// Player repeat mode: "off", "all", or "one".
    #[serde(rename = "playerRepeat")]
    pub player_repeat: String,
    /// Custom UI scale set by Ctrl+wheel; `None` uses `text_size`.
    #[serde(rename = "uiScale")]
    pub ui_scale: Option<f32>,
    /// Single-column compact layout for small screens and handhelds.
    #[serde(rename = "compactMode")]
    pub compact_mode: bool,
    /// User-dragged chat sidebar width in logical pixels (76..=480).
    #[serde(rename = "sidebarWidth")]
    pub sidebar_width: Option<i32>,
    /// Best messages: bubbles take the whole width of the chat.
    #[serde(rename = "bmWide")]
    pub bm_wide: bool,
    /// Best messages: no avatar column in groups and private chats.
    #[serde(rename = "bmHideAvatarsChats")]
    pub bm_hide_avatars_chats: bool,
    /// Best messages: no avatars of channels (posts sent as a channel, comments).
    #[serde(rename = "bmHideAvatarsChannels")]
    pub bm_hide_avatars_channels: bool,
    /// Best messages: the sender's name above incoming photos, videos and albums.
    #[serde(rename = "bmSenderOnMedia")]
    pub bm_sender_on_media: bool,
    /// Best messages: album tiles fill the free width of the bubble.
    #[serde(rename = "bmFillAlbum")]
    pub bm_fill_album: bool,
    /// Best messages: media size in percent (20..=100, step 5).
    #[serde(rename = "bmMediaPercent")]
    pub bm_media_percent: u32,
    /// Module "Best messages": avatars, names above media, album and media size.
    #[serde(rename = "modBest")]
    pub mod_best: bool,
    /// Module "Палец и перо": long press, the pen button, finger scrolling.
    #[serde(rename = "modTouch")]
    pub mod_touch: bool,
    /// Module "Серые функции" (ghost mode).
    #[serde(rename = "modGhost")]
    pub mod_ghost: bool,
    /// Ghost: opening a chat does not mark it read.
    #[serde(rename = "ghostNoRead")]
    pub ghost_no_read: bool,
    /// Ghost: "offline" is sent after each message, so others do not see
    /// "в сети".
    #[serde(rename = "ghostOffline")]
    pub ghost_offline: bool,
    /// Ghost: a message deleted by someone else stays, marked «удалено».
    #[serde(rename = "ghostKeepDeleted")]
    pub ghost_keep_deleted: bool,
    /// Ghost: the earlier texts of edited messages are kept.
    #[serde(rename = "ghostKeepEdits")]
    pub ghost_keep_edits: bool,
    /// Ghost: sending a message in a chat marks it read.
    #[serde(rename = "ghostReadOnSend")]
    pub ghost_read_on_send: bool,
}

impl Settings {
    /// Best messages settings as they act: all off while the module is off.
    pub fn bm_hide_chats(&self) -> bool {
        self.mod_best && self.bm_hide_avatars_chats
    }
    pub fn bm_hide_channels(&self) -> bool {
        self.mod_best && self.bm_hide_avatars_channels
    }
    pub fn bm_sender_media(&self) -> bool {
        self.mod_best && self.bm_sender_on_media
    }
    pub fn bm_fill(&self) -> bool {
        self.mod_best && self.bm_fill_album
    }
    pub fn bm_percent(&self) -> u32 {
        if self.mod_best { self.bm_media_percent } else { 100 }
    }
    pub fn ghost_reads_hidden(&self) -> bool {
        self.mod_ghost && self.ghost_no_read
    }
    pub fn ghost_stays_offline(&self) -> bool {
        self.mod_ghost && self.ghost_offline
    }
    pub fn ghost_keeps_deleted(&self) -> bool {
        self.mod_ghost && self.ghost_keep_deleted
    }
    pub fn ghost_keeps_edits(&self) -> bool {
        self.mod_ghost && self.ghost_keep_edits
    }
    pub fn ghost_reads_on_send(&self) -> bool {
        self.mod_ghost && self.ghost_read_on_send
    }
}

/// Media size in percent, snapped to 5 % steps inside 20..=100.
pub fn normalize_percent(value: f32) -> u32 {
    if !value.is_finite() {
        return 100;
    }
    (((value / 5.0).round() * 5.0) as i64).clamp(20, 100) as u32
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            avatars: true,
            autoload_images: true,
            autoplay_gifs: true,
            load_stickers: true,
            custom_emoji: false,
            prefetch_chats: true,
            gpu_render: false,
            mute_all: false,
            autostart: false,
            light_theme: false,
            webk_theme: true,
            best_theme: true,
            text_size: "normal".to_owned(),
            auto_update: true,
            update_checked: 0,
            update_skip: String::new(),
            auto_lock: 60,
            language: String::new(),
            player_volume: 1.0,
            player_repeat: "off".to_owned(),
            ui_scale: None,
            compact_mode: false,
            sidebar_width: None,
            bm_wide: true,
            bm_hide_avatars_chats: false,
            bm_hide_avatars_channels: false,
            bm_sender_on_media: true,
            bm_fill_album: true,
            bm_media_percent: 100,
            mod_best: true,
            mod_touch: true,
            mod_ghost: false,
            ghost_no_read: true,
            ghost_offline: true,
            ghost_keep_deleted: true,
            ghost_keep_edits: true,
            ghost_read_on_send: false,
        }
    }
}

impl Settings {
    /// Defaults when the file is missing or unreadable.
    pub fn load_from(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, dir: &Path) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            // Kept for this session only if the disk refuses.
            let _ = std::fs::write(dir.join(FILE), text);
        }
    }

    pub fn load() -> Self {
        DIR.get().map(|dir| Self::load_from(dir)).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(dir) = DIR.get() {
            self.save_to(dir);
        }
    }

    fn flag(&mut self, key: &str) -> Option<&mut bool> {
        Some(match key {
            "avatars" => &mut self.avatars,
            "autoloadImages" => &mut self.autoload_images,
            "autoplayGifs" => &mut self.autoplay_gifs,
            "loadStickers" => &mut self.load_stickers,
            "customEmoji" => &mut self.custom_emoji,
            "prefetchChats" => &mut self.prefetch_chats,
            "gpuRender" => &mut self.gpu_render,
            "muteAll" => &mut self.mute_all,
            "autostart" => &mut self.autostart,
            "lightTheme" => &mut self.light_theme,
            "webkTheme" => &mut self.webk_theme,
            "bestTheme" => &mut self.best_theme,
            "autoUpdate" => &mut self.auto_update,
            "compactMode" => &mut self.compact_mode,
            "bmWide" => &mut self.bm_wide,
            "bmHideAvatarsChats" => &mut self.bm_hide_avatars_chats,
            "bmHideAvatarsChannels" => &mut self.bm_hide_avatars_channels,
            "bmSenderOnMedia" => &mut self.bm_sender_on_media,
            "bmFillAlbum" => &mut self.bm_fill_album,
            "modBest" => &mut self.mod_best,
            "modTouch" => &mut self.mod_touch,
            "modGhost" => &mut self.mod_ghost,
            "ghostNoRead" => &mut self.ghost_no_read,
            "ghostOffline" => &mut self.ghost_offline,
            "ghostKeepDeleted" => &mut self.ghost_keep_deleted,
            "ghostKeepEdits" => &mut self.ghost_keep_edits,
            _ => return None,
        })
    }

    /// The rows of the saver window.
    pub fn options(&self) -> Vec<SaverOption> {
        let mut copy = self.clone();
        let rows = [
            ("avatars", tr!("Profile pictures"), tr!("Without them, a coloured circle with a letter.")),
            ("autoloadImages", tr!("Load images automatically"), tr!("Without this, an image or a video preview loads on click. Works together with pictures.")),
            ("autoplayGifs", tr!("Play GIFs and stickers"), tr!("Without this, they stay still until you open them. Works together with pictures.")),
            ("loadStickers", tr!("Load stickers"), tr!("Without this, stickers are not downloaded and show as a text placeholder.")),
            ("customEmoji", tr!("Custom emoji in reactions"), tr!("The pictures of such reactions; click to add the same one. Without this, a single ✨ with the total count. Works together with reactions.")),
            ("prefetchChats", tr!("Preload top chats"), tr!("The top ten chats open at once, without waiting for the network.")),
            ("gpuRender", tr!("GPU rendering"), tr!("Smoother scrolling and colour emoji, but the OpenGL driver adds about 75 MB of RAM. Applies after a restart.")),
            ("muteAll", tr!("Turn off all notifications"), tr!("System notifications about new messages are not shown.")),
            ("autostart", tr!("Start with the system"), tr!("Ogram starts when you sign in to the system and waits in the tray; the window does not open.")),
            ("lightTheme", tr!("Light theme"), tr!("A light look instead of the dark one.")),
            ("webkTheme", tr!("Telegram Web K theme"), tr!("Dark graphite look with purple accent inspired by Telegram Web K.")),
            ("autoUpdate", tr!("Check for updates automatically"), tr!("Once a day, one request to GitHub, through the proxy if one is set.")),
            ("compactMode", tr!("Compact mode"), tr!("Single-column layout: shows either the chat list or the open chat. Good for small screens and handhelds.")),
        ];
        rows.into_iter()
            .map(|(key, title, note)| SaverOption {
                on: copy.flag(key).is_some_and(|f| *f),
                key: key.into(),
                title: title.as_str().into(),
                group: group(key).into(),
                // About 34 characters fit a line of the settings column.
                note_lines: (note.chars().count() as i32 + 33) / 34,
                note: note.as_str().into(),
            })
            .collect()
    }
}

/// The settings page an option is on.
fn group(key: &str) -> &'static str {
    match key {
        "muteAll" => "notifications",
        "gpuRender" | "autostart" | "lightTheme" | "webkTheme" | "autoUpdate" | "compactMode" => "general",
        _ => "data",
    }
}

/// "Как в системе" or the language's own name.
pub fn language_label(setting: &str) -> String {
    match crate::i18n::LANGUAGES.iter().find(|(code, _)| *code == setting) {
        Some((_, name)) => (*name).to_owned(),
        None => oxigram_core::tr!("As in the system"),
    }
}

/// "Язык": saves the chosen language code (`""` = system, or one of `i18n::LANGUAGES`).
fn select_language(code: slint::SharedString) {
    let valid = if crate::i18n::LANGUAGES.iter().any(|(c, _)| *c == code.as_str()) {
        code.as_str()
    } else {
        ""
    };
    let Some(setting) = with_app(|app| {
        if app.settings.language == valid {
            return None;
        }
        app.settings.language = valid.to_owned();
        app.settings.save();
        Some(app.settings.language.clone())
    })
    .flatten() else {
        return;
    };
    crate::i18n::set_language(&setting);
    if let Some(ui) = ui() {
        ui.set_language_label(language_label(&setting).into());
        ui.set_language_code(setting.into());
    }
    crate::relabel();
}

pub fn wire(window: &AppWindow) {
    window.on_cycle_text_size(cycle_text_size);
    window.on_search_settings(|text| search(&text));
    window.on_settings_hit_pick(search_pick);
    window.on_zoom_ui(zoom_ui);
    window.on_save_sidebar_width(|width| {
        let clamped = (width.round() as i32).clamp(76, 480);
        with_app(|app| {
            app.settings.sidebar_width = Some(clamped);
            app.settings.save();
        });
    });
    let lang = Settings::load().language;
    window.on_select_language(select_language);
    window.set_language_label(language_label(&lang).into());
    window.set_language_code(lang.into());
    apply_look(window);
    // "Экономия памяти" in the burger menu opens the settings on that page.
    window.on_open_saver(|| {
        if let Some(ui) = ui() {
            fill(&ui);
            ui.set_cache_text(crate::menus::format_size(crate::tg().cache_size()).into());
            ui.set_settings_page("data".into());
            ui.set_settings_open(true);
        }
    });
    // Best messages: the media size slider (20..=100 %, step 5).
    window.on_set_bm_media_percent(|value| {
        let percent = normalize_percent(value);
        let changed = with_app(|app| {
            let changed = app.settings.bm_media_percent != percent;
            app.settings.bm_media_percent = percent;
            changed
        })
        .unwrap_or(false);
        if let Some(ui) = ui() {
            ui.set_bm_media_percent(percent as i32);
        }
        if changed {
            crate::pictures::schedule_best();
        }
    });
    window.on_saver_toggle(|key| {
        let Some(Some(on)) = with_app(|app| {
            let flag = app.settings.flag(&key)?;
            *flag = !*flag;
            let on = *flag;
            app.settings.save();
            Some(on)
        }) else {
            return;
        };
        if let Some(ui) = ui() {
            fill(&ui);
        }
        match key.as_str() {
            "avatars" => apply_avatars(on),
            "muteAll" => crate::notify::set_mute_all(on),
            "autostart" => crate::autostart::set(on),
            "prefetchChats" if on => crate::prefetch_top(),
            "lightTheme" | "webkTheme" | "bestTheme" => {
                if let Some(ui) = ui() {
                    apply_look(&ui);
                }
            }
            "compactMode" => {
                if let Some(ui) = ui() {
                    ui.set_compact_mode(on);
                }
            }
            // Custom emoji reactions: pictures, or one ✨ for all of them.
            "customEmoji" => {
                with_app(|app| {
                    if !on {
                        crate::reactions::drop_pictures(app);
                    }
                    app.refresh_all_rows();
                });
            }
            // Cells waiting for a click start loading, or the other way round.
            "autoloadImages" | "loadStickers" => {
                with_app(|app| app.refresh_all_rows());
            }
            "modTouch" => crate::touch::set_enabled(on),
            "modGhost" | "ghostOffline" | "ghostKeepDeleted" | "ghostKeepEdits" => crate::ghost::changed(),
            // Best messages: geometry of every bubble changes.
            "modBest" | "bmWide" | "bmHideAvatarsChats" | "bmHideAvatarsChannels" | "bmSenderOnMedia" | "bmFillAlbum" => {
                if let Some(ui) = ui() {
                    apply_look(&ui);
                }
                crate::pictures::apply_best();
            }
            _ => {}
        }
    });
}

/// What the enabled plugins switch on (see plugins.rs), copied into the
/// settings the rest of Ogram reads, then put on screen.
pub fn apply_features(f: &crate::plugins::Features) {
    with_app(|app| {
        let s = &mut app.settings;
        s.mod_best = true;
        s.bm_wide = f.wide_messages;
        s.bm_hide_avatars_chats = f.hide_avatars_chats;
        s.bm_hide_avatars_channels = f.hide_avatars_channels;
        s.bm_sender_on_media = f.sender_on_media;
        s.bm_fill_album = f.fill_album;
        s.bm_media_percent = f.media_percent;
        s.best_theme = f.best_theme;
        s.mod_touch = f.touch;
        s.mod_ghost = true;
        s.ghost_no_read = f.ghost_no_read;
        s.ghost_read_on_send = f.ghost_read_on_send;
        s.ghost_offline = f.ghost_offline;
        s.ghost_keep_deleted = f.keep_deleted;
        s.ghost_keep_edits = f.keep_edits;
        s.save();
    });
    if let Some(ui) = ui() {
        apply_look(&ui);
    }
    crate::touch::set_enabled(f.touch);
    crate::ghost::changed();
    crate::pictures::apply_best();
}

/// "Поиск по настройкам": pages, Ogram's switches and the plugins' settings
/// whose words have the query.
fn search(query: &str) {
    let Some(ui) = ui() else { return };
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        ui.set_settings_hits(ModelRc::new(VecModel::from(Vec::<crate::SettingHit>::new())));
        return;
    }
    let has = |text: &str| text.to_lowercase().contains(&query);
    let page_name = |page: &str| match page {
        "notifications" => tr!("Notifications"),
        "data" => tr!("Data and Storage"),
        "general" => tr!("General"),
        "plugins" => tr!("Plugins"),
        "about" => tr!("About"),
        "passcode" => tr!("Passcode"),
        _ => tr!("Settings"),
    };
    let mut hits = Vec::new();
    for page in ["notifications", "data", "general", "plugins", "about", "passcode"] {
        let title = page_name(page);
        if has(&title) {
            hits.push(crate::SettingHit {
                kind: "page".into(),
                key: page.into(),
                title: title.as_str().into(),
                place: tr!("Section").as_str().into(),
                ..Default::default()
            });
        }
    }
    for (label, page) in [(tr!("Language"), "general"), (tr!("Text size"), "general"), (tr!("Clear"), "data")] {
        if has(&label) {
            hits.push(crate::SettingHit {
                kind: "page".into(),
                key: page.into(),
                title: label.as_str().into(),
                place: page_name(page).as_str().into(),
                ..Default::default()
            });
        }
    }
    let options = with_app(|app| app.settings.options()).unwrap_or_default();
    for option in options {
        if has(&option.title) || has(&option.note) {
            hits.push(crate::SettingHit {
                kind: "option".into(),
                key: option.key.clone(),
                title: option.title.clone(),
                note: option.note.clone(),
                place: page_name(&option.group).as_str().into(),
                on: option.on,
                ..Default::default()
            });
        }
    }
    for (plugin, name, row) in crate::plugins::search(&query) {
        hits.push(crate::SettingHit {
            kind: if row.kind == "switch" { "plugin".into() } else { "plugin-page".into() },
            plugin: plugin.into(),
            key: row.key.clone(),
            title: row.title.clone(),
            note: row.note.clone(),
            place: format!("{} → {name}", tr!("Plugins")).into(),
            on: row.on,
        });
    }
    ui.set_settings_hits(ModelRc::new(VecModel::from(hits)));
}

fn search_pick(hit: crate::SettingHit) {
    let Some(ui) = ui() else { return };
    match hit.kind.as_str() {
        "page" => {
            ui.set_settings_search("".into());
            search("");
            ui.set_settings_page(hit.key);
        }
        "option" => {
            ui.invoke_saver_toggle(hit.key);
            search(&ui.get_settings_search());
        }
        "plugin" => {
            crate::plugins::set_bool(&hit.plugin, &hit.key);
            // The value is saved at once; the list shows it now.
            search(&ui.get_settings_search());
        }
        _ => {
            ui.set_settings_search("".into());
            search("");
            crate::plugins::open_page(&hit.plugin);
        }
    }
}

/// The message text scale of a "Text size" choice (slightly more compact by default).
fn scale(size: &str) -> f32 {
    match size {
        "small" => 0.82,
        "large" => 1.05,
        _ => 0.9,
    }
}

fn size_label(size: &str) -> String {
    match size {
        "small" => tr!("Small"),
        "large" => tr!("Large"),
        _ => tr!("Normal"),
    }
}

/// Puts the theme and the text size from the settings on screen.
pub fn apply_look(ui: &AppWindow) {
    use slint::ComponentHandle;
    let Some((light, webk, best, size, ui_scale, compact, sidebar_width, bm_wide, bm_percent)) = with_app(|app| {
        (
            app.settings.light_theme,
            app.settings.webk_theme,
            app.settings.best_theme,
            app.settings.text_size.clone(),
            app.settings.ui_scale,
            app.settings.compact_mode,
            app.settings.sidebar_width,
            app.settings.bm_wide,
            app.settings.bm_percent(),
        )
    }) else {
        return;
    };
    let theme = ui.global::<crate::Theme>();
    theme.set_light(light);
    // The Best look keeps the docked panels of the classic layout.
    theme.set_webk(webk && !best);
    theme.set_best(best);
    crate::set_square_avatars(best);
    theme.set_scale(ui_scale.unwrap_or_else(|| scale(&size)));
    ui.set_text_size_label(size_label(&size).into());
    ui.set_compact_mode(compact);
    ui.set_bm_wide(bm_wide);
    ui.set_bm_media_percent(normalize_percent(bm_percent as f32) as i32);
    let default_sidebar = if webk && !best { 344 } else if best { 320 } else { 378 };
    ui.set_sidebar_width(sidebar_width.unwrap_or(default_sidebar).clamp(76, 480) as f32);
}

/// Adjusts the interface scale with Ctrl+wheel over the chat or chat list.
fn zoom_ui(delta: f32) {
    if delta == 0.0 {
        return;
    }
    with_app(|app| {
        let current = app.settings.ui_scale.unwrap_or_else(|| scale(&app.settings.text_size));
        let step = if delta > 0.0 { 0.05 } else { -0.05 };
        let next = ((current + step).clamp(0.6, 1.6) * 100.0).round() / 100.0;
        app.settings.ui_scale = Some(next);
        app.settings.save();
    });
    if let Some(ui) = ui() {
        apply_look(&ui);
    }
}

/// "Размер текста" in the settings: normal → large → small → normal.
fn cycle_text_size() {
    with_app(|app| {
        let next = match app.settings.text_size.as_str() {
            "normal" => "large",
            "large" => "small",
            _ => "normal",
        };
        app.settings.text_size = next.to_owned();
        app.settings.ui_scale = None;
        app.settings.save();
    });
    if let Some(ui) = ui() {
        apply_look(&ui);
    }
}

pub(crate) fn fill(ui: &AppWindow) {
    let Some((options, best, ghost)) =
        with_app(|app| (app.settings.options(), app.settings.mod_best, app.settings.mod_ghost))
    else {
        return;
    };
    ui.set_saver_options(ModelRc::new(VecModel::from(options)));
    ui.set_mod_best(best);
    ui.set_mod_ghost(ghost);
}

/// Off drops every decoded photo; on lets the rows ask for theirs again.
fn apply_avatars(on: bool) {
    with_app(|app| {
        if !on {
            app.avatars.clear();
            app.avatar_order.clear();
            app.avatar_pending.clear();
        }
        // Rebuilding the model re-creates the visible rows, which ask for
        // their photos again through `want-avatar`.
        app.refresh_dialogs();
        if let Some(ui) = app.ui.upgrade() {
            app.show_chat_photo(&ui);
            if !on {
                ui.set_me_has_photo(false);
            }
        }
    });
    if on {
        menus::reload_me_photo();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oxigram-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = temp("missing");
        assert_eq!(Settings::load_from(&dir), Settings::default());
    }

    #[test]
    fn garbled_file_gives_defaults() {
        let dir = temp("garbled");
        std::fs::write(dir.join(FILE), "{ not json").unwrap();
        assert_eq!(Settings::load_from(&dir), Settings::default());
    }

    #[test]
    fn unknown_and_missing_fields_are_tolerated() {
        let dir = temp("partial");
        std::fs::write(dir.join(FILE), r#"{"avatars": false, "future": 1}"#).unwrap();
        let loaded = Settings::load_from(&dir);
        assert!(!loaded.avatars);
        assert!(loaded.prefetch_chats && !loaded.custom_emoji);
    }

    #[test]
    fn round_trip() {
        let dir = temp("round");
        let mut s = Settings::default();
        s.avatars = false;
        s.custom_emoji = true;
        s.save_to(&dir);
        assert_eq!(Settings::load_from(&dir), s);
    }

    #[test]
    fn gpu_render_is_off_by_default() {
        assert!(!Settings::default().gpu_render);
        let dir = temp("gpu");
        std::fs::write(dir.join(FILE), r#"{"gpuRender": true}"#).unwrap();
        assert!(Settings::load_from(&dir).gpu_render);
    }

    #[test]
    fn every_option_maps_to_a_flag() {
        let mut s = Settings::default();
        for option in s.options() {
            assert!(s.flag(&option.key).is_some());
        }
    }
}
