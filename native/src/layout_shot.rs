//! Renders the main window offscreen to PNG files, to check the layout at a
//! given window size without a screen. Run by hand:
//! `OXIGRAM_SHOT_DIR=some/folder cargo test -p oxigram-native layout_shot -- --ignored`

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{AppWindow, DialogItem, ProfileLine};

struct Offscreen(Rc<MinimalSoftwareWindow>);

thread_local! {
    static CLIPBOARD: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }

    fn set_clipboard_text(&self, text: &str, clipboard: slint::platform::Clipboard) {
        if clipboard == slint::platform::Clipboard::DefaultClipboard {
            CLIPBOARD.with(|c| *c.borrow_mut() = text.to_owned());
        }
    }

    fn clipboard_text(&self, clipboard: slint::platform::Clipboard) -> Option<String> {
        (clipboard == slint::platform::Clipboard::DefaultClipboard).then(|| CLIPBOARD.with(|c| c.borrow().clone()))
    }
}

fn save(window: &MinimalSoftwareWindow, width: u32, height: u32, path: &std::path::Path) {
    let mut buffer = vec![Rgb565Pixel(0); (width * height) as usize];
    window.request_redraw();
    window.draw_if_needed(|renderer| {
        renderer.render(&mut buffer, width as usize);
    });
    let mut image = image::RgbImage::new(width, height);
    for (pixel, px) in image.pixels_mut().zip(&buffer) {
        let v = px.0;
        let r = ((v >> 11) & 0x1f) as u8;
        let g = ((v >> 5) & 0x3f) as u8;
        let b = (v & 0x1f) as u8;
        *pixel = image::Rgb([r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]);
    }
    image.save(path).unwrap();
}

#[test]
#[ignore]
fn layout_shot() {
    let Ok(dir) = std::env::var("OXIGRAM_SHOT_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    ui.set_stage("ready".into());
    let dialogs: Vec<DialogItem> = (0..14)
        .map(|i| DialogItem {
            title: format!("Чат {i} 🇩🇪🇫🇷 с длинным названием").into(),
            initial: "Ч".into(),
            preview: "Последнее сообщение в этом чате, довольно длинное, чтобы обрезаться".into(),
            time: "12:34".into(),
            unread: if i % 3 == 0 { 5 } else { 0 },
            kind: "channel".into(),
            active: i == 2,
            ..Default::default()
        })
        .collect();
    ui.set_dialogs(ModelRc::new(VecModel::from(dialogs)));
    ui.set_chat_open(true);
    ui.set_chat_title("Канал 🇷🇺🇺🇦🇰🇿🏴󠁧󠁢󠁥󠁮󠁧󠁿 с длинным названием 😀".into());
    let lines = vec![
        ProfileLine {
            kind: "bio".into(),
            value: "Описание канала: https://example.com/a/very/long/link/without/any/spaces/that/goes/on/and/on/and/on/forever".into(),
            label: "Описание".into(),
        },
        ProfileLine { kind: "username".into(), value: "@channel_name".into(), label: "Ссылка".into() },
    ];
    ui.set_info_lines(ModelRc::new(VecModel::from(lines)));
    let messages: Vec<crate::MessageItem> = (0..4)
        .map(|i| crate::MessageItem {
            id: i,
            text: "Пост канала с довольно длинным текстом, чтобы он переносился на несколько строк и занимал ширину колонки целиком. https://example.com/very/long/link/without/spaces/at/all/that/goes/on/and/on".into(),
            time: "12:00".into(),
            wide: i % 2 == 0,
            outgoing: i == 3,
            multiline: true,
            tail: true,
            media: if i == 5 { "Фото".into() } else { "".into() },
            linked: i == 1,
            buttons: if i == 2 {
                let key = |text: &str, link: bool, row: i32, col: i32| crate::KeyButton { text: text.into(), link, row, col };
                ModelRc::new(VecModel::from(vec![
                    crate::ButtonRow { items: ModelRc::new(VecModel::from(vec![key("Купить", false, 0, 0), key("Сайт", true, 0, 1)])) },
                    crate::ButtonRow { items: ModelRc::new(VecModel::from(vec![key("Подробнее о магазине", false, 1, 0)])) },
                ]))
            } else {
                Default::default()
            },
            reply: i >= 2,
            reply_who: if i == 3 { "Вы".into() } else { "Иван Петров".into() },
            reply_text: "Текст сообщения, на которое ответили, длинный, чтобы обрезаться в одну строку".into(),
            rich: if i == 1 {
                let text = "Ссылки: example.com/page и скрытая ссылка, @durov, #новости 😀\n\n  Вторая строка (1. не список) *не жирный*";
                let entities = [
                    oxigram_core::store::chats::Entity { kind: "url".into(), offset: 8, length: 16, target: None },
                    oxigram_core::store::chats::Entity {
                        kind: "textUrl".into(),
                        offset: 27,
                        length: 14,
                        target: Some("https://x.org".into()),
                    },
                    oxigram_core::store::chats::Entity { kind: "mention".into(), offset: 43, length: 6, target: None },
                    oxigram_core::store::chats::Entity { kind: "hashtag".into(), offset: 51, length: 8, target: None },
                ];
                slint::StyledText::from_markdown(&crate::links::markdown(text, &entities).unwrap()).unwrap()
            } else {
                Default::default()
            },
            media_w: if i == 5 { 600.0 } else { 0.0 },
            media_h: if i == 5 { 400.0 } else { 0.0 },
            files: if i >= 2 {
                ModelRc::new(VecModel::from(
                    (0..3)
                        .map(|state| crate::FileItem {
                            id: i,
                            name: format!("Отчёт за квартал номер {state} с длинным именем.pdf").into(),
                            ext: "PDF".into(),
                            size: if state == 1 { "0,4 МБ из 1,2 МБ".into() } else { "1,2 МБ".into() },
                            state,
                            progress: 0.33,
                        })
                        .collect::<Vec<_>>(),
                ))
            } else {
                Default::default()
            },
            ..Default::default()
        })
        .collect();
    ui.set_messages(ModelRc::new(VecModel::from(messages)));
    ui.set_info_title("Канал".into());
    for (width, height) in [(1690u32, 900u32), (1352, 800), (1170, 800), (1100, 800), (900, 700)] {
        window.set_size(slint::PhysicalSize::new(width, height));
        ui.show().unwrap();
        for open in [false, true] {
            ui.set_info_open(open);
            save(&window, width, height, &dir.join(format!("shot-{width}-{}.png", if open { "info" } else { "plain" })));
        }
    }
    // The proxy window, with a server and with the WebSocket bypass.
    window.set_size(slint::PhysicalSize::new(1100, 800));
    ui.set_info_open(false);
    ui.set_proxy_open(true);
    ui.set_proxy_enabled(true);
    for kind in ["socks5", "websocket"] {
        ui.set_proxy_kind(kind.into());
        save(&window, 1100, 800, &dir.join(format!("shot-proxy-{kind}.png")));
    }
    // A newer version: the badge, then "О программе" while downloading.
    ui.set_proxy_open(false);
    ui.set_update_version("0.3.1".into());
    save(&window, 1100, 800, &dir.join("shot-update-badge.png"));
    ui.set_version("0.3.0".into());
    ui.set_update_busy(true);
    ui.set_update_progress(0.4);
    ui.set_update_status("Скачивание… 2,8 МБ из 7,1 МБ".into());
    ui.set_settings_page("about".into());
    ui.set_settings_open(true);
    save(&window, 1100, 800, &dir.join("shot-update-about.png"));
    // "Код-пароль", off and on.
    ui.set_settings_page("passcode".into());
    ui.set_auto_lock_text("через 1 ч".into());
    for on in [false, true] {
        ui.set_passcode_on(on);
        save(&window, 1100, 800, &dir.join(format!("shot-passcode-{on}.png")));
    }
    // The lock screen.
    ui.set_settings_open(false);
    ui.set_stage("locked".into());
    ui.set_error("Неверный код-пароль".into());
    save(&window, 1100, 800, &dir.join("shot-locked.png"));

    // Sign-in: the code step, the QR step.
    ui.set_stage("code".into());
    ui.set_code_hint("The code was sent to the Telegram app on your other device (+380 67 123 45 67): look in the chat with Telegram.".into());
    ui.set_resend_text("Send the code by SMS (0:42)".into());
    save(&window, 1100, 800, &dir.join("shot-code.png"));
    let (path, size) = oxigram_core::login::qr_path("tg://login?token=AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA").unwrap();
    ui.set_qr_path(path.into());
    ui.set_qr_size(size);
    ui.set_stage("qr".into());
    save(&window, 1100, 800, &dir.join("shot-qr.png"));

    // Each language: the chat with the profile, the general settings, the
    // phone step with the country list.
    ui.set_error("".into());
    for code in ["en", "ru", "uk"] {
        crate::i18n::set_language(code);
        ui.set_stage("ready".into());
        ui.set_info_open(true);
        save(&window, 1100, 800, &dir.join(format!("shot-lang-{code}-chat.png")));
        ui.set_info_open(false);
        ui.set_settings_page("general".into());
        ui.set_settings_open(true);
        save(&window, 1100, 800, &dir.join(format!("shot-lang-{code}-settings.png")));
        ui.set_settings_page("main".into());
        save(&window, 1100, 800, &dir.join(format!("shot-lang-{code}-settings-main.png")));
        ui.set_settings_open(false);
        ui.set_stage("phone".into());
        crate::phone::set_country(&ui, crate::countries::by_iso("UA"));
        save(&window, 1100, 800, &dir.join(format!("shot-lang-{code}-phone.png")));
        let items: Vec<crate::CountryItem> = crate::countries::all()
            .iter()
            .take(12)
            .map(|c| crate::CountryItem {
                flag: crate::countries::flag(c.iso).into(),
                name: oxigram_core::i18n::tr(c.name).into(),
                dial: format!("+{}", c.dial).into(),
            })
            .collect();
        ui.set_country_items(ModelRc::new(VecModel::from(items)));
        ui.set_country_open(true);
        save(&window, 1100, 800, &dir.join(format!("shot-lang-{code}-countries.png")));
        ui.set_country_open(false);
    }
}

#[test]
#[ignore]
fn readme_shot() {
    let Ok(dir) = std::env::var("OXIGRAM_SHOT_DIR") else { return };
    let path = std::path::PathBuf::from(dir).join("screenshot.png");
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    crate::i18n::set_language("en");
    let ui = AppWindow::new().unwrap();
    crate::i18n::set_language("en");
    ui.set_stage("ready".into());
    ui.set_folder_tabs(ModelRc::new(VecModel::from(vec![
        crate::FolderTab { title: "All Chats".into(), unread: 0, on: true },
        crate::FolderTab { title: "Work".into(), unread: 3, on: false },
        crate::FolderTab { title: "Channels".into(), unread: 12, on: false },
    ])));
    ui.set_archived_count(18);
    ui.set_archived_label("18 chats".into());
    let ver = env!("CARGO_PKG_VERSION");
    let news_preview = format!("v{ver} is live with rich formatting");
    let dialogs = vec![
        ("Oxigram News", "O", news_preview.as_str(), "14:20", 0, true, false, 1i64),
        ("Rust Devs", "R", "Anyone tried Slint 1.19 yet?", "14:05", 5, false, true, 2),
        ("Alex", "A", "Sent the release build", "13:48", 0, false, false, 3),
        ("Design Chat", "D", "Those rounded rows look crisp", "12:11", 2, false, false, 4),
        ("Linux Corner", "L", "AppImage runs cleanly across distros!", "11:30", 0, false, true, 5),
        ("Notes", "N", "Remember to check issue #49", "Yesterday", 0, false, false, 6),
        ("BotFather", "B", "/setcommands updated", "Mon", 0, false, false, 7),
    ]
    .into_iter()
    .map(|(title, initial, preview, time, unread, active, online, id)| DialogItem {
        title: title.into(),
        initial: initial.into(),
        preview: preview.into(),
        time: time.into(),
        unread,
        color: crate::format::avatar_color(id),
        active,
        online,
        pinned: id == 1,
        ..Default::default()
    })
    .collect::<Vec<_>>();
    ui.set_dialogs(ModelRc::new(VecModel::from(dialogs)));
    ui.set_chat_open(true);
    ui.set_chat_title("Oxigram News".into());
    ui.set_chat_initial("O".into());
    ui.set_chat_color(crate::format::avatar_color(1));
    ui.set_chat_subtitle("1.2K subscribers".into());
    ui.set_chat_can_post(true);
    ui.set_update_version(ver.into());
    ui.set_update_level("major".into());

    let intro = "Welcome to Oxigram — native Rust & Slint client.\nSupports bold, underline, inline code, and quotes:\n~15 MB RAM with zero Electron or WebView.\nDetails at github.com/Timon2306/oxigram";
    let span = |kind: &str, needle: &str, target: Option<&str>| {
        let byte_start = intro.find(needle).unwrap();
        let offset = intro[..byte_start].encode_utf16().count() as i32;
        let length = needle.encode_utf16().count() as i32;
        oxigram_core::store::chats::Entity {
            kind: kind.into(),
            offset,
            length,
            target: target.map(Into::into),
        }
    };
    let intro_entities = [
        span("bold", "bold", None),
        span("underline", "underline", None),
        span("code", "inline code", None),
        span("quote", "~15 MB RAM with zero Electron or WebView.", None),
        span("url", "github.com/Timon2306/oxigram", None),
    ];
    let intro_rich = slint::StyledText::from_markdown(&crate::links::markdown(intro, &intro_entities).unwrap()).unwrap();
    let msgs = vec![
        crate::MessageItem {
            id: 1,
            text: intro.into(),
            rich: intro_rich,
            linked: true,
            multiline: true,
            wide: true,
            tail: true,
            time: "14:18".into(),
            buttons: ModelRc::new(VecModel::from(vec![
                crate::ButtonRow {
                    items: ModelRc::new(VecModel::from(vec![
                        crate::KeyButton { text: "Releases".into(), link: true, row: 0, col: 0 },
                        crate::KeyButton { text: "Source".into(), link: true, row: 0, col: 1 },
                    ])),
                },
            ])),
            ..Default::default()
        },
        crate::MessageItem {
            id: 2,
            text: "Clean and tiny. Just tested on Windows & Linux — runs great!".into(),
            outgoing: true,
            reply: true,
            reply_who: "Oxigram News".into(),
            reply_text: "Welcome to Oxigram — native Rust & Slint client.".into(),
            ticks: 2,
            tail: true,
            multiline: true,
            time: "14:20".into(),
            ..Default::default()
        },
        crate::MessageItem {
            id: 3,
            text: "Here is the changelog summary:".into(),
            wide: false,
            tail: true,
            time: "14:20".into(),
            files: ModelRc::new(VecModel::from(vec![crate::FileItem {
                id: 3,
                name: format!("oxigram-v{ver}-notes.pdf").into(),
                ext: "PDF".into(),
                size: "248 KB".into(),
                state: 0,
                progress: 0.0,
            }])),
            ..Default::default()
        },
    ];
    ui.set_messages(ModelRc::new(VecModel::from(msgs)));
    let mem_mb = |label: &str| {
        if let Some(m) = oxigram_core::mem::usage() {
            println!("MEM {label}: {:.1} MB", m.bytes as f64 / (1024.0 * 1024.0));
        }
    };
    window.set_size(slint::PhysicalSize::new(1280, 760));
    ui.show().unwrap();
    ui.global::<crate::Theme>().set_webk(true);
    save(&window, 1280, 760, &path);
    mem_mb("webk-main");
    if std::env::var_os("OXIGRAM_SHOT_ALL").is_some() {
        let out_dir = std::path::PathBuf::from(std::env::var("OXIGRAM_SHOT_DIR").unwrap());
        ui.global::<crate::Theme>().set_webk(false);
        save(&window, 1280, 760, &out_dir.join("screenshot-dark.png"));
        mem_mb("dark-main");
        ui.global::<crate::Theme>().set_webk(true);
        ui.set_info_title("Oxigram News".into());
        ui.set_info_subtitle("1.2K subscribers".into());
        ui.set_info_initial("O".into());
        ui.set_info_color(crate::format::avatar_color(1));
        ui.set_info_can_mute(true);
        ui.set_info_lines(ModelRc::new(VecModel::from(vec![
            ProfileLine { kind: "username".into(), value: "@oxigram_news".into(), label: "Username".into() },
            ProfileLine { kind: "bio".into(), value: "Fast native Telegram client in Rust & Slint (~15 MB RAM).".into(), label: "Bio".into() },
            ProfileLine { kind: "birthday".into(), value: "February 4, 1984".into(), label: "Birthday".into() },
            ProfileLine { kind: "groups".into(), value: "2 common groups".into(), label: "Common groups".into() },
        ])));
        ui.set_info_media_tabs(ModelRc::new(VecModel::from(vec![
            crate::SharedTab { kind: "photo".into(), label: "Photos".into(), count: 24 },
            crate::SharedTab { kind: "file".into(), label: "Files".into(), count: 8 },
            crate::SharedTab { kind: "link".into(), label: "Links".into(), count: 15 },
        ])));
        ui.set_info_media_kind("photo".into());
        ui.set_info_open(true);
        // Settle the 200ms profile slide animation for the static preview capture.
        std::thread::sleep(std::time::Duration::from_millis(260));
        slint::platform::update_timers_and_animations();
        save(&window, 1280, 760, &out_dir.join("screenshot-webk-info.png"));
        mem_mb("webk-info");
        // Also capture the collapsed avatar-only sidebar and 130% zoom checks.
        ui.set_info_open(false);
        ui.set_sidebar_width(76.0);
        std::thread::sleep(std::time::Duration::from_millis(260));
        slint::platform::update_timers_and_animations();
        save(&window, 1280, 760, &out_dir.join("screenshot-webk-mini.png"));
        mem_mb("webk-mini");
        ui.set_sidebar_width(344.0);
        ui.global::<crate::Theme>().set_scale(1.3);
        save(&window, 1280, 760, &out_dir.join("screenshot-webk-130.png"));
        mem_mb("webk-130");
        // Preview the redesigned Web K floating emoji picker card at default scale.
        ui.global::<crate::Theme>().set_scale(0.9);
        crate::picker::preview_emoji(&ui);
        save(&window, 1280, 760, &out_dir.join("screenshot-webk-picker.png"));
        ui.set_picker_open(false);
        // Preview the expandable language picker list inside Settings -> General.
        crate::i18n::set_language("ru");
        ui.set_language_code("ru".into());
        ui.set_language_label("Русский".into());
        ui.set_settings_page("general".into());
        ui.set_settings_open(true);
        ui.set_settings_language_open(true);
        save(&window, 1280, 760, &out_dir.join("screenshot-webk-lang.png"));
        ui.set_settings_language_open(false);
        ui.set_settings_open(false);
        crate::i18n::set_language("en");
        // Preview issue #51 (editing preserves underline, quote, hidden link, code language)
        // and issue #52 (code block header with language + Copy button, click-to-copy inline code).
        let code_text = "Run cargo check or build:\nfn main() {\n    println!(\"hi\");\n}\nPlain block:\necho ok";
        let span_in = |text: &str, kind: &str, needle: &str, target: Option<&str>| {
            let byte_start = text.find(needle).unwrap();
            let offset = text[..byte_start].encode_utf16().count() as i32;
            let length = needle.encode_utf16().count() as i32;
            oxigram_core::store::chats::Entity {
                kind: kind.into(),
                offset,
                length,
                target: target.map(Into::into),
            }
        };
        let code_entities = [
            span_in(code_text, "code", "cargo check", None),
            span_in(code_text, "pre", "fn main() {\n    println!(\"hi\");\n}", Some("rust")),
            span_in(code_text, "pre", "echo ok", None),
        ];
        let code_blocks = crate::links::split_blocks(code_text, &code_entities, 10, true);
        let edit_src = "hello world\nSee Oxigram docs";
        let edit_entities = [
            span_in(edit_src, "quote", "hello world", None),
            span_in(edit_src, "underline", "hello world", None),
            span_in(edit_src, "textUrl", "Oxigram", Some("https://github.com/Timon2306/oxigram")),
        ];
        let edit_md = crate::links::markdown_for_message(edit_src, &edit_entities, Some(11), true).unwrap();
        let edit_rich = slint::StyledText::from_markdown(&edit_md).unwrap();
        let restored = crate::messages::to_markup(edit_src, &edit_entities);
        ui.set_messages(ModelRc::new(VecModel::from(vec![
            crate::MessageItem {
                id: 10,
                text: code_text.into(),
                blocks: code_blocks,
                multiline: true,
                wide: true,
                tail: true,
                time: "16:28".into(),
                ..Default::default()
            },
            crate::MessageItem {
                id: 11,
                text: edit_src.into(),
                rich: edit_rich,
                linked: true,
                multiline: true,
                outgoing: true,
                tail: true,
                time: "16:29".into(),
                ..Default::default()
            },
        ])));
        save(&window, 1280, 760, &out_dir.join("screenshot-issue52.png"));
        ui.set_bar_mode("edit".into());
        ui.set_bar_title("Editing".into());
        ui.set_bar_text("hello world".into());
        ui.invoke_set_composer(restored.into());
        save(&window, 1280, 760, &out_dir.join("screenshot-issue51.png"));
        ui.set_bar_mode("".into());
        ui.invoke_set_composer("".into());
    }
}

/// Best messages: wide bubbles, small media with wide captions, a filled
/// album. `OXIGRAM_SHOT_DIR=dir cargo test -p oxigram-native best_shot -- --ignored`
#[test]
#[ignore]
fn best_shot() {
    use crate::pictures::{Geom, layout};
    use oxigram_core::store::chats::MessageRow;
    let Ok(dir) = std::env::var("OXIGRAM_SHOT_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    crate::i18n::set_language("ru");
    let ui = AppWindow::new().unwrap();
    ui.set_stage("ready".into());
    ui.set_chat_open(true);
    ui.set_chat_title("Кот и друзья".into());
    let (width, height) = (1200u32, 860u32);
    window.set_size(slint::PhysicalSize::new(width, height));
    let solid = |r: u8, g: u8, b: u8, w: u32, h: u32| {
        let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w.max(1), h.max(1));
        for p in buffer.make_mut_slice() {
            *p = slint::Rgba8Pixel { r, g, b, a: 255 };
        }
        slint::Image::from_rgba8(buffer)
    };
    let picture = |id: i32, w: i32, h: i32| crate::pictures::tests::row(id, "photo", w, h);
    let colors = [(46, 99, 140), (80, 90, 150), (120, 70, 180), (46, 99, 140)];
    for (percent, fill, name) in [(20u32, true, "best-20"), (40, true, "best-40"), (100, true, "best-100"), (20, false, "best-20-grid")] {
        ui.set_bm_wide(true);
        ui.set_bm_media_percent(percent as i32);
        // The widest bubble as the chat column reports it.
        let inner = width as f32 - 340.0 - 32.0 * 0.9 - 10.0 - 36.0 - 8.0;
        let geom = Geom { wide: true, inner, percent, fill };
        let cells = |l: &crate::pictures::Layout| -> ModelRc<crate::MediaCell> {
            ModelRc::new(VecModel::from(
                l.cells
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let (r, g, b) = colors[i % colors.len()];
                        crate::MediaCell {
                            id: c.id,
                            x: c.x,
                            y: c.y,
                            w: c.w,
                            h: c.h,
                            image: solid(r, g, b, c.w as u32, c.h as u32),
                            state: 2,
                            ..Default::default()
                        }
                    })
                    .collect::<Vec<_>>(),
            ))
        };
        let single = picture(10, 800, 600);
        let one = layout(&[&single], &geom).unwrap();
        let album_rows: Vec<MessageRow> = (20..24).map(|i| picture(i, 800, 600)).collect();
        let album_refs: Vec<&MessageRow> = album_rows.iter().collect();
        let album = layout(&album_refs, &geom).unwrap();
        let base = |id: i32| crate::MessageItem {
            id,
            time: "10:46".into(),
            wide: true,
            tail: true,
            sender_slot: true,
            show_sender_avatar: true,
            sender_initial: "К".into(),
            sender_color: slint::Color::from_rgb_u8(0x5a, 0xa9, 0xff),
            sender_avatar_color: slint::Color::from_rgb_u8(0x2e, 0x63, 0x8c),
            ..Default::default()
        };
        let messages = vec![
            crate::MessageItem {
                text: "Короткое сообщение тоже на всю ширину".into(),
                sender: "Кот".into(),
                ..base(1)
            },
            crate::MessageItem {
                text: "Фото с широкой подписью".into(),
                sender: "Кот".into(),
                sender_link: "oxi-user:7".into(),
                cells: cells(&one),
                media_w: one.w,
                media_h: one.h,
                ..base(2)
            },
            crate::MessageItem {
                text: "Альбом с широкой подписью: кот, лиса, панда и кролик.".into(),
                sender: "Кот".into(),
                sender_link: "oxi-user:7".into(),
                cells: cells(&album),
                media_w: album.w,
                media_h: album.h,
                ..base(3)
            },
            crate::MessageItem {
                text: "Подпись остаётся на всю ширину, даже когда плитки уменьшены.".into(),
                outgoing: true,
                ticks: 2,
                sender_slot: false,
                show_sender_avatar: false,
                reply: true,
                reply_who: "Кот".into(),
                reply_text: "Альбом с широкой подписью".into(),
                ..base(4)
            },
        ];
        ui.set_messages(ModelRc::new(VecModel::from(messages)));
        save(&window, width, height, &dir.join(format!("{name}.png")));
    }
}

/// Ogram's own title bar, wide plain bubbles, muted badges, the emoji panel
/// over the messages, the "go to date" calendar and the Modules page.
#[test]
#[ignore]
fn ogram_shot() {
    let Ok(dir) = std::env::var("OXIGRAM_SHOT_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    crate::i18n::set_language("ru");
    let ui = AppWindow::new().unwrap();
    ui.set_stage("ready".into());
    ui.set_custom_frame(true);
    ui.set_update_version("0.5.8".into());
    let (width, height) = (1100u32, 760u32);
    window.set_size(slint::PhysicalSize::new(width, height));
    let dialogs: Vec<DialogItem> = (0..10)
        .map(|i| DialogItem {
            title: format!("Чат {i}").into(),
            initial: "Ч".into(),
            preview: "Последнее сообщение".into(),
            time: "06:46".into(),
            unread: if i % 2 == 0 { 999 + i } else { 13 },
            muted: i % 2 == 0,
            active: i == 1,
            ..Default::default()
        })
        .collect();
    ui.set_dialogs(ModelRc::new(VecModel::from(dialogs)));
    ui.set_chat_open(true);
    ui.set_chat_can_post(true);
    ui.set_chat_title("Telegram".into());
    ui.set_chat_subtitle("в сети".into());
    ui.set_bm_wide(true);
    let messages: Vec<crate::MessageItem> = (0..5)
        .map(|i| crate::MessageItem {
            id: i,
            day: if i == 0 || i == 3 { "26 декабря".into() } else { "".into() },
            text: "Код для входа в Telegram: 532474. Не давайте код никому, даже если его требуют от имени Telegram!".into(),
            time: "20:30".into(),
            wide: true,
            deleted: i == 1,
            edited: i == 2,
            ..Default::default()
        })
        .collect();
    ui.set_messages(ModelRc::new(VecModel::from(messages)));
    save(&window, width, height, &dir.join("ogram-chat.png"));

    let versions = vec![
        crate::EditVersion { when: "До 26 декабря, 20:31".into(), text: "Код для входа: 532474".into() },
        crate::EditVersion { when: "Сейчас".into(), text: "Код для входа в Telegram: 532474. Не давайте код никому!".into() },
    ];
    ui.set_edit_versions(ModelRc::new(VecModel::from(versions)));
    ui.set_edit_history_open(true);
    save(&window, width, height, &dir.join("ogram-edits.png"));
    ui.set_edit_history_open(false);

    ui.set_picker_open(true);
    save(&window, width, height, &dir.join("ogram-emoji.png"));
    ui.set_picker_open(false);

    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    ui.set_calendar_title("Декабрь 2026".into());
    let names: Vec<slint::SharedString> = crate::calendar::weekdays().into_iter().map(Into::into).collect();
    ui.set_calendar_weekdays(ModelRc::new(VecModel::from(names)));
    ui.set_calendar_days(ModelRc::new(VecModel::from(crate::calendar::grid(2026, 12, today))));
    ui.set_calendar_open(true);
    save(&window, width, height, &dir.join("ogram-calendar.png"));
    ui.set_calendar_open(false);

    // The left menu with the ghost switch.
    ui.set_quick_toggles(ModelRc::new(VecModel::from(vec![crate::QuickToggle {
        plugin: "ghost".into(),
        key: "active".into(),
        title: "Режим призрака".into(),
        on: true,
    }])));
    ui.set_drawer_open(true);
    save(&window, width, height, &dir.join("ogram-drawer.png"));
    // The drawer dock plugin: four buttons at the bottom.
    let dock = |id: &str, icon: &str, badge: i32, on: bool| crate::DockButton {
        id: id.into(),
        title: id.into(),
        icon: icon.into(),
        badge,
        on,
    };
    ui.set_dock_items(ModelRc::new(VecModel::from(vec![
        dock("archive", "M4 5h16v4H4zM5 9v10h14V9M10 13h4", 7, false),
        dock("saved", "M6 3h12a1 1 0 0 1 1 1v17l-7-4-7 4V4a1 1 0 0 1 1-1z", 0, false),
        dock("ghost", "M12 3a7 7 0 0 0-7 7v11l2.3-2 2.4 2 2.3-2 2.3 2 2.4-2 2.3 2V10a7 7 0 0 0-7-7zM9.5 10h.01M14.5 10h.01", 0, true),
        dock("recent", "M12 7v5l3 2M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z", 0, false),
    ])));
    ui.set_dock_hide(crate::DockHide { archive: true, saved: true, ghost: true, ..Default::default() });
    save(&window, width, height, &dir.join("ogram-dock.png"));
    ui.set_drawer_open(false);
    ui.set_dock_items(ModelRc::default());
    ui.set_dock_hide(crate::DockHide::default());

    // Recent chats: the clock next to the paper clip and its list.
    ui.set_composer_buttons(ModelRc::new(VecModel::from(vec![crate::ComposerButton {
        plugin: "recent_chats".into(),
        id: "recent".into(),
        title: "Последние чаты".into(),
        icon: "M12 7v5l3 2M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z".into(),
    }])));
    let picks: Vec<DialogItem> = (0..6)
        .map(|i| DialogItem { title: format!("Недавний чат {i}").into(), initial: "Н".into(), preview: "Сообщение".into(), unread: i, ..Default::default() })
        .collect();
    ui.set_chatpick_title("Последние чаты".into());
    ui.set_chatpick_items(ModelRc::new(VecModel::from(picks)));
    ui.set_chatpick_open(true);
    save(&window, width, height, &dir.join("ogram-recent.png"));
    ui.set_chatpick_open(false);

    // Chat tags: the editor and the search.
    ui.set_prompt_title("Теги: Чат 3".into());
    ui.set_prompt_note("Один тег на строку. Пустой список удаляет все теги чата.\nУже есть: дача, работа".into());
    ui.set_prompt_value("дача\nсоседи\nвода".into());
    ui.set_prompt_ok("Сохранить".into());
    ui.set_prompt_multiline(true);
    ui.set_prompt_open(true);
    save(&window, width, height, &dir.join("ogram-tags-edit.png"));
    ui.set_prompt_open(false);
    ui.set_dialog_query("дач".into());
    ui.set_tag_hits(ModelRc::new(VecModel::from(
        (0..6)
            .map(|i| crate::TagHit {
                title: format!("СНТ Берёзка {i}").into(),
                note: "#дача #соседи".into(),
                initial: "С".into(),
                avatar: true,
                ..Default::default()
            })
            .collect::<Vec<_>>(),
    )));
    save(&window, width, height, &dir.join("ogram-tags-search.png"));
    ui.set_dialog_query("".into());
    ui.set_tag_hits(ModelRc::default());

    // The summary of new messages.
    ui.set_textview_title("Сводка: Рабочий чат (120 сообщ.)".into());
    ui.set_textview_body("• Договорились перенести созвон на пятницу, 11:00.\n• Иван просит прислать отчёт до четверга.\n\nТребует внимания\n• Вопрос к вам от Марии про счёт.".into());
    ui.set_textview_open(true);
    save(&window, width, height, &dir.join("ogram-summary.png"));
    ui.set_textview_open(false);

    // Best gallery: the send window with its three buttons.
    ui.set_send_items(ModelRc::new(VecModel::from(vec![crate::SendItem { name: "IMG_0001.jpg".into(), size: "2,4 МБ".into(), ..Default::default() }])));
    ui.set_send_count(1);
    ui.set_send_trash(true);
    ui.set_send_open(true);
    save(&window, width, height, &dir.join("ogram-gallery.png"));
    ui.set_send_open(false);

    let (items, ghost) = crate::plugins::shot_models("ghost");
    ui.set_plugin_items(ModelRc::new(VecModel::from(items)));
    ui.set_settings_page("main".into());
    ui.set_settings_open(true);
    save(&window, width, height, &dir.join("ogram-settings.png"));
    ui.set_settings_page("plugins".into());
    save(&window, width, height, &dir.join("ogram-plugins.png"));
    ui.set_plugin_page_title("Призрак".into());
    ui.set_plugin_settings(ModelRc::new(VecModel::from(ghost)));
    ui.set_settings_page("plugin".into());
    save(&window, width, height, &dir.join("ogram-ghost.png"));
    let (_, filter) = crate::plugins::shot_models("message_filter");
    ui.set_plugin_page_title("Фильтр сообщений".into());
    ui.set_plugin_settings(ModelRc::new(VecModel::from(filter)));
    save(&window, width, height, &dir.join("ogram-filter.png"));
    ui.set_settings_search("приз".into());
    ui.set_settings_hits(ModelRc::new(VecModel::from(vec![
        crate::SettingHit {
            kind: "plugin".into(),
            plugin: "ghost".into(),
            key: "active".into(),
            title: "Режим призрака".into(),
            note: "Главный переключатель. Он же стоит в левом меню.".into(),
            place: "Плагины → Призрак".into(),
            on: true,
        },
        crate::SettingHit { kind: "page".into(), key: "plugins".into(), title: "Плагины".into(), place: "Раздел".into(), ..Default::default() },
    ])));
    save(&window, width, height, &dir.join("ogram-search.png"));
    ui.set_settings_search("".into());
    ui.set_settings_open(false);

    let settings = crate::settings::Settings { mod_ghost: true, ..Default::default() };
    ui.set_saver_options(ModelRc::new(VecModel::from(settings.options())));
    ui.set_mod_best(false);
    ui.set_mod_ghost(true);
    ui.set_settings_page("modules".into());
    ui.set_settings_open(true);
    save(&window, width, height, &dir.join("ogram-modules.png"));
}

/// Keys in the composer: Ctrl+A in both layouts, typing over the selection
/// and Ctrl+Z, as the window delivers them.
#[test]
#[ignore]
fn composer_keys() {
    use slint::platform::{Key, WindowEvent};
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    ui.set_stage("ready".into());
    ui.set_chat_open(true);
    ui.set_chat_can_post(true);
    window.set_size(slint::PhysicalSize::new(1100, 760));
    let weak = ui.as_weak();
    ui.on_latin_shortcut(move |text| {
        let Some(latin) = crate::latin_shortcut(&text) else { return false };
        let weak = weak.clone();
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            let Some(ui) = weak.upgrade() else { return };
            let text = slint::SharedString::from(latin);
            ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            ui.window().dispatch_event(WindowEvent::KeyReleased { text });
        });
        true
    });
    ui.show().unwrap();
    window.draw_if_needed(|_| {});
    ui.invoke_focus_composer();
    let w = ui.window();
    let key = |t: &str| {
        w.dispatch_event(WindowEvent::KeyPressed { text: t.into() });
        w.dispatch_event(WindowEvent::KeyReleased { text: t.into() });
    };
    let ctrl = |t: &str| {
        let c: slint::SharedString = Key::Control.into();
        w.dispatch_event(WindowEvent::KeyPressed { text: c.clone() });
        key(t);
        // The re-sent Latin key comes on the next turn, with Ctrl still held.
        slint::platform::update_timers_and_animations();
        w.dispatch_event(WindowEvent::KeyReleased { text: c });
    };
    for ch in ["п", "р", "и", "в", "е", "т"] {
        key(ch);
    }
    println!("typed: {:?}", ui.get_composer_text());
    ctrl("a");
    key("x");
    println!("after Ctrl+A, x: {:?}", ui.get_composer_text());
    ctrl("z");
    println!("after Ctrl+Z: {:?}", ui.get_composer_text());
    ctrl("ф");
    key("y");
    assert_eq!(ui.get_composer_text(), "y");
    // Copy and paste in the Russian layout.
    ui.on_paste_files(|| false);
    for ch in ["a", "b"] {
        key(ch);
    }
    ctrl("ф");
    ctrl("с");
    assert_eq!(CLIPBOARD.with(|c| c.borrow().clone()), "yab");
    key(&slint::SharedString::from(Key::End));
    ctrl("м");
    assert_eq!(ui.get_composer_text(), "yabyab");
    ctrl("a");
    ctrl("x");
    assert_eq!(ui.get_composer_text(), "");
    ctrl("v");
    assert_eq!(ui.get_composer_text(), "yabyab");
    // The right Ctrl alone pastes nothing.
    let right: slint::SharedString = Key::ControlR.into();
    w.dispatch_event(WindowEvent::KeyPressed { text: right.clone() });
    slint::platform::update_timers_and_animations();
    w.dispatch_event(WindowEvent::KeyReleased { text: right });
    assert_eq!(ui.get_composer_text(), "yabyab");
}
