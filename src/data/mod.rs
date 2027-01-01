//! Data model, storage and the compiled-in dataset.

pub mod key;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The chord model is part of this module's vocabulary - a shortcut, a trigger key and a
/// summon chord are all one `Combo` - while `Key` is reached through [`key`] by the two places
/// that name a single key: the renderer and the hook.
pub use key::Combo;

const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
const HOLD_MS_DEFAULT: u64 = 1500;
const HOLD_MS_MIN: u64 = 50;
const HOLD_MS_MAX: u64 = 10_000;
const FADE_DEFAULT: f32 = 0.04;
const FADE_MAX: f32 = 1.0;
const MAX_ROWS_DEFAULT: usize = 8;
const MAX_ROWS_MIN: usize = 3;
const MAX_ROWS_MAX: usize = 25;

/// One command and the chord that fires it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shortcut {
    /// Boxed strings and a boxed alias slice: this struct is the one field repeated thousands
    /// of times, and each `String`/`Vec` header is one word wider than it needs to be once the
    /// dataset is loaded and no longer grows (BUG-006).
    pub command: Box<str>,
    /// Human-written chord, e.g. `"Ctrl+Shift+P"`. Parsed at load, never at paint time.
    /// Optional so a tombstone can be written as `{ "command": "...", "removed": true }`.
    #[serde(default)]
    pub keys: Box<str>,
    /// Other names the same command goes by, matched by the search the way `command` is.
    /// "Developer tools" and "Inspect element" are one command with two names, and which one
    /// a user types depends on what they were taught - so both have to find it.
    #[serde(default)]
    pub aliases: Box<[String]>,
    /// Tombstone: a user file can delete a built-in entry instead of shadowing it.
    #[serde(default)]
    pub removed: bool,
}

impl Shortcut {
    pub fn combo(&self) -> Result<Combo, key::ComboError> {
        Combo::parse(&self.keys)
    }

    /// Every name this row answers to: the command first, then its aliases.
    ///
    /// The search scores all of them and keeps the best, because one command really does have
    /// two names - "Developer tools" is what the menu calls it and "inspect element" is what
    /// the person who taught you called it. Only the first is drawn; the rest are for finding.
    ///
    /// Allocating, and therefore test-only: [`crate::ui::shortcut_score`] is the production
    /// path and reads the same names without a `Vec`.
    #[allow(dead_code)]
    pub fn names(&self) -> Vec<&str> {
        let mut names = vec![self.command.as_ref()];
        names.extend(self.aliases.iter().map(|a| a.as_str()));
        names
    }
}

/// A named group of shortcuts - the row you see in S04 and the header you see in S01.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Collection {
    pub name: String,
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
}

/// An application the overlay knows how to serve.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppProfile {
    pub name: String,
    /// One of the categories in [`CATEGORY_ORDER`].
    pub category: String,
    /// Lower-case executable names that map to this profile. Several per app is normal
    /// (browsers ship `chrome.exe` and `chrome_beta.exe`, for instance).
    pub exe: Vec<String>,
    #[serde(default)]
    pub collections: Vec<Collection>,
}

impl AppProfile {
    pub fn all_shortcuts(&self) -> impl Iterator<Item = &Shortcut> {
        self.collections.iter().flat_map(|c| c.shortcuts.iter())
    }

    /// Count used by the app-card tiles on the hub (S02), which is a `should` feature and
    /// not part of this build yet.
    #[allow(dead_code)]
    pub fn total(&self) -> usize {
        self.all_shortcuts().filter(|s| !s.removed).count()
    }
}

/// An app the target supports that we have no rows for yet: enough to recognise the window
/// and name it, not enough to fill the overlay. The list was read off the target's own
/// startup log, which names every profile it loads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnownApp {
    pub name: String,
    pub category: String,
    /// Empty when the process name has not been verified. Guessing one would make the
    /// overlay claim an unrelated app is this one.
    #[serde(default)]
    pub exe: Vec<String>,
}

/// Words the interface says. Kept in the dataset rather than in the paint code so a
/// rebranding pass has one file to edit, and so the wording can be checked against the
/// recording without running the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strings {
    /// The overlay's search field. The target's own says one word; matching it is the
    /// difference between a screenshot diff passing on layout and failing on pixels.
    pub overlay_search_placeholder: String,
    /// The hub's app filter, which is a longer phrase because the field is wider.
    pub hub_search_placeholder: String,
    pub overlay_empty: String,
    pub overlay_no_match: String,
    pub overlay_no_match_hint: String,
    pub collections_label: String,
    pub contribute_label: String,
    pub edit_shortcuts_label: String,
    pub drill_remaining_label: String,
    pub drill_mastered_label: String,
    pub drill_skip_label: String,
}

impl Default for Strings {
    fn default() -> Self {
        Self {
            overlay_search_placeholder: "Search".into(),
            hub_search_placeholder: "Search an app".into(),
            overlay_empty: "No shortcuts listed for this app yet".into(),
            overlay_no_match: "Nothing matches that search".into(),
            overlay_no_match_hint: "Add your own in apps.json".into(),
            collections_label: "collections".into(),
            contribute_label: "Contribute on GitHub".into(),
            edit_shortcuts_label: "Improve or change shortcuts".into(),
            drill_remaining_label: "remaining".into(),
            drill_mastered_label: "mastered".into(),
            drill_skip_label: "Skip for now".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The key - or key set - a *hold* is measured on: the target's `LongPressKey`, freed from
    /// the four modifiers that setting offered. Anything [`Combo::parse_trigger`] reads works,
    /// so `"ctrl"`, `"f13"`, `"capslock"`, `"grave"` and `"ctrl+shift"` are all valid, spelled
    /// the same way as every other chord in this project and case-insensitively.
    ///
    /// The keys are watched, never swallowed, so the best trigger is a key that does nothing on
    /// its own: a modifier, a high function key, or one of the spare keys.
    pub trigger: String,
    /// How long the trigger must be held before the overlay appears (`LongPressDelay`).
    #[serde(default = "hold_ms_default", deserialize_with = "de_hold_ms")]
    pub hold_ms: u64,
    /// Long-press mode on or off (`LongPressShortcutEnabled`).
    pub long_press_enabled: bool,
    /// Instant mode (`StaticShortcutEnabled`): the chord below brings the sheet up the moment
    /// it is complete, with no hold, and it stays up until the user leaves it.
    pub instant_enabled: bool,
    /// The instant chord, written the way every other chord in this project is written
    /// (`StaticShortcutKeys`, which the observed configuration spells `[91, 18]` = Win+Alt).
    /// Parsed by [`Combo::parse_hotkey`], which like this field is about pressing keys
    /// together rather than firing one into an app. Any key or keys will do; two of them is
    /// the minimum, because a one-key instant trigger is a stolen keystroke.
    pub instant_hotkey: String,
    /// Above zero the panel fades in and out; zero snaps it. The number is the switch, not a
    /// strength, so the recorded `0.04` keeps the animation on.
    #[serde(default = "fade_default", deserialize_with = "de_fade")]
    pub fade: f32,
    pub theme: Theme,
    pub run_on_startup: bool,
    #[serde(default = "max_rows_default", deserialize_with = "de_max_rows")]
    pub max_rows: usize,
}

fn hold_ms_default() -> u64 {
    HOLD_MS_DEFAULT
}

fn fade_default() -> f32 {
    FADE_DEFAULT
}

fn max_rows_default() -> usize {
    MAX_ROWS_DEFAULT
}

fn deserialize_finite_number<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value.as_f64().filter(|n| n.is_finite()))
}

fn de_hold_ms<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match deserialize_finite_number(deserializer)? {
        Some(n) if n >= 0.0 => (n.round() as u64).clamp(HOLD_MS_MIN, HOLD_MS_MAX),
        _ => HOLD_MS_DEFAULT,
    })
}

fn de_fade<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match deserialize_finite_number(deserializer)? {
        Some(n) if n >= 0.0 => {
            if n > f64::from(FADE_MAX) {
                FADE_MAX
            } else {
                n as f32
            }
        }
        _ => FADE_DEFAULT,
    })
}

fn de_max_rows<'de, D>(deserializer: D) -> Result<usize, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match deserialize_finite_number(deserializer)? {
        Some(n) if n >= 0.0 => {
            (n.round() as usize).clamp(MAX_ROWS_MIN, MAX_ROWS_MAX)
        }
        _ => MAX_ROWS_DEFAULT,
    })
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            trigger: "ctrl".into(),
            // 1.5 s, not 1 s: the target's own settings log writes a first hold of
            // `00:00:01.5` before any of the user's changes, and a shorter threshold fires
            // the overlay every time someone uses Ctrl+C.
            hold_ms: HOLD_MS_DEFAULT,
            // The mode this product was built around, so it is the one that ships on.
            long_press_enabled: true,
            // Off by default: a second global chord the user has not asked for is a key
            // binding stolen from whatever else uses it. The recorded configuration had it
            // on and long-press off, which is a choice, not a default.
            instant_enabled: false,
            instant_hotkey: "Win+Alt".into(),
            fade: FADE_DEFAULT,
            theme: Theme::default(),
            run_on_startup: false,
            max_rows: MAX_ROWS_DEFAULT,
        }
    }
}

impl Settings {
    fn sanitize(&mut self) {
        self.hold_ms = self.hold_ms.clamp(HOLD_MS_MIN, HOLD_MS_MAX);
        if !self.fade.is_finite() || self.fade < 0.0 {
            self.fade = FADE_DEFAULT;
        } else {
            self.fade = self.fade.min(FADE_MAX);
        }
        self.max_rows = self.max_rows.clamp(MAX_ROWS_MIN, MAX_ROWS_MAX);
    }

    pub fn hold(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.hold_ms.clamp(HOLD_MS_MIN, HOLD_MS_MAX))
    }

    /// Visible rows cap, clamped to a safe range so a bad config cannot hide the list or
    /// ask for a window taller than the screen.
    pub fn max_rows(&self) -> usize {
        self.max_rows.clamp(MAX_ROWS_MIN, MAX_ROWS_MAX)
    }

    /// The key set a hold is measured on, as written. `None` when the mode is off or the
    /// spelling is not a key this build knows.
    ///
    /// The same bargain [`Triggers::chord_keys`] strikes: this file is hand-edited, and the
    /// answer to a typo is that one setting going off with a line in the log - never the app,
    /// and never a silent substitution of some key the user did not ask for.
    fn hold_keys(&self) -> Option<Combo> {
        if !self.long_press_enabled {
            return None;
        }
        match Combo::parse_trigger(&self.trigger) {
            Ok(c) => Some(c),
            Err(e) => {
                tracing::error!(trigger = %self.trigger, error = %e,
                    "trigger does not parse; the long-press trigger is off");
                None
            }
        }
    }

    /// Both trigger modes, read once, in the shape the hook and the tray icon want them: a
    /// list of codes per mode, where an empty list means watch for nothing. An empty hold is
    /// what a turned-off mode and an unreadable key both come to, and an empty chord likewise
    /// means no chord is watched - a resident utility must not install a keystroke callback
    /// for a trigger the user did not successfully ask for.
    pub fn triggers(&self) -> Triggers {
        Triggers { hold: self.hold_keys(), chord: self.instant_keys() }
    }

    /// The summon chord as written, or `None` when the mode is off or the spelling fails. Off
    /// means off without a word in the log, because a string the user has told this build to
    /// ignore is not a typo worth reporting.
    fn instant_keys(&self) -> Option<Combo> {
        if !self.instant_enabled {
            return None;
        }
        match Combo::parse_hotkey(&self.instant_hotkey) {
            Ok(c) => Some(c),
            Err(e) => {
                tracing::error!(hotkey = %self.instant_hotkey, error = %e,
                    "instant_hotkey does not parse; the instant trigger is off");
                None
            }
        }
    }
}

/// The two trigger modes, resolved from the settings into keys.
#[derive(Debug, Clone, Default)]
pub struct Triggers {
    /// The key set a hold is measured on; `None` when that mode is off or unreadable.
    pub hold: Option<Combo>,
    /// The instant summon chord; `None` when that mode is off or unreadable.
    pub chord: Option<Combo>,
}

impl Triggers {
    /// The hold keys as the hook wants them, canonical order. Empty is "watch for no hold".
    pub fn hold_keys(&self) -> Vec<u32> {
        codes(&self.hold)
    }

    /// The chord keys as the hook wants them. Empty is "watch for no chord", which is also the
    /// answer to an unparseable `instant_hotkey`: a typo in one setting of a hand-edited file
    /// disables that setting and says so in the log rather than putting the whole trigger path
    /// out of action.
    pub fn chord_keys(&self) -> Vec<u32> {
        codes(&self.chord)
    }

    /// What the tray icon says, so the one place this product tells a user how to summon the
    /// sheet names the key it is actually watching. One mode per sentence, because a shell
    /// tooltip is 63 UTF-16 units long, and the hold is what someone who has never seen the app
    /// needs; the chord is the fallback for the user who switched the hold off on purpose.
    pub fn hint(&self) -> String {
        if let Some(keys) = &self.hold {
            return format!("shortcut-sheet - hold {keys} to see shortcuts");
        }
        if let Some(chord) = &self.chord {
            return format!("shortcut-sheet - press {chord} to see shortcuts");
        }
        "shortcut-sheet - no trigger key is switched on".into()
    }
}

/// A watched set in the hook's shape: plain codes, canonical order, nothing when off.
fn codes(combo: &Option<Combo>) -> Vec<u32> {
    match combo {
        Some(c) => c.0.iter().map(|k| u32::from(k.vk())).collect(),
        None => Vec::new(),
    }
}

/// Progress for one (app, collection) pair. Shape mirrors what the original keeps:
/// two lists of command names, no timestamps.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Learning {
    #[serde(default)]
    pub learnt: Vec<String>,
    #[serde(default)]
    pub mastered: Vec<String>,
}

impl Learning {
    /// Never seen in the overlay: not in either list. Drives the hub's "n remaining" count.
    #[allow(dead_code)]
    pub fn is_new(&self, command: &str) -> bool {
        !self.learnt.iter().any(|c| c == command) && !self.is_mastered(command)
    }

    pub fn is_mastered(&self, command: &str) -> bool {
        self.mastered.iter().any(|c| c == command)
    }

    /// Fired at least once from the overlay.
    pub fn learn(&mut self, command: &str) {
        if !self.learnt.iter().any(|c| c == command) && !self.is_mastered(command) {
            self.learnt.push(command.to_string());
        }
    }

    /// Used correctly in the drill (S05) - the list the original's own LearningData keeps.
    pub fn master(&mut self, command: &str) {
        self.learnt.retain(|c| c != command);
        if !self.mastered.iter().any(|c| c == command) {
            self.mastered.push(command.to_string());
        }
    }
}

/// The hub groups apps by category; kept here so the dataset owns the ordering. The target
/// sorts both categories and the cards inside them alphabetically, and this list is that
/// order - two names came out of its own section headers rather than out of ours:
/// "Digital Audio Workstations (DAWs)" and "Miscellaneous".
#[allow(dead_code)]
pub const CATEGORY_ORDER: &[&str] = &[
    "Browsers & Internet",
    "Communication",
    "Development & Coding",
    "Digital Audio Workstations (DAWs)",
    "Graphics & Design",
    "Media Players",
    "Miscellaneous",
    "Productivity & Office",
    "Utilities & Tools",
    "Video Games",
];

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("could not read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not parse {path}: {message}")]
    Parse { path: PathBuf, message: String },
    #[error("could not write {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("bad shortcut in {context}: {source}")]
    Key {
        context: String,
        #[source]
        source: key::ComboError,
    },
}

/// Everything the built-in `apps.json` holds: the rows, the words, and what a fresh install
/// starts with. The user's own files stay a bare array of profiles - they are the edit
/// surface, and asking someone to find the right object to nest their shortcut in is a worse
/// interface than appending to a list.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Dataset {
    pub strings: Strings,
    pub defaults: Settings,
    pub apps: Vec<AppProfile>,
    pub known_apps: Vec<KnownApp>,
}

/// Where a process name lands in the catalogue. Two lists, two answers, one index: a profile
/// has rows to show, a roster entry has only a name and a category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    /// A profile with shortcuts in it, by index into [`Catalog::apps`].
    Profile(usize),
    /// A name the roster knows and this build ships no rows for, by index into
    /// [`Catalog::known_apps`].
    Roster(usize),
}

/// Everything the app knows, merged and indexed.
pub struct Catalog {
    pub apps: Vec<AppProfile>,
    by_exe: HashMap<Box<str>, Shelf>,
    pub settings: Settings,
    /// The words the interface says, read by the overlay on every frame it paints.
    pub strings: Strings,
    /// Apps the target supports that we have no rows for: enough to recognise the window and
    /// name it, not enough to fill the overlay. The list was read off the target's own startup
    /// log, which names every profile it loads.
    pub known_apps: Vec<KnownApp>,
    learning: HashMap<(String, String), Learning>,
    dir: PathBuf,
}

impl Catalog {
    /// Built-in dataset, then user files merged over it.
    ///
    /// Only the compiled-in dataset can fail the load. Everything the user or the app writes
    /// is degraded instead: a background utility that disappears because of one mistyped
    /// comma is a worse failure than one ignored file. What is skipped gets logged.
    pub fn load(dir: &Path) -> Result<Self, StoreError> {
        let mut doc: Dataset =
            serde_json::from_str(BUILTIN).map_err(|e| StoreError::Parse {
                path: dir.join("builtin"),
                message: e.to_string(),
            })?;

        validate(&doc.apps)?;

        let mut apps = std::mem::take(&mut doc.apps);

        let user_dir = dir.join("apps");
        if user_dir.is_dir() {
            for entry in std::fs::read_dir(&user_dir).map_err(|s| StoreError::Read {
                path: user_dir.clone(),
                source: s,
            })? {
                let path = entry.map_err(|s| StoreError::Read {
                    path: user_dir.clone(),
                    source: s,
                })?.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let text = match read_text_file(&path) {
                    Ok(t) => t,
                    Err(source) => {
                        tracing::error!(file = %path.display(), error = %source,
                            "could not read a shortcut file; skipping it");
                        continue;
                    }
                };
                let extra: Vec<AppProfile> = match serde_json::from_str(&text) {
                    Ok(v) => v,
                    Err(e) => {
                        // Names the file and the parse position, so the user can fix it.
                        tracing::error!(file = %path.display(), error = %e,
                            "could not parse a shortcut file; skipping it");
                        continue;
                    }
                };
                let extra = screen_out_bad_rows(extra, &path);
                for app in extra {
                    match apps.iter_mut().find(|a| a.name == app.name) {
                        Some(existing) => merge_app(existing, app),
                        None => apps.push(app),
                    }
                }
            }
        }

        // The merge is over: shrink every Vec the loader grew, so the resident copy carries
        // no spare capacity for the rest of the session (BUG-006).
        for app in &mut apps {
            app.exe.shrink_to_fit();
            app.collections.shrink_to_fit();
            for col in &mut app.collections {
                col.shortcuts.shrink_to_fit();
            }
        }

        // One namespace, two shelves: `no_exe_is_claimed_twice` is the test that keeps
        // "which app is this window" from ever having two answers.
        let mut by_exe: HashMap<Box<str>, Shelf> = HashMap::new();
        for (i, app) in apps.iter().enumerate() {
            for exe in &app.exe {
                by_exe.insert(exe.to_ascii_lowercase().into_boxed_str(), Shelf::Profile(i));
            }
        }
        for known in &mut doc.known_apps {
            known.exe.shrink_to_fit();
        }
        for (i, known) in doc.known_apps.iter().enumerate() {
            for exe in &known.exe {
                by_exe
                    .entry(exe.to_ascii_lowercase().into_boxed_str())
                    .or_insert(Shelf::Roster(i));
            }
        }

        let settings = Settings::load(dir, &doc.defaults);
        let learning = Learning::load_all(dir);

        Ok(Self {
            apps,
            by_exe,
            settings,
            strings: doc.strings,
            known_apps: doc.known_apps,
            learning,
            dir: dir.to_path_buf(),
        })
    }

    /// The profile for a process name, if we ship rows for it.
    pub fn find_by_exe(&self, exe: &str) -> Option<&AppProfile> {
        match self.locate(exe)? {
            Shelf::Profile(i) => Some(&self.apps[i]),
            Shelf::Roster(_) => None,
        }
    }

    /// Which shelf a process name sits on. Detection goes through this rather than
    /// [`Catalog::find_by_exe`] because "we know this app and have nothing for it" is a
    /// different answer from "we have never heard of this app", and only the second one
    /// should leave the overlay off entirely.
    pub fn locate(&self, exe: &str) -> Option<Shelf> {
        let exe = exe.to_ascii_lowercase();
        self.by_exe.get(exe.as_str()).copied()
    }

    /// The roster entry for a process name we recognise but have no rows for.
    pub fn known_app(&self, exe: &str) -> Option<&KnownApp> {
        match self.locate(exe)? {
            Shelf::Roster(i) => Some(&self.known_apps[i]),
            Shelf::Profile(_) => None,
        }
    }

    pub fn app(&self, name: &str) -> Option<&AppProfile> {
        self.apps.iter().find(|a| a.name == name)
    }

    /// Does either shelf know this name? A display name is the only handle the command line
    /// and the hub give us, and "an app with no rows" must not read as "a typo": both are
    /// displayable, and only the second one is worth quitting over.
    pub fn knows(&self, name: &str) -> bool {
        self.apps.iter().any(|a| a.name == name)
            || self.known_apps.iter().any(|k| k.name == name)
    }

    /// Category grouping for the hub grid (S02). Not wired into the overlay build yet.
    #[allow(dead_code)]
    pub fn by_category(&self) -> Vec<(&'static str, Vec<&AppProfile>)> {
        CATEGORY_ORDER
            .iter()
            .filter_map(|cat| {
                let apps: Vec<&AppProfile> =
                    self.apps.iter().filter(|a| &a.category == cat).collect();
                if apps.is_empty() {
                    None
                } else {
                    Some((*cat, apps))
                }
            })
            .collect()
    }

    /// Read side of the progress file. The overlay does not show mastery state yet, so the
    /// first consumer is the hub and drill (S02, S05).
    #[allow(dead_code)]
    pub fn learning(&self, app: &str, collection: &str) -> &Learning {
        static EMPTY: Learning = Learning { learnt: Vec::new(), mastered: Vec::new() };
        self.learning.get(&(app.into(), collection.into())).unwrap_or(&EMPTY)
    }

    /// The user picked this row out of the overlay and had it fired: that is the "learnt"
    /// half of the original's progress model.
    pub fn record_learnt(&mut self, app: &str, collection: &str, command: &str) {
        let key = (app.to_string(), collection.to_string());
        let entry = self.learning.entry(key).or_default();
        let before = entry.learnt.len();
        entry.learn(command);
        if entry.learnt.len() == before {
            return; // already recorded, nothing to rewrite
        }
        if let Err(e) = self.save_learning(app, collection) {
            tracing::warn!(error = %e, "could not persist progress");
        }
    }

    /// Promoted by the timed drill (S05).
    #[allow(dead_code)]
    pub fn record_mastered(&mut self, app: &str, collection: &str, command: &str) {
        let key = (app.to_string(), collection.to_string());
        let entry = self.learning.entry(key).or_default();
        entry.master(command);
        if let Err(e) = self.save_learning(app, collection) {
            tracing::warn!(error = %e, "could not persist progress");
        }
    }

    fn save_learning(&self, app: &str, collection: &str) -> Result<(), StoreError> {
        let key = (app.to_string(), collection.to_string());
        let Some(l) = self.learning.get(&key) else { return Ok(()) };
        let dir = self.dir.join("learning");
        std::fs::create_dir_all(&dir).ok();
        // One file per app+collection, named with the first `_` as the split point - the
        // shape found in the original's own LearningData folder. Names coming out of the
        // dataset can contain characters Windows refuses in a filename, so they are dropped.
        let path = dir.join(format!(
            "{}_{}.json",
            sanitize_filename(app),
            sanitize_filename(collection)
        ));
        write_atomic(&path, &serde_json::to_vec_pretty(l).unwrap())
    }

    #[allow(dead_code)]
    pub fn save_settings(&self) -> Result<(), StoreError> {
        Settings::save(&self.dir, &self.settings)?;
        crate::platform::sync_run_on_startup(self.settings.run_on_startup);
        Ok(())
    }
}

/// Strip what NTFS will not accept in a file name.
fn sanitize_filename(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect()
}

fn validate(apps: &[AppProfile]) -> Result<(), StoreError> {
    for app in apps {
        for col in &app.collections {
            for s in &col.shortcuts {
                s.combo().map_err(|source| StoreError::Key {
                    context: format!("{} / {} / {}", app.name, col.name, s.command),
                    source,
                })?;
            }
        }
    }
    Ok(())
}

/// A built-in typo is our bug and must stop startup; a typo in the user's own file is not.
/// One mistyped line there must not send a background utility quietly away, and must not
/// delete the working shortcut the user was trying to override - so the bad rows are dropped
/// here, before the merge, name by name, and the rest of the file still lands.
fn screen_out_bad_rows(mut apps: Vec<AppProfile>, path: &Path) -> Vec<AppProfile> {
    for app in &mut apps {
        for col in &mut app.collections {
            col.shortcuts.retain(|s| match s.combo() {
                Ok(_) => true,
                // A tombstone's chord is never parsed, drawn or fired, so a removal survives
                // even when the user leaves a meaningless string in `keys`.
                Err(_) if s.removed => true,
                Err(e) => {
                    tracing::warn!(
                        file = %path.display(),
                        app = %app.name,
                        collection = %col.name,
                        command = %s.command,
                        keys = %s.keys,
                        error = %e,
                        "skipping a shortcut this build cannot parse or fire"
                    );
                    false
                }
            });
        }
    }
    apps
}

/// User entries win by command name; `removed: true` deletes.
fn merge_app(into: &mut AppProfile, from: AppProfile) {
    for col in from.collections {
        let target = match into.collections.iter_mut().find(|c| c.name == col.name) {
            Some(c) => c,
            None => {
                into.collections.push(Collection { name: col.name.clone(), shortcuts: vec![] });
                into.collections.last_mut().unwrap()
            }
        };
        for s in col.shortcuts {
            match target.shortcuts.iter_mut().find(|x| x.command == s.command) {
                Some(existing) => {
                    if s.removed {
                        existing.removed = true;
                    } else {
                        *existing = s;
                    }
                }
                None => target.shortcuts.push(s),
            }
        }
    }
    for exe in from.exe {
        let exe = exe.to_ascii_lowercase();
        if !into.exe.iter().any(|e| e.eq_ignore_ascii_case(&exe)) {
            into.exe.push(exe);
        }
    }
}

fn read_text_file(path: &Path) -> std::io::Result<String> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "refusing to follow a symlink",
        ));
    }
    if !meta.file_type().is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    if meta.len() > MAX_CONFIG_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file exceeds the 1 MiB limit",
        ));
    }
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_CONFIG_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file exceeds the 1 MiB limit",
        ));
    }
    String::from_utf8(bytes)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let mut tmp_name = path.as_os_str().to_os_string();
    tmp_name.push(".tmp");
    let tmp = PathBuf::from(tmp_name);
    let result = (|| {
        let mut file = std::fs::File::create(&tmp).map_err(|source| StoreError::Write {
            path: tmp.clone(),
            source,
        })?;
        file.write_all(bytes).map_err(|source| StoreError::Write {
            path: tmp.clone(),
            source,
        })?;
        file.sync_all().map_err(|source| StoreError::Write {
            path: tmp.clone(),
            source,
        })?;
        drop(file);
        std::fs::rename(&tmp, path).map_err(|source| StoreError::Write {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

impl Settings {
    /// A settings file this build cannot read is not worth refusing to start over: the
    /// defaults are safe, and the broken file is left alone for the user to fix.
    ///
    /// `fallback` is the dataset's own `defaults` block, so what a fresh install does is
    /// written in the data file and not duplicated in two languages.
    fn load(dir: &Path, fallback: &Settings) -> Settings {
        let mut fallback = fallback.clone();
        fallback.sanitize();
        let path = dir.join("settings.json");
        if !path.exists() {
            return fallback;
        }
        let text = match read_text_file(&path) {
            Ok(t) => t,
            Err(e) => {
                tracing::error!(file = %path.display(), error = %e,
                    "could not read settings; falling back to defaults");
                return fallback;
            }
        };
        match serde_json::from_str::<Settings>(&text) {
            Ok(mut s) => {
                s.sanitize();
                s
            }
            Err(e) => {
                tracing::error!(file = %path.display(), error = %e,
                    "could not parse settings; falling back to defaults");
                fallback
            }
        }
    }

    #[allow(dead_code)]
    fn save(dir: &Path, s: &Settings) -> Result<(), StoreError> {
        std::fs::create_dir_all(dir).ok();
        let mut s = s.clone();
        s.sanitize();
        write_atomic(&dir.join("settings.json"), &serde_json::to_vec_pretty(&s).unwrap())
    }
}

impl Learning {
    /// Progress is the least important file in the directory and the most likely to be
    /// half-written by a crash, so a damaged one is skipped rather than fatal.
    fn load_all(dir: &Path) -> HashMap<(String, String), Learning> {
        let mut out = HashMap::new();
        let ldir = dir.join("learning");
        if !ldir.is_dir() {
            return out;
        }
        let entries = match std::fs::read_dir(&ldir) {
            Ok(entries) => entries,
            Err(source) => {
                tracing::error!(dir = %ldir.display(), error = %source,
                    "could not list the progress folder; starting with no progress");
                return out;
            }
        };
        for entry in entries {
            let path = match entry {
                Ok(e) => e.path(),
                Err(source) => {
                    tracing::warn!(dir = %ldir.display(), error = %source,
                        "unreadable entry in the progress folder");
                    continue;
                }
            };
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();
            let Some((app, collection)) = stem.split_once('_') else { continue };
            let text = match read_text_file(&path) {
                Ok(t) => t,
                Err(source) => {
                    tracing::warn!(file = %path.display(), error = %source,
                        "could not read a progress file; skipping it");
                    continue;
                }
            };
            match serde_json::from_str(&text) {
                Ok(l) => {
                    out.insert((app.to_string(), collection.to_string()), l);
                }
                Err(e) => {
                    tracing::warn!(file = %path.display(), error = %e,
                        "could not parse a progress file; skipping it");
                }
            }
        }
        out
    }
}

/// The compiled-in dataset. Ships inside the exe so a fresh machine with no data
/// directory still shows something the first time you hold the key.
pub const BUILTIN: &str = include_str!("apps.json");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_dataset_is_valid_json_and_parses() {
        let doc: Dataset = serde_json::from_str(BUILTIN).expect("builtin apps.json");
        assert!(!doc.apps.is_empty());
        validate(&doc.apps).expect("every built-in combo parses");
    }

    #[test]
    fn every_builtin_app_has_an_exe_and_a_category_in_order() {
        let doc: Dataset = serde_json::from_str(BUILTIN).unwrap();
        for a in &doc.apps {
            assert!(!a.exe.is_empty(), "{} names no executable", a.name);
            assert!(
                CATEGORY_ORDER.contains(&a.category.as_str()),
                "{} has category '{}' which is not in CATEGORY_ORDER",
                a.name,
                a.category
            );
            for e in &a.exe {
                assert_eq!(e, &e.to_ascii_lowercase(), "{} lists exe '{e}' not lower-case", a.name);
                assert!(e.ends_with(".exe"), "{} lists '{e}' without .exe", a.name);
            }
        }
    }

    #[test]
    fn no_exe_is_claimed_twice() {
        let doc: Dataset = serde_json::from_str(BUILTIN).unwrap();
        let mut seen = HashMap::new();
        // The roster and the profiles share one namespace: a name in both, or an exe claimed
        // by both, would make "which app is this" have two answers.
        let claims = doc
            .apps
            .iter()
            .map(|a| (a.name.as_str(), a.exe.iter()))
            .chain(doc.known_apps.iter().map(|a| (a.name.as_str(), a.exe.iter())));
        for (name, exes) in claims {
            for e in exes {
                if let Some(prev) = seen.insert(e.clone(), name.to_string()) {
                    panic!("'{e}' maps to both '{prev}' and '{name}'");
                }
            }
        }
    }

    /// The roster is the target's own app list, read from the names it logs while loading.
    /// Every entry has to be placeable on the hub, and an unverified process name has to stay
    /// empty rather than become a guess.
    #[test]
    fn every_known_app_is_placeable_and_claims_no_unverified_exe() {
        let doc: Dataset = serde_json::from_str(BUILTIN).unwrap();
        assert!(doc.known_apps.len() > 40, "the roster lost most of the target's apps");
        let mut names = std::collections::HashSet::new();
        for k in &doc.known_apps {
            assert!(
                CATEGORY_ORDER.contains(&k.category.as_str()),
                "roster entry '{}' has category '{}'",
                k.name,
                k.category
            );
            for e in &k.exe {
                assert_eq!(e, &e.to_ascii_lowercase(), "'{e}' is not lower-case");
                assert!(e.ends_with(".exe"), "'{e}' is not a process name");
            }
            assert!(
                names.insert(k.name.clone()),
                "'{}' is in the roster twice",
                k.name
            );
            assert!(
                doc.apps.iter().all(|a| a.name != k.name),
                "'{}' is both a profile and a roster entry",
                k.name
            );
        }
    }

    /// Wording is part of the visual diff: a field that says something else fails the
    /// screenshot even when every pixel of layout lines up.
    #[test]
    fn the_dataset_carries_the_words_the_interface_says() {
        let doc: Dataset = serde_json::from_str(BUILTIN).unwrap();
        assert_eq!(doc.strings.overlay_search_placeholder, "Search");
        assert_eq!(doc.strings.hub_search_placeholder, "Search an app");
        for (name, value) in [
            ("overlay_empty", &doc.strings.overlay_empty),
            ("overlay_no_match", &doc.strings.overlay_no_match),
            ("overlay_no_match_hint", &doc.strings.overlay_no_match_hint),
            ("collections_label", &doc.strings.collections_label),
            ("contribute_label", &doc.strings.contribute_label),
            ("edit_shortcuts_label", &doc.strings.edit_shortcuts_label),
            ("drill_remaining_label", &doc.strings.drill_remaining_label),
            ("drill_mastered_label", &doc.strings.drill_mastered_label),
            ("drill_skip_label", &doc.strings.drill_skip_label),
        ] {
            assert!(!value.trim().is_empty(), "{name} is empty in the dataset");
        }
        // And the file, not the Rust default, is what a fresh install reads.
        assert_eq!(doc.strings, Strings::default());
    }

    #[test]
    fn a_fresh_install_takes_its_settings_from_the_dataset() {
        // No settings.json at all: the defaults block is the only place this can come from,
        // which is what keeps "what the app does on day one" reviewable in the data file.
        let dir = tempdir("fresh-defaults");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = Catalog::load(&dir).unwrap();
        assert_eq!(c.settings.hold_ms, 1500);
        assert_eq!(c.settings.trigger, "ctrl");
        let hold = c.settings.triggers().hold_keys();
        assert_eq!(hold, vec![0x11], "the stock hold is measured on Ctrl");
        assert_eq!(c.settings.theme, Theme::System);
        assert!(c.settings.long_press_enabled, "the mode the product is built around");
        assert!(!c.settings.instant_enabled, "a second global chord is opt-in");
        assert_eq!(c.settings.instant_hotkey, "Win+Alt");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The two modes the target's own `KeyboardShortcut` setting carries, in the shape our
    /// settings file writes them: one is a key and a delay, the other is a chord.
    #[test]
    fn both_trigger_modes_are_configurable_and_independent() {
        let s: Settings = serde_json::from_str(
            r#"{"long_press_enabled":false,"instant_enabled":true,"instant_hotkey":"Win+Alt"}"#,
        )
        .unwrap();
        assert!(!s.long_press_enabled);
        assert_eq!(s.triggers().chord_keys(), vec![0x5B, 0x12], "Win then Alt, canonical order");

        // Recorded as the very first write in the target's log: instant mode on with the
        // plain Ctrl code, which is a chord of one and therefore not a chord at all.
        let s: Settings =
            serde_json::from_str(r#"{"instant_enabled":true,"instant_hotkey":"Ctrl"}"#).unwrap();
        let bare = s.triggers().chord_keys();
        assert!(bare.is_empty(), "a bare modifier cannot be an instant trigger");
    }

    #[test]
    fn an_off_instant_mode_never_reads_the_chord() {
        // Off means off, even with a perfectly good value in the file: the hook must not
        // install a chord watcher the user turned off, and must not complain about a string
        // it has been told to ignore.
        let s: Settings = serde_json::from_str(
            r#"{"instant_enabled":false,"instant_hotkey":"Win+TotallyBogus"}"#,
        )
        .unwrap();
        assert!(s.triggers().chord_keys().is_empty());
    }

    #[test]
    fn a_broken_chord_disables_the_instant_mode_rather_than_the_app() {
        let s: Settings =
            serde_json::from_str(r#"{"instant_enabled":true,"instant_hotkey":"Win+Banan"}"#)
                .unwrap();
        assert!(s.triggers().chord_keys().is_empty(), "a typo must not kill the hold trigger");
        // And the mode the user is actually relying on still works.
        assert_eq!(s.trigger, "ctrl");
        assert_eq!(s.hold(), std::time::Duration::from_millis(1500));
    }

    /// The feature the four-variant `LongPressKey` of the original could not offer: the key a
    /// hold is measured on is now any key the parser knows, spelled one way everywhere.
    #[test]
    fn a_hold_can_be_measured_on_any_key_the_parser_knows() {
        for (spelling, vks) in [
            ("ctrl", vec![0x11]),
            ("alt", vec![0x12]),
            ("Win", vec![0x5B]),
            ("f13", vec![0x7C]),
            ("capslock", vec![0x14]),
            ("grave", vec![0xC0]),
            ("menu", vec![0x5D]),
            // A key set is a trigger too, and it arrives in canonical order however it was
            // written, because the hook compares codes, not spellings.
            ("shift+ctrl", vec![0x11, 0x10]),
            ("Ctrl+Shift+P", vec![0x11, 0x10, 0x50]),
        ] {
            let s: Settings =
                serde_json::from_str(&format!(r#"{{"trigger":"{spelling}"}}"#)).unwrap();
            assert_eq!(s.triggers().hold_keys(), vks, "'{spelling}'");
        }
    }

    #[test]
    fn an_unreadable_trigger_disables_the_hold_instead_of_guessing_one() {
        // Substituting the built-in Ctrl here would mean the app quietly watched a key the
        // user had rejected, which is a worse answer than the mode being off with a log line.
        let s: Settings = serde_json::from_str(r#"{"trigger":"banshee"}"#).unwrap();
        assert!(s.triggers().hold_keys().is_empty());
        // Two ordinary keys are a sequence nobody can hold, so that is refused too.
        let s: Settings = serde_json::from_str(r#"{"trigger":"K+S"}"#).unwrap();
        assert!(s.triggers().hold_keys().is_empty());
        // Everything else in the file is still believed.
        assert_eq!(s.hold_ms, 1500);
        assert_eq!(s.instant_hotkey, "Win+Alt");
    }

    #[test]
    fn an_off_hold_mode_never_reads_the_trigger_key() {
        // The mirror of `an_off_instant_mode_never_reads_the_chord`: off means off, so a
        // turned-off mode neither watches a key nor complains about the string beside it.
        let s: Settings =
            serde_json::from_str(r#"{"long_press_enabled":false,"trigger":"Banshee"}"#).unwrap();
        assert!(s.triggers().hold_keys().is_empty());
    }

    /// The tray tooltip is the one place this app tells a user how to summon it, so it has to
    /// agree with the settings rather than with the key the first build shipped.
    #[test]
    fn the_tray_names_the_key_the_trigger_is_actually_watching() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.triggers().hint(), "shortcut-sheet - hold Ctrl to see shortcuts");
        let s: Settings = serde_json::from_str(r#"{"trigger":"f13"}"#).unwrap();
        assert_eq!(s.triggers().hint(), "shortcut-sheet - hold F13 to see shortcuts");
        let s: Settings = serde_json::from_str(r#"{"trigger":"capslock"}"#).unwrap();
        assert_eq!(s.triggers().hint(), "shortcut-sheet - hold Caps to see shortcuts");
        let s: Settings = serde_json::from_str(r#"{"trigger":"shift+ctrl"}"#).unwrap();
        assert_eq!(s.triggers().hint(), "shortcut-sheet - hold Ctrl+Shift to see shortcuts");
        // Long-press off falls through to the chord, and both off says so plainly instead of
        // naming a key that does nothing. Both sentences fit a shell tip, which is 63 units.
        let s: Settings = serde_json::from_str(
            r#"{"long_press_enabled":false,"instant_enabled":true,"instant_hotkey":"Win+Alt"}"#,
        )
        .unwrap();
        assert_eq!(s.triggers().hint(), "shortcut-sheet - press Win+Alt to see shortcuts");
        let s: Settings = serde_json::from_str(r#"{"trigger":"banshee"}"#).unwrap();
        assert_eq!(s.triggers().hint(), "shortcut-sheet - no trigger key is switched on");
    }

    /// The reason both modes resolve in one call: the keys the hook watches and the sentence
    /// the tray icon shows are two readings of one answer, so they cannot drift apart.
    #[test]
    fn the_hook_and_the_tooltip_are_one_answer_read_twice() {
        let s: Settings =
            serde_json::from_str(r#"{"trigger":"ctrl+shift","instant_enabled":true}"#).unwrap();
        let t = s.triggers();
        assert_eq!(t.hold_keys(), vec![0x11, 0x10], "what the hook is told to watch");
        assert_eq!(t.chord_keys(), vec![0x5B, 0x12]);
        assert!(t.hint().contains("Ctrl+Shift"), "the tooltip names the same keys: {}", t.hint());
    }

    /// Detection needs the roster, or every app the target supports and we have not written
    /// rows for looks like an app nobody has heard of.
    #[test]
    fn the_roster_is_indexed_for_detection() {
        let dir = tempdir("roster-index");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = Catalog::load(&dir).unwrap();

        // A name we ship rows for sits on the profile shelf...
        assert!(matches!(c.locate("chrome.exe"), Some(Shelf::Profile(_))));
        assert!(c.find_by_exe("chrome.exe").is_some());
        // ...and one we only know by name sits on the roster shelf.
        assert!(matches!(c.locate("slack.exe"), Some(Shelf::Roster(_))));
        let known = c.known_app("slack.exe").expect("slack is in the roster");
        assert_eq!(known.name, "Slack");
        assert!(
            c.find_by_exe("slack.exe").is_none(),
            "a roster entry has no rows, so it must not resolve as a profile"
        );
        assert_eq!(c.locate("nobody-has-heard-of-this.exe"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_user_profile_wins_the_exe_over_the_roster() {
        // The roster is a list of names, not a claim on them: the moment the user writes a
        // Slack file, slack.exe has to stop resolving as "known, empty" and start resolving
        // as the app they just described. Profiles are indexed first, so they do.
        let c = catalog_with(r#"[{
            "name": "Slack",
            "category": "Communication",
            "exe": ["slack.exe"],
            "collections": [{"name": "Messaging", "shortcuts": [
                {"command": "Go to next unread", "keys": "Shift+Alt+K"}
            ]}]
        }]"#);
        assert!(matches!(c.locate("slack.exe"), Some(Shelf::Profile(_))), "the user's profile owns the name");
        assert!(c.known_app("slack.exe").is_none(), "no longer a roster-only app");
        assert_eq!(
            crate::detect::resolve(&c, Some("slack.exe")),
            crate::detect::Context::Known("Slack".into())
        );
    }

    #[test]
    fn names_are_the_command_plus_everything_else_it_is_called() {
        let s = Shortcut {
            command: "Developer tools".into(),
            keys: "Ctrl+Shift+I".into(),
            aliases: vec!["inspect element".into(), "devtools".into()].into(),
            removed: false,
        };
        assert_eq!(s.names(), vec!["Developer tools", "inspect element", "devtools"]);
        // The order matters: the name drawn in the row has to be the one that scored first.
        let bare = Shortcut {
            command: "Copy".into(),
            keys: "Ctrl+C".into(),
            aliases: Vec::new().into(),
            removed: false,
        };
        assert_eq!(bare.names(), vec!["Copy"]);
    }

    #[test]
    fn aliases_are_extra_names_for_the_same_command() {
        let doc: Dataset = serde_json::from_str(BUILTIN).unwrap();
        let with_aliases: Vec<&Shortcut> = doc
            .apps
            .iter()
            .flat_map(|a| a.all_shortcuts())
            .filter(|s| !s.aliases.is_empty())
            .collect();
        assert!(
            !with_aliases.is_empty(),
            "the alias field is dead: nothing in the dataset uses it"
        );
        for s in with_aliases {
            for alias in &s.aliases {
                assert!(!alias.trim().is_empty(), "'{}' has a blank alias", s.command);
                assert_ne!(alias.as_str(), s.command.as_ref(), "'{}' lists itself as an alias", s.command);
            }
        }
    }

    #[test]
    fn learning_master_moves_out_of_learnt() {
        let mut l = Learning { learnt: vec!["Copy".into()], mastered: vec![] };
        l.master("Copy");
        assert!(l.is_mastered("Copy"));
        assert!(l.learnt.is_empty());
        l.master("Copy");
        assert_eq!(l.mastered.len(), 1, "mastering twice must not duplicate");
    }

    #[test]
    fn learnt_stops_counting_as_new_and_mastered_stops_counting_as_learnt() {
        let mut l = Learning::default();
        assert!(l.is_new("Copy"));
        l.learn("Copy");
        assert!(!l.is_new("Copy"));
        assert!(l.learnt.contains(&"Copy".to_string()));
        l.learn("Copy");
        assert_eq!(l.learnt.len(), 1, "firing twice must not duplicate");
        l.master("Copy");
        assert!(!l.is_new("Copy"), "a mastered shortcut is not new again");
        l.learn("Copy");
        assert!(l.learnt.is_empty(), "mastered must not fall back to learnt");
    }

    #[test]
    fn learnt_progress_survives_a_reload() {
        // The whole point of the store: a restart must not lose what the user has fired.
        let dir = std::env::temp_dir().join(format!("ss-learn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut catalog = Catalog::load(&dir).unwrap();
        let app = catalog.apps[0].name.clone();
        let collection = catalog.apps[0].collections[0].name.clone();
        let command = catalog.apps[0].collections[0].shortcuts[0].command.clone();
        assert!(catalog.learning(&app, &collection).is_new(&command));

        catalog.record_learnt(&app, &collection, &command);
        drop(catalog);

        let reloaded = Catalog::load(&dir).unwrap();
        assert!(
            reloaded.learning(&app, &collection).is_mastered(&command)
                || reloaded
                    .learning(&app, &collection)
                    .learnt
                    .iter()
                    .any(|c| c.as_str() == command.as_ref()),
            "progress written by record_learnt did not come back"
        );
        assert!(
            dir.join("learning").join(format!("{}_{}.json", sanitize_filename(&app), sanitize_filename(&collection)))
                .exists(),
            "the progress file is not where load_all reads it from"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_defaults_are_sane() {
        let s = Settings::default();
        assert_eq!(s.trigger, "ctrl");
        assert!(s.hold_ms > 300 && s.hold_ms < 2000, "hold_ms {} is not usable", s.hold_ms);
    }

    #[test]
    fn max_rows_clamps_to_a_safe_range() {
        for (raw, want) in [(0, 3), (2, 3), (3, 3), (10, 10), (25, 25), (26, 25), (1000, 25)] {
            let s = Settings { max_rows: raw, ..Settings::default() };
            assert_eq!(s.max_rows(), want, "max_rows={raw}");
        }
        assert_eq!(Settings::default().max_rows(), 8);
    }

    #[test]
    fn settings_round_trip_with_missing_fields() {
        // An older settings file must still load: every field is #[serde(default)]. The four
        // spellings the first build accepted are ordinary keys now, so they read unchanged.
        let s: Settings = serde_json::from_str(r#"{"trigger":"alt"}"#).unwrap();
        assert_eq!(s.trigger, "alt");
        assert_eq!(s.triggers().hold_keys(), vec![0x12]);
        assert_eq!(s.hold_ms, 1500);
    }

    /// A data dir holding the built-in dataset plus one user file (F04: edit or add a shortcut).
    fn catalog_with(user_json: &str) -> Catalog {
        static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = tempdir(&format!("user-{n}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("apps")).unwrap();
        std::fs::write(dir.join("apps").join("override.json"), user_json).unwrap();
        Catalog::load(&dir).expect("a catalog with a user file")
    }

    fn tempdir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ss-data-{}-{}", std::process::id(), tag))
    }

    /// The keys a given command ends up with after the merge, or None if it is not listed.
    fn keys_of(catalog: &Catalog, app: &str, command: &str) -> Option<String> {
        catalog
            .app(app)?
            .all_shortcuts()
            .filter(|s| !s.removed)
            .find(|s| s.command.as_ref() == command)
            .map(|s| s.keys.to_string())
    }

    #[test]
    fn a_user_entry_overrides_the_builtin_chord_of_the_same_command() {
        let c = catalog_with(r#"[{
            "name": "Visual Studio Code",
            "category": "Development & Coding",
            "exe": ["code.exe"],
            "collections": [{"name": "Everyday", "shortcuts": [
                {"command": "New file", "keys": "Ctrl+Alt+N"}
            ]}]
        }]"#);
        assert_eq!(keys_of(&c, "Visual Studio Code", "New file").as_deref(), Some("Ctrl+Alt+N"));
        // Untouched neighbours survive the merge.
        assert_eq!(keys_of(&c, "Visual Studio Code", "Save").as_deref(), Some("Ctrl+S"));
    }

    #[test]
    fn a_mistyped_override_is_dropped_without_deleting_the_shortcut_it_replaced() {
        // The file mixes one bad chord with one good one. Losing the whole app, or losing the
        // working "Save" because its replacement could not be parsed, are both unacceptable
        // answers for a hand-edited file.
        let c = catalog_with(r#"[{
            "name": "Visual Studio Code",
            "category": "Development & Coding",
            "exe": ["code.exe"],
            "collections": [{"name": "Everyday", "shortcuts": [
                {"command": "Save", "keys": "Ctrl+Banan"},
                {"command": "Go to line", "keys": "Ctrl+G"}
            ]}]
        }]"#);
        assert_eq!(keys_of(&c, "Visual Studio Code", "Save").as_deref(), Some("Ctrl+S"));
        assert_eq!(keys_of(&c, "Visual Studio Code", "Go to line").as_deref(), Some("Ctrl+G"));
    }

    #[test]
    fn a_tombstone_removes_a_builtin_shortcut_from_every_list() {
        let dir = tempdir("tombstone");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("apps")).unwrap();
        std::fs::write(
            dir.join("apps").join("cut.json"),
            r#"[{
                "name": "Visual Studio Code",
                "category": "Development & Coding",
                "exe": ["code.exe"],
                "collections": [{"name": "Everyday", "shortcuts": [
                    {"command": "Open file", "removed": true}
                ]}]
            }]"#,
        )
        .unwrap();
        let c = Catalog::load(&dir).unwrap();
        assert_eq!(keys_of(&c, "Visual Studio Code", "Open file"), None, "still listed after removal");
        let app = c.app("Visual Studio Code").unwrap();
        assert!(
            crate::detect::visible_rows(app)
                .into_iter()
                .all(|(ci, si)| app.collections[ci].shortcuts[si].command.as_ref() != "Open file"),
            "the overlay would still show a removed shortcut"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_repeated_command_in_one_file_wins_once_not_twice() {
        // F04's other edge: the same command name twice in the same edit.
        let c = catalog_with(r#"[{
            "name": "Visual Studio Code",
            "category": "Development & Coding",
            "exe": ["code.exe"],
            "collections": [{"name": "Everyday", "shortcuts": [
                {"command": "Zoom in", "keys": "Ctrl+Shift+Equals"},
                {"command": "Zoom in", "keys": "Ctrl+Equals"}
            ]}]
        }]"#);
        let app = c.app("Visual Studio Code").unwrap();
        let hits: Vec<&str> = app
            .all_shortcuts()
            .filter(|s| !s.removed && s.command.as_ref() == "Zoom in")
            .map(|s| s.keys.as_ref())
            .collect();
        assert_eq!(hits, vec!["Ctrl+Equals"], "the last write should win, and only once");
    }

    #[test]
    fn a_user_file_can_add_an_app_the_build_never_shipped() {
        let c = catalog_with(r#"[{
            "name": "Krita",
            "category": "Graphics & Design",
            "exe": ["krita.exe"],
            "collections": [{"name": "Layers", "shortcuts": [
                {"command": "Duplicate layer", "keys": "Shift+Ctrl+D"}
            ]}]
        }]"#);
        assert_eq!(
            crate::detect::resolve(&c, Some("krita.exe")),
            crate::detect::Context::Known("Krita".into())
        );
        assert_eq!(keys_of(&c, "Krita", "Duplicate layer").as_deref(), Some("Shift+Ctrl+D"));
        // And the built-in dataset is still there behind it.
        assert!(c.app("Visual Studio Code").is_some());
    }

    #[test]
    fn damaged_files_degrade_the_load_instead_of_killing_the_app() {
        // Every one of these is a file the user or a crash can produce. The answer to each is
        // "lose that file, start anyway" - a resident utility that vanishes because of one
        // lost comma is a worse failure than an ignored override.
        let dir = tempdir("damaged");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("apps")).unwrap();
        std::fs::create_dir_all(dir.join("learning")).unwrap();
        std::fs::write(dir.join("apps").join("half-written.json"), b"").unwrap();
        std::fs::write(dir.join("apps").join("truncated.json"), r#"[{"name": "Krita", "categor"#)
            .unwrap();
        std::fs::write(
            dir.join("apps").join("good.json"),
            r#"[{
                "name": "Krita",
                "category": "Graphics & Design",
                "exe": ["krita.exe"],
                "collections": [{"name": "Layers", "shortcuts": [
                    {"command": "Duplicate layer", "keys": "Shift+Ctrl+D"}
                ]}]
            }]"#,
        )
        .unwrap();
        std::fs::write(dir.join("settings.json"), r#"{"hold_ms": "soon"}"#).unwrap();
        std::fs::write(dir.join("learning").join("broken_Chrome.json"), "not json at all").unwrap();

        let c = Catalog::load(&dir).expect("the app has to start anyway");
        assert_eq!(c.settings.hold_ms, 1500, "an unreadable settings file falls back to defaults");
        assert!(c.app("Visual Studio Code").is_some(), "the built-ins survive");
        assert!(c.app("Krita").is_some(), "the file that was still valid got merged");
        assert!(c.learning("broken", "Chrome").learnt.is_empty(), "the damaged progress file is skipped");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn oversized_external_config_files_fall_back_instead_of_loading() {
        let dir = tempdir("oversized");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("apps")).unwrap();
        std::fs::create_dir_all(dir.join("learning")).unwrap();

        let mut settings = br#"{"trigger":"alt","hold_ms":250,"max_rows":12}"#.to_vec();
        settings.resize(MAX_CONFIG_BYTES as usize + 1, b' ');
        std::fs::write(dir.join("settings.json"), settings).unwrap();

        let mut user_apps = br#"[{
            "name": "Krita",
            "category": "Graphics & Design",
            "exe": ["krita.exe"],
            "collections": [{"name": "Layers", "shortcuts": [
                {"command": "Duplicate layer", "keys": "Shift+Ctrl+D"}
            ]}]
        }]"#
        .to_vec();
        user_apps.resize(MAX_CONFIG_BYTES as usize + 1, b' ');
        std::fs::write(dir.join("apps").join("huge.json"), user_apps).unwrap();

        let mut progress = br#"{"learnt":["Copy"],"mastered":[]}"#.to_vec();
        progress.resize(MAX_CONFIG_BYTES as usize + 1, b' ');
        std::fs::write(dir.join("learning").join("App_Collection.json"), progress).unwrap();

        let c = Catalog::load(&dir).expect("oversized files are skipped, not fatal");
        assert_eq!(c.settings.trigger, "ctrl");
        assert_eq!(c.settings.hold_ms, HOLD_MS_DEFAULT);
        assert_eq!(c.settings.max_rows, MAX_ROWS_DEFAULT);
        assert!(c.app("Krita").is_none());
        assert!(c.learning("App", "Collection").learnt.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn malformed_settings_fall_back_to_defaults() {
        let dir = tempdir("malformed-settings");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), r#"{"trigger":"alt","hold_ms":"#).unwrap();

        let c = Catalog::load(&dir).expect("malformed settings must not stop startup");
        assert_eq!(c.settings.trigger, "ctrl");
        assert_eq!(c.settings.hold_ms, HOLD_MS_DEFAULT);
        assert_eq!(c.settings.max_rows, MAX_ROWS_DEFAULT);
        assert_eq!(c.settings.fade, FADE_DEFAULT);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_numeric_settings_are_clamped_safely() {
        let dir = tempdir("numeric-settings");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(
            dir.join("settings.json"),
            r#"{"trigger":"alt","hold_ms":-5,"max_rows":-1,"fade":-0.5}"#,
        )
        .unwrap();
        let c = Catalog::load(&dir).unwrap();
        assert_eq!(c.settings.trigger, "alt");
        assert_eq!(c.settings.hold_ms, HOLD_MS_DEFAULT);
        assert_eq!(c.settings.max_rows, MAX_ROWS_DEFAULT);
        assert_eq!(c.settings.fade, FADE_DEFAULT);

        std::fs::write(
            dir.join("settings.json"),
            r#"{"hold_ms":999999999,"max_rows":99999,"fade":99.0}"#,
        )
        .unwrap();
        let c = Catalog::load(&dir).unwrap();
        assert_eq!(c.settings.hold_ms, HOLD_MS_MAX);
        assert_eq!(c.settings.max_rows, MAX_ROWS_MAX);
        assert_eq!(c.settings.fade, FADE_MAX);

        let mut direct = Settings {
            hold_ms: 0,
            max_rows: 0,
            fade: f32::NAN,
            ..Settings::default()
        };
        direct.sanitize();
        assert_eq!(direct.hold_ms, HOLD_MS_MIN);
        assert_eq!(direct.max_rows, MAX_ROWS_MIN);
        assert_eq!(direct.fade, FADE_DEFAULT);

        direct.fade = f32::INFINITY;
        direct.sanitize();
        assert_eq!(direct.fade, FADE_DEFAULT);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_save_is_atomic_and_round_trips() {
        let dir = tempdir("settings-save");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut s = Settings {
            trigger: "f13".into(),
            hold_ms: 250,
            fade: 0.5,
            max_rows: 12,
            ..Settings::default()
        };
        Settings::save(&dir, &s).unwrap();
        let tmp = dir.join("settings.json.tmp");
        assert!(!tmp.exists(), "the temp file must be renamed into place");
        let loaded = Settings::load(&dir, &Settings::default());
        assert_eq!(loaded.trigger, "f13");
        assert_eq!(loaded.hold_ms, 250);
        assert_eq!(loaded.fade, 0.5);
        assert_eq!(loaded.max_rows, 12);

        std::fs::write(&tmp, b"stale partial write").unwrap();
        s.hold_ms = 300;
        Settings::save(&dir, &s).unwrap();
        assert!(!tmp.exists());
        let loaded = Settings::load(&dir, &Settings::default());
        assert_eq!(loaded.hold_ms, 300);
        let raw = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(raw.contains("\"hold_ms\": 300"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
