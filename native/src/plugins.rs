//! Plugins: every extra of Ogram is a separate `*.plugin` file, as in
//! exteraGram and freshGram. A plugin is a Lua 5.4 script in the plugins
//! folder (next to the settings, or next to the program in a portable copy).
//!
//! A plugin declares itself with globals, like an exteraGram plugin:
//!
//! ```lua
//! __id__ = "my_plugin"            -- required, letters, digits, _ and -
//! __name__ = "My plugin"
//! __version__ = "1.0"
//! __author__ = "Me"
//! __description__ = "What it does"
//! settings = { { type = "switch", key = "on", text = "Turn on", default = true } }
//! quick_toggle = { key = "on", text = "In the left menu" }   -- optional
//! function features() return { wide_messages = ogram.get("on") } end
//! function on_message(m) return true end                       -- false hides m
//! function menu_items(m) return { { id = "x", text = "Item" } } end
//! function on_menu(id, m) end
//! ```
//!
//! `features()` switches on what Ogram itself knows how to do (see
//! `Features`); `on_message`, `menu_items` and `on_menu` are free logic.
//! Scripts get only Lua's string, table, math and utf8 libraries plus the
//! `ogram` table: no files, no processes, no network.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

use mlua::{Function, Lua, LuaOptions, StdLib, Table, Value};
use oxigram_core::store::chats::MessageRow;
use oxigram_core::tr;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use slint::{ModelRc, SharedString, VecModel};

use crate::{AppWindow, PluginItem, PluginSetting, QuickToggle, ui, with_app};

/// The plugins that come with Ogram. Each is written to the plugins folder
/// once; a removed one stays removed, and a newer version replaces an older
/// file of the same plugin.
const BUNDLED: &[(&str, &str)] = &[
    ("best_messages", include_str!("../plugins/best_messages.plugin")),
    ("wide_messages", include_str!("../plugins/wide_messages.plugin")),
    ("best_theme", include_str!("../plugins/best_theme.plugin")),
    ("finger_and_pen", include_str!("../plugins/finger_and_pen.plugin")),
    ("ghost", include_str!("../plugins/ghost.plugin")),
    ("message_filter", include_str!("../plugins/message_filter.plugin")),
];

const STATE_FILE: &str = "plugins.json";

/// What the enabled plugins switch on in Ogram itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Features {
    pub wide_messages: bool,
    pub hide_avatars_chats: bool,
    pub hide_avatars_channels: bool,
    pub sender_on_media: bool,
    pub fill_album: bool,
    /// 20..=100; 100 when no plugin sets it.
    pub media_percent: u32,
    pub best_theme: bool,
    pub touch: bool,
    pub ghost_no_read: bool,
    pub ghost_read_on_send: bool,
    pub ghost_offline: bool,
    pub keep_deleted: bool,
    pub keep_edits: bool,
}

impl Features {
    fn none() -> Self {
        Self { media_percent: 100, ..Self::default() }
    }
}

/// One line of a plugin's `settings`.
#[derive(Clone, Debug)]
struct Decl {
    kind: String,
    key: String,
    text: String,
    subtext: String,
    default: Json,
    min: f64,
    max: f64,
    step: f64,
    suffix: String,
}

struct Plugin {
    id: String,
    name: String,
    version: String,
    author: String,
    description: String,
    file: PathBuf,
    /// The script failed to load: why (the plugin does nothing then).
    error: String,
    lua: Option<Lua>,
    decls: Vec<Decl>,
    quick: Option<(String, String)>,
}

/// Saved between runs: which plugins are on and their settings.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    enabled: HashMap<String, bool>,
    values: HashMap<String, serde_json::Map<String, Json>>,
    /// Bundled plugins already written once (a deleted one is not brought back).
    seeded: Vec<String>,
}

thread_local! {
    static PLUGINS: RefCell<Vec<Plugin>> = const { RefCell::new(Vec::new()) };
    static SAVED: RefCell<Saved> = RefCell::new(Saved::default());
    /// The page "plugin" shows this plugin's settings.
    static OPEN: RefCell<String> = const { RefCell::new(String::new()) };
    /// on_message answers, by message (peer, id, text): true hides.
    static HIDDEN: RefCell<HashMap<u64, bool>> = RefCell::new(HashMap::new());
    static FEATURES: RefCell<Option<Features>> = const { RefCell::new(None) };
}

/// The plugins folder.
pub fn folder() -> Option<PathBuf> {
    crate::settings::dir().map(|dir| dir.join("plugins"))
}

fn state_path() -> Option<PathBuf> {
    crate::settings::dir().map(|dir| dir.join(STATE_FILE))
}

fn save_state() {
    let Some(path) = state_path() else { return };
    SAVED.with(|s| {
        if let Ok(text) = serde_json::to_string_pretty(&*s.borrow()) {
            let _ = std::fs::write(path, text);
        }
    });
}

/// "1.10" > "1.9": compares the numbers between the dots.
fn newer(a: &str, b: &str) -> bool {
    let parse = |v: &str| v.split('.').map(|p| p.trim().parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parse(a) > parse(b)
}

/// The value of a global string in a script's source, without running it
/// (`__version__ = "1.2"`).
fn header(source: &str, name: &str) -> Option<String> {
    source.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(name)?.trim_start().strip_prefix('=')?.trim();
        let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let rest = &rest[1..];
        Some(rest[..rest.find(quote)?].to_owned())
    })
}

/// Writes the bundled plugins that are missing (or older) into the folder.
fn seed(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    SAVED.with(|s| {
        let mut saved = s.borrow_mut();
        for (id, source) in BUNDLED {
            let path = dir.join(format!("{id}.plugin"));
            let bundled_version = header(source, "__version__").unwrap_or_default();
            if !saved.seeded.iter().any(|s| s == id) {
                if !path.exists() {
                    let _ = std::fs::write(&path, source);
                }
                saved.seeded.push((*id).to_owned());
                // Bundled plugins start on.
                saved.enabled.entry((*id).to_owned()).or_insert(true);
            } else if let Ok(old) = std::fs::read_to_string(&path) {
                let old_version = header(&old, "__version__").unwrap_or_default();
                if header(&old, "__id__").as_deref() == Some(*id) && newer(&bundled_version, &old_version) {
                    let _ = std::fs::write(&path, source);
                }
            }
        }
    });
}

fn json_to_lua(lua: &Lua, value: &Json) -> mlua::Result<Value> {
    Ok(match value {
        Json::Null => Value::Nil,
        Json::Bool(b) => Value::Boolean(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) => Value::Integer(i),
            None => Value::Number(n.as_f64().unwrap_or(0.0)),
        },
        Json::String(s) => Value::String(lua.create_string(s)?),
        Json::Array(items) => {
            let table = lua.create_table()?;
            for (i, item) in items.iter().enumerate() {
                table.set(i + 1, json_to_lua(lua, item)?)?;
            }
            Value::Table(table)
        }
        Json::Object(map) => {
            let table = lua.create_table()?;
            for (k, v) in map {
                table.set(k.as_str(), json_to_lua(lua, v)?)?;
            }
            Value::Table(table)
        }
    })
}

fn lua_to_json(value: &Value, depth: usize) -> Json {
    if depth > 8 {
        return Json::Null;
    }
    match value {
        Value::Boolean(b) => Json::Bool(*b),
        Value::Integer(i) => Json::from(*i),
        Value::Number(n) => serde_json::Number::from_f64(*n).map_or(Json::Null, Json::Number),
        Value::String(s) => Json::String(s.to_string_lossy()),
        Value::Table(t) => {
            let len = t.raw_len();
            if len > 0 {
                Json::Array((1..=len).map(|i| t.raw_get::<Value>(i).map_or(Json::Null, |v| lua_to_json(&v, depth + 1))).collect())
            } else {
                let mut map = serde_json::Map::new();
                for (k, v) in t.clone().pairs::<String, Value>().flatten() {
                    map.insert(k, lua_to_json(&v, depth + 1));
                }
                Json::Object(map)
            }
        }
        _ => Json::Null,
    }
}

/// A plugin's setting: its saved value, else its declared default.
fn value_of(id: &str, key: &str) -> Json {
    let saved = SAVED.with(|s| s.borrow().values.get(id).and_then(|m| m.get(key)).cloned());
    saved.unwrap_or_else(|| {
        PLUGINS
            .with(|p| {
                p.try_borrow().ok().and_then(|plugins| {
                    plugins
                        .iter()
                        .find(|pl| pl.id == id)
                        .and_then(|pl| pl.decls.iter().find(|d| d.key == key).map(|d| d.default.clone()))
                })
            })
            .unwrap_or(Json::Null)
    })
}

fn set_value(id: &str, key: &str, value: Json) {
    SAVED.with(|s| {
        s.borrow_mut().values.entry(id.to_owned()).or_default().insert(key.to_owned(), value);
    });
    save_state();
    changed_soon();
}

/// Settings or the set of plugins changed: features, filters and the
/// settings page follow on the next turn of the event loop (a script may
/// call `ogram.set` while it runs).
fn changed_soon() {
    slint::Timer::single_shot(Duration::ZERO, changed);
}

/// The unread-aware lowercase used for matching.
fn lower(text: &str) -> String {
    text.to_lowercase()
}

/// The `ogram` table a script sees. `id` is the plugin's own ID; values
/// read through `ogram.get` default to the plugin's declarations.
fn api(lua: &Lua, id: &str) -> mlua::Result<()> {
    let ogram = lua.create_table()?;
    let me = id.to_owned();
    ogram.set(
        "get",
        lua.create_function(move |lua, key: String| {
            let value = SAVED.with(|s| s.borrow().values.get(&me).and_then(|m| m.get(&key)).cloned());
            match value {
                Some(v) => json_to_lua(lua, &v),
                // Not saved yet: the default from `settings`.
                None => {
                    let settings: Option<Table> = lua.globals().get("settings").ok();
                    if let Some(settings) = settings {
                        for decl in settings.sequence_values::<Table>().flatten() {
                            if decl.get::<String>("key").ok().as_deref() == Some(key.as_str()) {
                                return decl.get::<Value>("default");
                            }
                        }
                    }
                    Ok(Value::Nil)
                }
            }
        })?,
    )?;
    let me = id.to_owned();
    ogram.set(
        "set",
        lua.create_function(move |_, (key, value): (String, Value)| {
            set_value(&me, &key, lua_to_json(&value, 0));
            Ok(())
        })?,
    )?;
    ogram.set(
        "toast",
        lua.create_function(|_, text: String| {
            let _ = slint::invoke_from_event_loop(move || crate::menus::toast(text));
            Ok(())
        })?,
    )?;
    ogram.set("lower", lua.create_function(|_, text: String| Ok(lower(&text)))?)?;
    ogram.set(
        "contains",
        lua.create_function(|_, (text, needle): (String, String)| {
            Ok(!needle.is_empty() && lower(&text).contains(&lower(&needle)))
        })?,
    )?;
    // A regular expression (Rust syntax), case-insensitive; a broken one
    // matches nothing.
    ogram.set(
        "match",
        lua.create_function(|_, (pattern, text): (String, String)| {
            Ok(regex::RegexBuilder::new(&pattern)
                .case_insensitive(true)
                .size_limit(1 << 20)
                .build()
                .is_ok_and(|re| re.is_match(&text)))
        })?,
    )?;
    // Non-empty trimmed lines or comma-separated parts of a text.
    ogram.set(
        "items",
        lua.create_function(|lua, text: String| {
            let table = lua.create_table()?;
            for (i, part) in text.split(['\n', ',', ';']).map(str::trim).filter(|p| !p.is_empty()).enumerate() {
                table.set(i + 1, part)?;
            }
            Ok(table)
        })?,
    )?;
    let me = id.to_owned();
    ogram.set(
        "log",
        lua.create_function(move |_, text: String| {
            eprintln!("[plugin {me}] {text}");
            Ok(())
        })?,
    )?;
    ogram.set("version", env!("CARGO_PKG_VERSION"))?;
    lua.globals().set("ogram", ogram)?;
    Ok(())
}

fn decls(lua: &Lua) -> Vec<Decl> {
    let Ok(settings) = lua.globals().get::<Table>("settings") else { return Vec::new() };
    settings
        .sequence_values::<Table>()
        .flatten()
        .map(|t| Decl {
            kind: t.get::<String>("type").unwrap_or_else(|_| "switch".into()),
            key: t.get::<String>("key").unwrap_or_default(),
            text: t.get::<String>("text").unwrap_or_default(),
            subtext: t.get::<String>("subtext").unwrap_or_default(),
            default: t.get::<Value>("default").map(|v| lua_to_json(&v, 0)).unwrap_or(Json::Null),
            min: t.get::<f64>("min").unwrap_or(0.0),
            max: t.get::<f64>("max").unwrap_or(100.0),
            step: t.get::<f64>("step").unwrap_or(1.0),
            suffix: t.get::<String>("suffix").unwrap_or_default(),
        })
        .collect()
}

/// Loads one file. A broken script still shows in the list, with its error.
fn load_file(path: &Path) -> Plugin {
    let source = std::fs::read_to_string(path).unwrap_or_default();
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut plugin = Plugin {
        id: header(&source, "__id__").unwrap_or(stem.clone()),
        name: header(&source, "__name__").unwrap_or(stem),
        version: header(&source, "__version__").unwrap_or_default(),
        author: header(&source, "__author__").unwrap_or_default(),
        description: header(&source, "__description__").unwrap_or_default(),
        file: path.to_path_buf(),
        error: String::new(),
        lua: None,
        decls: Vec::new(),
        quick: None,
    };
    let libs = StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8;
    let lua = match Lua::new_with(libs, LuaOptions::default()) {
        Ok(lua) => lua,
        Err(err) => {
            plugin.error = err.to_string();
            return plugin;
        }
    };
    let run = api(&lua, &plugin.id).and_then(|()| lua.load(&source).set_name(plugin.file.to_string_lossy()).exec());
    if let Err(err) = run {
        plugin.error = first_line(&err.to_string());
        return plugin;
    }
    let globals = lua.globals();
    let text = |name: &str, current: &str| globals.get::<String>(name).unwrap_or_else(|_| current.to_owned());
    plugin.id = text("__id__", &plugin.id);
    plugin.name = text("__name__", &plugin.name);
    plugin.version = text("__version__", &plugin.version);
    plugin.author = text("__author__", &plugin.author);
    plugin.description = text("__description__", &plugin.description);
    plugin.decls = decls(&lua);
    if let Ok(quick) = globals.get::<Table>("quick_toggle") {
        let key = quick.get::<String>("key").unwrap_or_default();
        let label = quick.get::<String>("text").unwrap_or_else(|_| plugin.name.clone());
        if !key.is_empty() {
            plugin.quick = Some((key, label));
        }
    }
    drop(globals);
    plugin.lua = Some(lua);
    plugin
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().chars().take(200).collect()
}

/// Loads (or reloads) every plugin in the folder.
pub fn load() {
    if let Some(path) = state_path()
        && let Ok(text) = std::fs::read_to_string(path)
        && let Ok(saved) = serde_json::from_str::<Saved>(&text)
    {
        SAVED.with(|s| *s.borrow_mut() = saved);
    }
    let Some(dir) = folder() else { return };
    seed(&dir);
    save_state();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|ext| ext == "plugin" || ext == "lua"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut seen = HashSet::new();
    let plugins: Vec<Plugin> = files
        .iter()
        .map(|path| load_file(path))
        .filter(|p| seen.insert(p.id.clone()))
        .collect();
    PLUGINS.with(|p| *p.borrow_mut() = plugins);
    changed();
}

fn enabled(id: &str) -> bool {
    SAVED.with(|s| s.borrow().enabled.get(id).copied().unwrap_or(false))
}

fn truthy(value: &Json) -> bool {
    match value {
        Json::Bool(b) => *b,
        Json::Number(n) => n.as_f64().is_some_and(|v| v != 0.0),
        Json::String(s) => !s.is_empty(),
        _ => false,
    }
}

/// Asks every enabled plugin's `features()` and merges the answers: a
/// switch is on when any plugin turns it on.
fn collect_features() -> Features {
    let mut out = Features::none();
    PLUGINS.with(|p| {
        let Ok(plugins) = p.try_borrow() else { return };
        for plugin in plugins.iter().filter(|pl| enabled(&pl.id)) {
            let Some(lua) = &plugin.lua else { continue };
            let Ok(func) = lua.globals().get::<Function>("features") else { continue };
            let Ok(Value::Table(table)) = func.call::<Value>(()) else { continue };
            let Json::Object(map) = lua_to_json(&Value::Table(table), 0) else { continue };
            let flag = |key: &str| map.get(key).is_some_and(truthy);
            out.wide_messages |= flag("wide_messages");
            out.hide_avatars_chats |= flag("hide_avatars_chats");
            out.hide_avatars_channels |= flag("hide_avatars_channels");
            out.sender_on_media |= flag("sender_on_media");
            out.fill_album |= flag("fill_album");
            out.best_theme |= flag("best_theme");
            out.touch |= flag("touch");
            out.ghost_no_read |= flag("ghost_no_read");
            out.ghost_read_on_send |= flag("ghost_read_on_send");
            out.ghost_offline |= flag("ghost_offline");
            out.keep_deleted |= flag("keep_deleted");
            out.keep_edits |= flag("keep_edits");
            if let Some(p) = map.get("media_percent").and_then(Json::as_f64) {
                out.media_percent = out.media_percent.min(crate::settings::normalize_percent(p as f32));
            }
        }
    });
    out
}


/// Something changed: features go to the settings, filters are asked
/// again, the lists on screen are rebuilt.
fn changed() {
    HIDDEN.with(|h| h.borrow_mut().clear());
    let features = collect_features();
    // The first load always applies: settings saved by an older Ogram may differ.
    let before = FEATURES.with(|f| f.borrow_mut().replace(features.clone()));
    if before.as_ref() != Some(&features) {
        crate::settings::apply_features(&features);
    }
    with_app(|app| app.refresh_all_rows());
    if let Some(ui) = ui() {
        fill(&ui);
    }
}

fn message_table(lua: &Lua, m: &MessageRow) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("id", m.id)?;
    t.set("peer_id", m.peer_id)?;
    t.set("sender_id", m.sender_id)?;
    t.set("sender_name", m.sender_name.as_str())?;
    t.set("text", m.text.as_str())?;
    t.set("kind", m.kind.as_str())?;
    t.set("outgoing", m.outgoing)?;
    t.set("date", m.date)?;
    t.set("deleted", m.deleted)?;
    Ok(t)
}

fn message_key(m: &MessageRow) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (m.peer_id, m.id, m.sender_id, &m.text).hash(&mut h);
    h.finish()
}

/// Whether an enabled plugin's `on_message` hides `m` (answers cached).
pub fn hides(m: &MessageRow) -> bool {
    let key = message_key(m);
    if let Some(hidden) = HIDDEN.with(|h| h.borrow().get(&key).copied()) {
        return hidden;
    }
    let hidden = PLUGINS.with(|p| {
        let Ok(plugins) = p.try_borrow() else { return false };
        plugins.iter().filter(|pl| enabled(&pl.id)).any(|plugin| {
            let Some(lua) = &plugin.lua else { return false };
            let Ok(func) = lua.globals().get::<Function>("on_message") else { return false };
            let Ok(table) = message_table(lua, m) else { return false };
            matches!(func.call::<Value>(table), Ok(Value::Boolean(false)))
        })
    });
    HIDDEN.with(|h| {
        let mut h = h.borrow_mut();
        if h.len() > 20_000 {
            h.clear();
        }
        h.insert(key, hidden);
    });
    hidden
}

/// Items plugins add to a message's menu: ("plugin:<id>:<item>", text).
pub fn menu_items(m: &MessageRow) -> Vec<(String, String)> {
    PLUGINS.with(|p| {
        let Ok(plugins) = p.try_borrow() else { return Vec::new() };
        let mut out = Vec::new();
        for plugin in plugins.iter().filter(|pl| enabled(&pl.id)) {
            let Some(lua) = &plugin.lua else { continue };
            let Ok(func) = lua.globals().get::<Function>("menu_items") else { continue };
            let Ok(table) = message_table(lua, m) else { continue };
            let Ok(Value::Table(items)) = func.call::<Value>(table) else { continue };
            for item in items.sequence_values::<Table>().flatten() {
                let (Ok(id), Ok(text)) = (item.get::<String>("id"), item.get::<String>("text")) else { continue };
                out.push((format!("plugin:{}:{id}", plugin.id), text));
            }
        }
        out
    })
}

/// A plugin's menu item was picked.
pub fn on_menu(action: &str, m: &MessageRow) {
    let Some((plugin_id, item)) = action.strip_prefix("plugin:").and_then(|rest| rest.split_once(':')) else {
        return;
    };
    let result = PLUGINS.with(|p| {
        let plugins = p.try_borrow().ok()?;
        let plugin = plugins.iter().find(|pl| pl.id == plugin_id)?;
        let lua = plugin.lua.as_ref()?;
        let func = lua.globals().get::<Function>("on_menu").ok()?;
        let table = message_table(lua, m).ok()?;
        Some(func.call::<Value>((item, table)).map(|_| ()))
    });
    if let Some(Err(err)) = result {
        crate::menus::toast(first_line(&err.to_string()));
    }
    changed_soon();
}

// ---- Settings → Plugins, a plugin's own page, the left menu's switches

fn note_lines(text: &str) -> i32 {
    if text.is_empty() { 0 } else { (text.chars().count() as i32 + 69) / 70 }
}

pub fn fill(ui: &AppWindow) {
    let (items, quick) = PLUGINS.with(|p| {
        let Ok(plugins) = p.try_borrow() else { return (Vec::new(), Vec::new()) };
        let items: Vec<PluginItem> = plugins
            .iter()
            .map(|pl| PluginItem {
                id: pl.id.as_str().into(),
                name: pl.name.as_str().into(),
                version: pl.version.as_str().into(),
                author: pl.author.as_str().into(),
                description: pl.description.as_str().into(),
                error: pl.error.as_str().into(),
                enabled: enabled(&pl.id),
                has_settings: !pl.decls.is_empty(),
            })
            .collect();
        let quick: Vec<QuickToggle> = plugins
            .iter()
            .filter(|pl| enabled(&pl.id))
            .filter_map(|pl| {
                let (key, label) = pl.quick.as_ref()?;
                Some(QuickToggle {
                    plugin: pl.id.as_str().into(),
                    key: key.as_str().into(),
                    title: label.as_str().into(),
                    on: truthy(&value_of(&pl.id, key)),
                })
            })
            .collect();
        (items, quick)
    });
    ui.set_plugin_items(ModelRc::new(VecModel::from(items)));
    ui.set_quick_toggles(ModelRc::new(VecModel::from(quick)));
    fill_page(ui);
}

fn setting_rows(plugin: &Plugin) -> Vec<PluginSetting> {
    plugin
        .decls
        .iter()
        .map(|d| {
            let value = match value_of(&plugin.id, &d.key) {
                Json::Null => d.default.clone(),
                value => value,
            };
            PluginSetting {
                kind: d.kind.as_str().into(),
                key: d.key.as_str().into(),
                title: d.text.as_str().into(),
                note: d.subtext.as_str().into(),
                note_lines: note_lines(&d.subtext),
                on: truthy(&value),
                value: value.as_f64().unwrap_or(d.min) as f32,
                min: d.min as f32,
                max: d.max as f32,
                step: d.step as f32,
                suffix: d.suffix.as_str().into(),
                text: match &value {
                    Json::String(s) => s.as_str().into(),
                    Json::Null => SharedString::default(),
                    other => other.to_string().into(),
                },
            }
        })
        .collect()
}

fn fill_page(ui: &AppWindow) {
    let open = OPEN.with(|o| o.borrow().clone());
    let (title, rows) = PLUGINS.with(|p| {
        let Ok(plugins) = p.try_borrow() else { return (String::new(), Vec::new()) };
        match plugins.iter().find(|pl| pl.id == open) {
            Some(plugin) => (plugin.name.clone(), setting_rows(plugin)),
            None => (String::new(), Vec::new()),
        }
    });
    ui.set_plugin_page_title(title.into());
    ui.set_plugin_settings(ModelRc::new(VecModel::from(rows)));
}

/// Every plugin setting whose text has `query`, for the settings search:
/// (plugin id, plugin name, row).
pub fn search(query: &str) -> Vec<(String, String, PluginSetting)> {
    let query = lower(query);
    PLUGINS.with(|p| {
        let Ok(plugins) = p.try_borrow() else { return Vec::new() };
        plugins
            .iter()
            .flat_map(|pl| {
                setting_rows(pl)
                    .into_iter()
                    .filter(|row| row.kind != "header")
                    .filter(|row| {
                        lower(&row.title).contains(&query)
                            || lower(&row.note).contains(&query)
                            || lower(&pl.name).contains(&query)
                    })
                    .map(|row| (pl.id.clone(), pl.name.clone(), row))
                    .collect::<Vec<_>>()
            })
            .collect()
    })
}

fn toggle_plugin(id: SharedString) {
    SAVED.with(|s| {
        let mut saved = s.borrow_mut();
        let on = saved.enabled.get(id.as_str()).copied().unwrap_or(false);
        saved.enabled.insert(id.to_string(), !on);
    });
    save_state();
    changed();
}

fn decl_of(id: &str, key: &str) -> Option<Decl> {
    PLUGINS.with(|p| {
        p.try_borrow()
            .ok()?
            .iter()
            .find(|pl| pl.id == id)?
            .decls
            .iter()
            .find(|d| d.key == key)
            .cloned()
    })
}

pub fn set_bool(plugin: &str, key: &str) {
    let on = truthy(&value_of(plugin, key));
    set_value(plugin, key, Json::Bool(!on));
}

fn set_number(plugin: &str, key: &str, value: f32) {
    let Some(decl) = decl_of(plugin, key) else { return };
    let step = if decl.step > 0.0 { decl.step } else { 1.0 };
    let snapped = ((f64::from(value) / step).round() * step).clamp(decl.min, decl.max);
    if value_of(plugin, key).as_f64() == Some(snapped) {
        return;
    }
    let json = if snapped.fract() == 0.0 { Json::from(snapped as i64) } else { Json::from(snapped) };
    set_value(plugin, key, json);
}

fn call_button(plugin_id: &str, key: &str) {
    let result = PLUGINS.with(|p| {
        let plugins = p.try_borrow().ok()?;
        let plugin = plugins.iter().find(|pl| pl.id == plugin_id)?;
        let func = plugin.lua.as_ref()?.globals().get::<Function>("on_button").ok()?;
        Some(func.call::<Value>(key.to_owned()).map(|_| ()))
    });
    if let Some(Err(err)) = result {
        crate::menus::toast(first_line(&err.to_string()));
    }
    changed_soon();
}

/// "Установить из файла": copies a chosen *.plugin into the folder.
fn install() {
    let Some(dir) = folder() else { return };
    let dialog = rfd::AsyncFileDialog::new()
        .set_title(tr!("Install a plugin"))
        .add_filter(tr!("Ogram plugin"), &["plugin", "lua"]);
    crate::run(async move { dialog.pick_file().await.map(|f| f.path().to_path_buf()) }, move |picked| {
        let Some(path) = picked else { return };
        let Ok(source) = std::fs::read_to_string(&path) else {
            crate::menus::toast(tr!("Could not read the file"));
            return;
        };
        let Some(id) = header(&source, "__id__").filter(|id| {
            !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        }) else {
            crate::menus::toast(tr!("This is not an Ogram plugin: it has no __id__"));
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        if std::fs::write(dir.join(format!("{id}.plugin")), &source).is_err() {
            crate::menus::toast(tr!("Could not copy the plugin"));
            return;
        }
        SAVED.with(|s| {
            s.borrow_mut().enabled.insert(id.clone(), true);
        });
        save_state();
        load();
        crate::menus::toast(tr!("Plugin installed"));
    });
}

fn delete(id: SharedString) {
    let file = PLUGINS.with(|p| p.borrow().iter().find(|pl| pl.id == id.as_str()).map(|pl| pl.file.clone()));
    if let Some(file) = file {
        let _ = std::fs::remove_file(file);
    }
    SAVED.with(|s| {
        let mut saved = s.borrow_mut();
        saved.enabled.remove(id.as_str());
        saved.values.remove(id.as_str());
    });
    save_state();
    load();
    crate::menus::toast(tr!("Plugin deleted"));
}

pub fn wire(window: &AppWindow) {
    window.on_plugin_toggle(toggle_plugin);
    window.on_plugin_open(|id| open_page(&id));
    window.on_plugin_delete(delete);
    window.on_plugin_install(install);
    window.on_plugin_folder(|| {
        if let Some(dir) = folder() {
            let _ = std::fs::create_dir_all(&dir);
            crate::files::open(&dir);
        }
    });
    window.on_plugin_reload(load);
    window.on_plugin_set_bool(|plugin, key| set_bool(&plugin, &key));
    window.on_plugin_set_number(|plugin, key, value| set_number(&plugin, &key, value));
    window.on_plugin_set_text(|plugin, key, text| set_value(&plugin, &key, Json::String(text.to_string())));
    window.on_plugin_button(|plugin, key| call_button(&plugin, &key));
    window.on_quick_toggle(|plugin, key| set_bool(&plugin, &key));
    window.set_plugins_folder(folder().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default().into());
    load();
}

/// Opens a plugin's own settings page.
pub fn open_page(id: &str) {
    OPEN.with(|o| *o.borrow_mut() = id.to_owned());
    if let Some(ui) = ui() {
        fill_page(&ui);
        ui.set_plugin_open_id(id.into());
        ui.set_settings_page("plugin".into());
    }
}

/// For screenshots: the bundled plugins as rows, and one plugin's page.
#[cfg(test)]
pub(crate) fn shot_models(page: &str) -> (Vec<PluginItem>, Vec<PluginSetting>) {
    let dir = std::env::temp_dir().join(format!("ogram-shot-plugins-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let mut items = Vec::new();
    let mut rows = Vec::new();
    for (id, source) in BUNDLED {
        let path = dir.join(format!("{id}.plugin"));
        let _ = std::fs::write(&path, source);
        let plugin = load_file(&path);
        items.push(PluginItem {
            id: plugin.id.as_str().into(),
            name: plugin.name.as_str().into(),
            version: plugin.version.as_str().into(),
            author: plugin.author.as_str().into(),
            description: plugin.description.as_str().into(),
            error: SharedString::default(),
            enabled: *id != "message_filter",
            has_settings: !plugin.decls.is_empty(),
        });
        if *id == page {
            rows = setting_rows(&plugin);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    (items, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_are_read_without_running_the_script() {
        let src = "__id__ = \"ghost\"\n__version__ = '1.2'\n";
        assert_eq!(header(src, "__id__").as_deref(), Some("ghost"));
        assert_eq!(header(src, "__version__").as_deref(), Some("1.2"));
        assert_eq!(header(src, "__name__"), None);
        assert!(newer("1.10", "1.9"));
        assert!(!newer("1.0", "1.0"));
    }

    #[test]
    fn every_bundled_plugin_loads() {
        let dir = std::env::temp_dir().join(format!("ogram-plugins-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        for (id, source) in BUNDLED {
            let path = dir.join(format!("{id}.plugin"));
            std::fs::write(&path, source).unwrap();
            let plugin = load_file(&path);
            assert_eq!(plugin.error, "", "{id}");
            assert_eq!(plugin.id, *id);
            assert!(!plugin.name.is_empty());
            let lua = plugin.lua.as_ref().unwrap();
            if let Ok(func) = lua.globals().get::<Function>("features") {
                assert!(matches!(func.call::<Value>(()), Ok(Value::Table(_))), "{id}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
