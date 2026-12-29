use crate::{
    catalog::{self, SETTINGS, Setting, same},
    crosshair::{Crosshair, Outline, STYLES, Shape},
    keys,
    steam::{self, Account, Config, Origin, Steam},
    store::{self, Backup, Difference, Prefs},
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Key, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, TextEdit, Ui, Vec2, pos2, vec2,
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const BG: Color32 = Color32::from_rgb(17, 20, 26);
const SIDE: Color32 = Color32::from_rgb(22, 26, 34);
const CARD: Color32 = Color32::from_rgb(29, 34, 44);
const LINE: Color32 = Color32::from_rgb(46, 53, 67);
const TEXT: Color32 = Color32::from_rgb(222, 227, 235);
const DIM: Color32 = Color32::from_rgb(146, 156, 173);
const GOOD: Color32 = Color32::from_rgb(120, 200, 130);
const BAD: Color32 = Color32::from_rgb(240, 120, 110);
const ACCENT: Color32 = Color32::from_rgb(240, 178, 61);

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Overview,
    Sync,
    Settings,
    Binds,
    Files,
}

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    Useful,
    Changed,
    All,
}

/// A config file on screen. Line endings are plain `\n` while it is here.
struct OpenFile {
    path: PathBuf,
    origin: Origin,
    text: String,
    saved: String,
    /// The file exactly as it is on disk, if it can be edited.
    disk: Option<String>,
}

impl OpenFile {
    fn open(path: &Path, origin: Origin) -> OpenFile {
        let disk = store::read_exact(path).filter(|text| origin == Origin::Player && text.len() < 256 << 10);
        let text = match &disk {
            Some(text) => text.replace("\r\n", "\n"),
            None => steam::read_text(path).unwrap_or_else(|e| format!("Can't read this file: {e}")),
        };
        OpenFile { path: path.to_path_buf(), origin, saved: text.clone(), text, disk }
    }

    fn changed(&self) -> bool {
        self.text != self.saved
    }

    fn to_disk(&self) -> String {
        let windows = self.disk.as_ref().is_some_and(|text| text.contains("\r\n"));
        if windows { self.text.replace('\n', "\r\n") } else { self.text.clone() }
    }
}

#[derive(Default)]
struct NewBind {
    key: Option<String>,
    command: String,
    /// Waiting for a key press.
    listening: bool,
}

pub struct App {
    folder: String,
    steam: Option<Steam>,
    account: usize,
    config: Config,
    tab: Tab,
    filter: Filter,
    search: String,
    file: Option<OpenFile>,
    /// Unsaved binds for the account on screen, by key. `None` clears the key.
    binds: BTreeMap<String, Option<String>>,
    custom_only: bool,
    /// The bind being added.
    new_bind: Option<NewBind>,
    backdrop: usize,
    data: PathBuf,
    prefs: Prefs,
    /// Unsaved changes to the account on screen.
    edits: BTreeMap<String, String>,
    /// How each other account differs from the main one.
    status: BTreeMap<u32, Vec<Difference>>,
    backups: Vec<Backup>,
    /// The last result, and whether it was a success.
    message: Option<(bool, String)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, root: Option<PathBuf>) -> App {
        style(&cc.egui_ctx);
        let root = root.or_else(steam::default_root);
        let data = store::data_dir();
        let mut app = App {
            folder: root.as_ref().map(|r| r.display().to_string()).unwrap_or_default(),
            steam: None,
            account: 0,
            config: Config::default(),
            tab: Tab::Overview,
            filter: Filter::Useful,
            search: String::new(),
            file: None,
            binds: BTreeMap::new(),
            custom_only: false,
            new_bind: None,
            backdrop: 0,
            prefs: Prefs::load(&data),
            data,
            edits: BTreeMap::new(),
            status: BTreeMap::new(),
            backups: Vec::new(),
            message: None,
        };
        if let Some(root) = root {
            app.open(&root);
        }
        app
    }

    fn open(&mut self, root: &Path) {
        let current = self.current_id();
        let mut steam = Steam::open(root);
        // Main account first, then a fixed order, so saving never moves accounts around.
        let main = self.prefs.main;
        steam.accounts.sort_by_key(|a| (Some(a.id) != main, main.is_some().then(|| a.name.to_lowercase())));
        self.account = steam.accounts.iter().position(|a| Some(a.id) == current).unwrap_or(0);
        self.steam = Some(steam);
        self.load();
    }

    fn current_id(&self) -> Option<u32> {
        Some(self.steam.as_ref()?.accounts.get(self.account)?.id)
    }

    fn load(&mut self) {
        self.config = self
            .steam
            .as_ref()
            .and_then(|steam| Some(steam.load(steam.accounts.get(self.account)?)))
            .unwrap_or_default();
        if let Some(file) = self.file.take_if(|file| !file.changed()) {
            let still = self.config.files.iter().find(|f| f.path == file.path);
            self.file = still.map(|f| OpenFile::open(&f.path, f.origin));
        }
        self.compare();
    }

    fn unsaved(&self) -> usize {
        let file = self.file.as_ref().is_some_and(OpenFile::changed);
        self.edits.len() + self.binds.len() + file as usize
    }

    fn discard(&mut self) {
        self.edits.clear();
        self.binds.clear();
        if let Some(file) = &mut self.file {
            file.text = file.saved.clone();
        }
        self.message = None;
        self.reload();
    }

    fn compare(&mut self) {
        self.status.clear();
        self.backups = store::backups(&self.data);
        let (Some(steam), Some(main)) = (&self.steam, self.main()) else { return };
        let config = steam.load(main);
        let launch = self.prefs.launch_options;
        self.status = steam
            .accounts
            .iter()
            .filter(|a| a.id != main.id)
            .map(|a| (a.id, store::differences(&config, &steam.load(a), launch)))
            .collect();
    }

    fn main(&self) -> Option<&Account> {
        self.steam.as_ref()?.accounts.iter().find(|a| Some(a.id) == self.prefs.main)
    }

    fn save_prefs(&mut self) {
        if let Err(error) = self.prefs.save(&self.data) {
            self.message = Some((false, error));
        }
        self.compare();
    }

    /// Saves the edits on screen. Returns whether it is fine to carry on.
    fn save(&mut self) -> bool {
        if self.unsaved() == 0 {
            return true;
        }
        let Some(steam) = &self.steam else { return false };
        let Some(account) = steam.accounts.get(self.account) else { return false };
        // Text first, because a bind can then change the same script.
        let mut result = match &self.file {
            Some(file) if file.changed() => {
                let before = file.disk.as_deref().unwrap_or_default();
                store::save_script(steam, &self.data, account, &file.path, before, file.to_disk())
            }
            _ => Ok(false),
        };
        if result.is_ok() {
            if let Some(file) = self.file.as_mut().filter(|file| file.changed()) {
                file.disk = file.disk.as_ref().map(|_| file.to_disk());
                file.saved = file.text.clone();
            }
            if !self.edits.is_empty() || !self.binds.is_empty() {
                result = store::save_edits(steam, &self.data, account, &self.config, &self.edits, &self.binds);
            }
        }
        let done = result.is_ok();
        self.message = Some(match result {
            Ok(_) => (true, format!("Saved to {}.", account.name)),
            Err(error) => (false, error),
        });
        if done {
            self.edits.clear();
            self.binds.clear();
            self.reload();
        }
        done
    }

    fn sync(&mut self) {
        let (Some(steam), Some(main)) = (&self.steam, self.main()) else { return };
        let (mut changed, mut same, mut errors) = (Vec::new(), 0, Vec::new());
        // An open Steam only blocks launch options, so copy everything else and say so.
        let steam_open = self.prefs.launch_options && store::running("steam.exe");
        let launch_options = self.prefs.launch_options && !steam_open;
        let mut launch_waiting = false;
        for to in steam.accounts.iter().filter(|a| a.id != main.id && !self.prefs.skip.contains(&a.id)) {
            launch_waiting |= steam_open && steam.launch_options(main.id) != steam.launch_options(to.id);
            match store::sync(steam, &self.data, main, to, launch_options) {
                Ok(true) => changed.push(to.name.clone()),
                Ok(false) => same += 1,
                Err(error) => errors.push((to.name.clone(), error)),
            }
        }
        let mut text = match (changed.len(), same) {
            (0, 0) => String::new(),
            (0, _) if launch_waiting => "Everything else already matches.".to_owned(),
            (0, _) => "Every account already matches.".to_owned(),
            _ => format!("Copied {} to {}.", main.name, changed.join(", ")),
        };
        // The same problem usually stops every account, so say it once.
        if let Some((name, first)) = errors.first() {
            if errors.iter().all(|(_, e)| e == first) && errors.len() > 1 {
                text += &format!(" {first}");
            } else {
                text += &format!(" {name}: {first}");
            }
        }
        if launch_waiting && errors.is_empty() {
            text += " Launch options weren't copied because Steam is open. Exit Steam and sync again.";
        }
        self.message = Some((errors.is_empty(), text.trim().to_owned()));
        if errors.is_empty() && !self.prefs.ready {
            self.prefs.ready = true;
            self.save_prefs();
        }
        self.reload();
    }

    /// The value on screen: an unsaved edit, or what the file has.
    fn value(&self, name: &str) -> Option<&str> {
        self.edits.get(name).or_else(|| self.config.settings.get(name)).map(String::as_str)
    }

    fn set(&mut self, name: &str, value: String) {
        if self.config.settings.get(name).is_some_and(|saved| same(saved, &value)) {
            self.edits.remove(name);
        } else {
            self.edits.insert(name.to_owned(), value);
        }
        self.message = None;
    }

    fn effective(&self) -> BTreeMap<String, String> {
        let mut settings = self.config.settings.clone();
        settings.extend(self.edits.clone());
        settings
    }

    fn reload(&mut self) {
        if let Some(root) = self.steam.as_ref().map(|s| s.root.clone()) {
            self.open(&root);
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.label(RichText::new("ConfigCenter").size(19.0).strong().color(ACCENT));
        ui.label(RichText::new("CS2 config manager").color(DIM));
        ui.add_space(14.0);
        for (tab, name) in [
            (Tab::Overview, "Overview"),
            (Tab::Sync, "Sync accounts"),
            (Tab::Settings, "Settings"),
            (Tab::Binds, "Binds"),
            (Tab::Files, "Config files"),
        ] {
            if wide_button(ui, self.tab == tab, name, None).clicked() {
                self.tab = tab;
                self.search.clear();
            }
        }
        ui.add_space(16.0);
        ui.label(RichText::new("STEAM ACCOUNTS").size(11.0).color(DIM));
        let mut chosen = None;
        let height = (ui.available_height() - 110.0).max(60.0);
        ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            for (i, account) in self.steam.iter().flat_map(|s| &s.accounts).enumerate() {
                let sub = if Some(account.id) == self.prefs.main {
                    "Main account".to_owned()
                } else {
                    match self.status.get(&account.id) {
                        None => format!("ID {}", account.id),
                        Some(_) if self.prefs.skip.contains(&account.id) => "Not synced".into(),
                        Some(differences) if differences.is_empty() => "Matches main".into(),
                        Some(differences) => format!("{} differences", differences.len()),
                    }
                };
                if wide_button(ui, i == self.account, &account.name, Some(&sub)).clicked() {
                    chosen = Some(i);
                }
            }
        });
        if let Some(i) = chosen.filter(|i| *i != self.account) {
            if self.unsaved() == 0 {
                self.account = i;
                self.load();
            } else {
                self.message = Some((false, "Save or discard your changes before switching account.".into()));
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.label(RichText::new(concat!("Version ", env!("CARGO_PKG_VERSION"))).size(11.0).color(DIM));
            if ui.button("Refresh (F5)").clicked() || (!self.listening() && ui.input(|i| i.key_pressed(Key::F5))) {
                self.message = None;
                self.reload();
            }
            let button = egui::Button::new(RichText::new("Sync").size(16.0).strong().color(BG)).fill(ACCENT);
            let hint = "Copies the main account's config to your other accounts";
            let size = [ui.available_width(), 36.0];
            if self.current_id().is_some() && ui.add_sized(size, button).on_hover_text(hint).clicked() {
                self.sync_clicked();
            }
        });
    }

    /// Acts at once after the first sync. Before that it shows what will happen.
    fn sync_clicked(&mut self) {
        if !self.prefs.ready || self.main().is_none() {
            self.tab = Tab::Sync;
        } else if self.unsaved() == 0 || self.save() {
            self.sync();
        }
    }

    fn sync_page(&mut self, ui: &mut Ui) {
        let Some(steam) = self.steam.clone() else { return };
        card(ui, |ui| {
            ui.label(RichText::new("Main account").size(16.0).strong());
            ui.label(RichText::new("Its config is copied to the others.").color(DIM));
            ui.add_space(4.0);
            for account in &steam.accounts {
                if ui.radio(self.prefs.main == Some(account.id), &account.name).clicked() {
                    self.prefs.main = Some(account.id);
                    self.prefs.skip.remove(&account.id);
                    self.prefs.ready = false;
                    self.save_prefs();
                }
            }
        });
        let Some(main) = self.main().cloned() else { return };
        card(ui, |ui| {
            ui.label(RichText::new("Copy to").size(16.0).strong());
            ui.add_space(4.0);
            let mut chosen = 0;
            for account in steam.accounts.iter().filter(|a| a.id != main.id) {
                let differences = self.status.get(&account.id).cloned().unwrap_or_default();
                let mut on = !self.prefs.skip.contains(&account.id);
                chosen += on as usize;
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut on, &account.name).changed() {
                        if on {
                            self.prefs.skip.remove(&account.id);
                        } else {
                            self.prefs.skip.insert(account.id);
                        }
                        self.save_prefs();
                    }
                    let (text, color) = if differences.is_empty() {
                        ("Matches".to_owned(), GOOD)
                    } else {
                        (format!("{} differences", differences.len()), ACCENT)
                    };
                    ui.label(RichText::new(text).size(12.0).color(color));
                });
                if !differences.is_empty() {
                    egui::CollapsingHeader::new(RichText::new("What will change").size(12.0).color(DIM))
                        .id_salt(account.id)
                        .show(ui, |ui| {
                            for difference in &differences {
                                difference_row(ui, difference);
                            }
                        });
                }
            }
            if steam.accounts.len() < 2 {
                ui.label(RichText::new("No other account on this PC has CS2 settings yet.").color(DIM));
            }
            ui.add_space(4.0);
            if ui.checkbox(&mut self.prefs.launch_options, "Also copy launch options").changed() {
                self.save_prefs();
            }
            ui.label(
                RichText::new("Launch options can only change while Steam is closed.").size(12.0).color(DIM),
            );
            ui.add_space(8.0);
            let text = format!("Sync to {chosen} account{}", if chosen == 1 { "" } else { "s" });
            let button = egui::Button::new(RichText::new(text).size(15.0).strong().color(BG)).fill(ACCENT);
            if ui.add_enabled(chosen > 0, button).clicked() && (self.unsaved() == 0 || self.save()) {
                self.sync();
            }
            let note = "Close CS2 first. Each account is backed up before it changes, and keeps its own name. \
                autoexec.cfg is already shared by every account.";
            ui.label(RichText::new(note).size(12.0).color(DIM));
        });
        card(ui, |ui| {
            ui.label(RichText::new("Backups").size(16.0).strong());
            if self.backups.is_empty() {
                ui.label(RichText::new("None yet.").color(DIM));
            }
            let mut wanted = None;
            for backup in self.backups.iter().take(20) {
                ui.horizontal(|ui| {
                    ui.label(&backup.account);
                    let text = format!("{}, {}", backup.why, ago(backup.time));
                    ui.label(RichText::new(text).size(12.0).color(DIM));
                    right(ui, |ui| {
                        if ui.small_button("Restore").clicked() {
                            wanted = Some(backup.clone());
                        }
                    });
                });
            }
            if let Some(backup) = wanted.filter(|_| self.edits.is_empty()) {
                self.message = Some(match store::restore(&steam, &self.data, &backup) {
                    Ok(()) => (true, format!("Restored {}.", backup.account)),
                    Err(error) => (false, error),
                });
                self.reload();
            }
        });
    }

    /// Unsaved changes and the last result, along the bottom.
    fn footer(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if self.unsaved() > 0 {
                let count = self.unsaved();
                ui.label(format!("{count} unsaved change{}", if count == 1 { "" } else { "s" }));
                if ui.button("Save").clicked() {
                    self.save();
                }
                let is_main = self.current_id().is_some() && self.current_id() == self.prefs.main;
                if is_main && self.prefs.ready && ui.button("Save and sync").clicked() && self.save() {
                    self.sync();
                }
                if ui.button("Discard").clicked() {
                    self.discard();
                }
            }
            if let Some((good, text)) = &self.message {
                let color = if *good { GOOD } else { BAD };
                ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
            }
        });
    }

    fn crosshair_editor(&mut self, ui: &mut Ui, crosshair: &Crosshair) {
        if crosshair.old_format {
            let text = "To edit this crosshair, start CS2 once on this account so it saves in the new format.";
            ui.label(RichText::new(text).color(DIM));
            return;
        }
        let mut changes: Vec<(&str, String)> = Vec::new();
        egui::Grid::new("crosshair").num_columns(4).spacing([14.0, 8.0]).show(ui, |ui| {
            ui.label("Style");
            egui::ComboBox::from_id_salt("style").width(200.0).selected_text(crosshair.style_name()).show_ui(
                ui,
                |ui| {
                    for (style, name) in STYLES {
                        if ui.selectable_label(crosshair.style == style, name).clicked() {
                            changes.push(("cl_crosshairstyle", style.to_string()));
                        }
                    }
                },
            );
            ui.label("Outline");
            let outlines = [(Outline::None, "None", "0"), (Outline::Half, "Half", "2"), (Outline::Full, "Full", "1")];
            ui.horizontal(|ui| {
                for (outline, name, value) in outlines {
                    if ui.selectable_label(crosshair.outline == outline, name).clicked() {
                        changes.push(("cl_crosshair_drawoutline", value.into()));
                    }
                }
            });
            ui.end_row();

            let mut slider = |ui: &mut Ui, label: &str, name: &'static str, value: f32, low: i32, high: i32| {
                ui.label(label);
                let mut value = value as i32;
                let slider = egui::Slider::new(&mut value, low..=high)
                    .clamping(egui::SliderClamping::Edits)
                    .smart_aim(false);
                if ui.add(slider).changed() {
                    changes.push((name, value.to_string()));
                }
            };
            slider(ui, "Length", "cl_crosshair_length", crosshair.length, 0, 64);
            slider(ui, "Gap", "cl_crosshair_gap", crosshair.gap, -10, 64);
            ui.end_row();
            slider(ui, "Thickness", "cl_crosshair_thickness", crosshair.thickness, 0, 32);
            slider(ui, "Opacity", "cl_crosshaircolor_a", crosshair.color[3] as f32, 0, 255);
            ui.end_row();

            let mut color = |ui: &mut Ui, label: &str, names: [&'static str; 3], value: [u8; 4]| {
                ui.label(label);
                let old = [value[0], value[1], value[2]];
                let mut new = old;
                ui.color_edit_button_srgb(&mut new);
                for i in 0..3 {
                    if new[i] != old[i] {
                        changes.push((names[i], new[i].to_string()));
                    }
                }
            };
            let names = ["cl_crosshaircolor_r", "cl_crosshaircolor_g", "cl_crosshaircolor_b"];
            color(ui, "Colour", names, crosshair.color);
            let names = ["cl_crosshairoutline_r", "cl_crosshairoutline_g", "cl_crosshairoutline_b"];
            color(ui, "Outline colour", names, crosshair.outline_color);
            ui.end_row();

            for (label, name, value) in
                [("Centre dot", "cl_crosshairdot", crosshair.dot), ("T shape", "cl_crosshair_t", crosshair.t_style)]
            {
                ui.label(label);
                let mut value = value;
                if ui.checkbox(&mut value, "").changed() {
                    changes.push((name, (value as u8).to_string()));
                }
            }
            ui.end_row();
        });
        for (name, value) in changes {
            self.set(name, value);
        }
    }

    fn no_accounts(&mut self, ui: &mut Ui) {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.heading("No CS2 configs found");
            ui.add_space(6.0);
            ui.label("Enter the folder Steam is installed in. It contains a folder called userdata.");
            ui.add_space(10.0);
            let edit = TextEdit::singleline(&mut self.folder)
                .hint_text(r"C:\Program Files (x86)\Steam")
                .desired_width(420.0);
            let entered = ui.add(edit).lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.add_space(6.0);
            if ui.button("Open folder").clicked() || entered {
                let root = PathBuf::from(self.folder.trim().trim_matches('"'));
                self.open(&root);
            }
        });
    }

    fn overview(&mut self, ui: &mut Ui) {
        let settings = self.effective();
        let crosshair = Crosshair::read(&settings);
        let has_crosshair = settings.keys().any(|k| k.starts_with("cl_crosshair"));
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Crosshair").size(16.0).strong());
                ui.label(RichText::new(crosshair.style_name()).color(ACCENT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(has_crosshair, egui::Button::new("Copy as console commands"))
                        .clicked()
                    {
                        ui.ctx().copy_text(Crosshair::commands(&settings));
                    }
                    if ui.button("Change background").clicked() {
                        self.backdrop = (self.backdrop + 1) % BACKDROPS.len();
                    }
                });
            });
            ui.add_space(6.0);
            preview(ui, &crosshair, BACKDROPS[self.backdrop]);
            ui.add_space(4.0);
            let mut notes = Vec::new();
            if !has_crosshair {
                notes.push("This account has no saved crosshair, so the game's default is shown.");
            }
            if crosshair.old_format {
                notes.push("Saved before the September 2026 crosshair update, so sizes are estimated for 1080p.");
            } else if crosshair.approximate() {
                notes.push("This style's exact shape isn't documented, so the drawing is approximate.");
            }
            if crosshair.moves() {
                notes.push("Drawn standing still. In game it opens as you move and shoot.");
            }
            if self.config.autoexec.keys().any(|name| name.starts_with("cl_crosshair")) {
                notes.push("autoexec.cfg also sets crosshair values, and replaces these when it runs.");
            }
            for note in notes {
                ui.label(RichText::new(note).size(12.0).color(DIM));
            }
            ui.add_space(4.0);
            self.crosshair_editor(ui, &crosshair);
        });

        card(ui, |ui| {
            ui.label(RichText::new("At a glance").size(16.0).strong());
            ui.add_space(4.0);
            let get = |name: &str| settings.get(name).map(String::as_str);
            let show = |name: &str| {
                let setting = SETTINGS.iter().find(|s| s.name == name);
                match (get(name), setting) {
                    (Some(value), Some(setting)) => setting.describe(value),
                    (None, Some(setting)) if !setting.default.is_empty() => {
                        format!("{} (default)", setting.describe(setting.default))
                    }
                    (value, _) => value.unwrap_or("Not saved").to_owned(),
                }
            };
            let resolution = match (get("setting.defaultres"), get("setting.defaultresheight")) {
                (Some(w), Some(h)) => format!("{w} x {h}"),
                _ => "Not saved".into(),
            };
            let part = |name| get(name).and_then(|v| v.parse::<f64>().ok());
            let refresh = match (
                part("setting.refreshrate_numerator"),
                part("setting.refreshrate_denominator"),
            ) {
                (Some(n), Some(d)) if n > 0.0 && d > 0.0 => format!("{:.0} Hz", n / d),
                _ => "Not saved".into(),
            };
            let mode = match (get("setting.fullscreen"), get("setting.nowindowborder")) {
                (Some("1"), _) => "Fullscreen",
                (Some(_), Some("1")) => "Fullscreen windowed",
                (Some(_), _) => "Windowed",
                _ => "Not saved",
            };
            ui.horizontal_wrapped(|ui| {
                fact(ui, "Resolution", &resolution);
                fact(ui, "Refresh rate", &refresh);
                fact(ui, "Display", mode);
                fact(ui, "Max FPS", &show("fps_max"));
                fact(ui, "Reflex", &show("setting.r_low_latency"));
                fact(ui, "Sensitivity", &show("sensitivity"));
                fact(ui, "Scoped", &show("zoom_sensitivity_ratio"));
                fact(ui, "Weapon FOV", &show("viewmodel_fov"));
            });
        });

        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Launch options").size(16.0).strong());
                if let Some(options) = &self.config.launch_options
                    && ui.small_button("Copy").clicked()
                {
                    ui.ctx().copy_text(options.clone());
                }
            });
            match &self.config.launch_options {
                Some(options) => ui.label(RichText::new(options).monospace()),
                None => ui.label(RichText::new("None set for this account.").color(DIM)),
            };
        });

        if !self.config.problems.is_empty() {
            card(ui, |ui| {
                ui.label(RichText::new("Files that couldn't be read").size(16.0).strong());
                for problem in &self.config.problems {
                    ui.label(RichText::new(problem).color(DIM));
                }
            });
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (filter, name) in
                [(Filter::Useful, "Useful"), (Filter::Changed, "Changed"), (Filter::All, "Everything")]
            {
                ui.selectable_value(&mut self.filter, filter, name);
            }
            search(ui, &mut self.search);
        });
        let hint = match self.filter {
            Filter::Useful => "Settings worth knowing about, whether or not you have set them.",
            Filter::Changed => "Settings that differ from the game's defaults.",
            Filter::All => "Every setting saved for this account.",
        };
        ui.label(RichText::new(hint).size(12.0).color(DIM));
        ui.add_space(6.0);

        let needle = self.search.trim().to_lowercase();
        let matches = |texts: &[&str]| texts.iter().any(|t| t.to_lowercase().contains(&needle));
        let mut shown = 0;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut group = "";
            let mut change = None;
            for setting in SETTINGS {
                let saved = self.value(setting.name);
                let changed = saved
                    .is_some_and(|v| !setting.default.is_empty() && !same(v, setting.default));
                let wanted = match self.filter {
                    Filter::Useful => !setting.note.is_empty(),
                    Filter::Changed => changed,
                    Filter::All => true,
                };
                if !wanted || !matches(&[setting.label, setting.name, setting.group]) {
                    continue;
                }
                if group != setting.group {
                    group = setting.group;
                    heading(ui, group);
                }
                let autoexec = self.config.autoexec.get(setting.name).map(String::as_str);
                if let Some(value) = setting_row(ui, setting, saved, changed, autoexec) {
                    change = Some((setting.name, value));
                }
                shown += 1;
            }
            if let Some((name, value)) = change {
                self.set(name, value);
            }
            if self.filter == Filter::All {
                let mut titled = false;
                for (name, value) in &self.config.settings {
                    if SETTINGS.iter().any(|s| s.name == name) || !matches(&[name]) {
                        continue;
                    }
                    if !std::mem::replace(&mut titled, true) {
                        heading(ui, "Other saved values");
                    }
                    row(ui, |ui| {
                        ui.label(RichText::new(name).monospace());
                        right(ui, |ui| ui.label(RichText::new(value).monospace()));
                    });
                    shown += 1;
                }
            }
            if shown == 0 {
                ui.add_space(20.0);
                ui.label(RichText::new("Nothing to show.").color(DIM));
            }
        });
    }

    fn listening(&self) -> bool {
        self.new_bind.as_ref().is_some_and(|new| new.listening)
    }

    /// What a key does in the files: its command, and the script that sets it.
    fn saved_bind(&self, key: &str) -> Option<&steam::Bind> {
        // Scripts come last in the list and win, because they run after the account's file loads.
        self.config.binds.iter().rev().find(|bind| keys::same(&bind.key, key))
    }

    fn set_bind(&mut self, key: &str, command: Option<String>) {
        if self.saved_bind(key).map(|bind| &bind.command) == command.as_ref() {
            self.binds.remove(key);
        } else {
            self.binds.insert(key.to_owned(), command);
        }
        self.message = None;
    }

    fn binds(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.selectable_label(!self.custom_only, "All").clicked() {
                self.custom_only = false;
            }
            let hint = "Commands that ConfigCenter doesn't know as a standard control, and binds from your cfg files";
            if ui.selectable_label(self.custom_only, "Custom").on_hover_text(hint).clicked() {
                self.custom_only = true;
            }
            if self.new_bind.is_none() && ui.button("Add bind").clicked() {
                self.new_bind = Some(NewBind::default());
            }
            search(ui, &mut self.search);
        });
        ui.add_space(6.0);
        self.add_bind(ui);

        let mut ids: Vec<String> = Vec::new();
        for id in self.config.binds.iter().map(|bind| keys::id(&bind.key)).chain(self.binds.keys().cloned()) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let needle = self.search.trim().to_lowercase();
        let mut change: Option<(String, Option<String>)> = None;
        let mut shown = 0;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for id in &ids {
                let saved = self.saved_bind(id);
                let edit = self.binds.get(id);
                let script = saved.and_then(|bind| bind.script.as_deref());
                let command = edit.cloned().unwrap_or_else(|| saved.map(|bind| bind.command.clone()));
                let action = command.as_deref().and_then(catalog::action);
                // Judged on the saved command, so a row stays put while it is being edited.
                let custom = script.is_some() || saved.is_none_or(|bind| catalog::action(&bind.command).is_none());
                let label = keys::label(id);
                let found = [&label, id, command.as_deref().unwrap_or_default(), action.unwrap_or_default()]
                    .iter()
                    .any(|t| t.to_lowercase().contains(&needle));
                if !found || (self.custom_only && !custom) {
                    continue;
                }
                shown += 1;
                row(ui, |ui| {
                    ui.set_min_height(24.0);
                    let left = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(vec2(105.0, 24.0), left, |ui| {
                        ui.set_min_width(105.0);
                        ui.add(egui::Label::new(RichText::new(&label).strong().color(ACCENT)).truncate());
                    });
                    ui.allocate_ui_with_layout(vec2(200.0, 24.0), left, |ui| {
                        ui.set_min_width(200.0);
                        let text = match (&command, action) {
                            (None, _) => RichText::new("Unbound when you save").color(BAD),
                            (_, Some(action)) => RichText::new(action),
                            _ => RichText::new("Custom command").color(DIM),
                        };
                        ui.label(text);
                        if let Some(script) = script {
                            let tag = RichText::new(script).size(11.0).color(DIM);
                            ui.add(egui::Label::new(tag).truncate()).on_hover_text(
                                "This file sets the bind, and all your accounts share it. Changes here update the file too.",
                            );
                        }
                    });
                    right(ui, |ui| {
                        if edit.is_some() {
                            if ui.button("Undo").clicked() {
                                change = Some((id.clone(), saved.map(|bind| bind.command.clone())));
                            }
                        } else if ui.button("Unbind").clicked() {
                            change = Some((id.clone(), None));
                        }
                        let Some(mut text) = command.clone() else { return };
                        if let Some(command) = action_menu(ui) {
                            change = Some((id.clone(), Some(command.to_owned())));
                        }
                        let color = if edit.is_some() { ACCENT } else { TEXT };
                        let field = TextEdit::singleline(&mut text)
                            .id_salt(id)
                            .font(FontId::monospace(13.0))
                            .text_color(color)
                            .background_color(BG)
                            .desired_width(ui.available_width() - 10.0);
                        if ui.add(field).changed() {
                            change = Some((id.clone(), Some(text)));
                        }
                    });
                });
            }
            if shown == 0 {
                ui.label(RichText::new("No binds to show.").color(DIM));
            }
        });
        if let Some((id, command)) = change {
            self.set_bind(&id, command);
        }
    }

    fn add_bind(&mut self, ui: &mut Ui) {
        let Some(mut new) = self.new_bind.take() else { return };
        let mut keep = true;
        if new.listening {
            match pressed(ui) {
                Some(Some(key)) => (new.key, new.listening) = (Some(key), false),
                Some(None) => new.listening = false,
                None => {}
            }
        }
        card(ui, |ui| {
            ui.horizontal(|ui| {
                if new.listening {
                    ui.label(RichText::new("Press a key or mouse button, or scroll. Esc cancels.").color(ACCENT));
                    return;
                }
                if ui.button("Press a key").clicked() {
                    new.listening = true;
                }
                let shown = new.key.as_deref().map_or("or pick one".to_owned(), keys::label);
                egui::ComboBox::from_id_salt("new-key").width(150.0).selected_text(shown).show_ui(ui, |ui| {
                    for key in keys::all() {
                        let chosen = new.key.as_ref() == Some(&key);
                        if ui.selectable_label(chosen, keys::label(&key)).clicked() {
                            new.key = Some(key);
                        }
                    }
                });
                right(ui, |ui| {
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                    let ready = new.key.is_some() && !new.command.trim().is_empty();
                    if ui.add_enabled(ready, egui::Button::new("Add")).clicked()
                        && let Some(key) = &new.key
                    {
                        self.set_bind(key, Some(new.command.trim().to_owned()));
                        keep = false;
                    }
                    if let Some(command) = action_menu(ui) {
                        new.command = command.to_owned();
                    }
                    let field = TextEdit::singleline(&mut new.command)
                        .hint_text("Command, such as say hello")
                        .font(FontId::monospace(13.0))
                        .background_color(BG)
                        .desired_width(ui.available_width() - 10.0);
                    ui.add(field);
                });
            });
            if let Some(key) = &new.key {
                let now = match self.binds.get(key) {
                    Some(command) => command.clone(),
                    None => self.saved_bind(key).map(|bind| bind.command.clone()),
                };
                if let Some(now) = now {
                    let name = catalog::action(&now).unwrap_or(&now);
                    let text = format!("{} is set to \"{name}\" now. Adding this replaces it.", keys::label(key));
                    ui.label(RichText::new(text).color(DIM));
                }
            }
        });
        self.new_bind = keep.then_some(new);
    }

    fn files(&mut self, ui: &mut Ui) {
        let mut open = None;
        egui::Panel::left("files").default_size(270.0).frame(egui::Frame::NONE).show(ui, |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (origin, title) in [
                    (Origin::Account, "This account"),
                    (Origin::Player, "Your cfg files (all accounts)"),
                    (Origin::Valve, "Comes with the game"),
                ] {
                    let files: Vec<_> =
                        self.config.files.iter().filter(|f| f.origin == origin).collect();
                    if files.is_empty() {
                        continue;
                    }
                    egui::CollapsingHeader::new(format!("{title} ({})", files.len()))
                        .default_open(origin != Origin::Valve)
                        .show(ui, |ui| {
                            for file in files {
                                let current = self.file.as_ref().is_some_and(|f| f.path == file.path);
                                let size = format!("{:.1} KB", file.size as f32 / 1024.0);
                                if ui.selectable_label(current, &file.label).on_hover_text(size).clicked() {
                                    open = Some((file.path.clone(), origin));
                                }
                            }
                        });
                }
            });
        });
        if let Some((path, origin)) = open.filter(|(path, _)| self.file.as_ref().is_none_or(|f| f.path != *path)) {
            if self.file.as_ref().is_some_and(OpenFile::changed) {
                self.message = Some((false, "Save or discard your changes before opening another file.".into()));
            } else {
                self.file = Some(OpenFile::open(&path, origin));
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(Margin::symmetric(12, 0))).show(
            ui,
            |ui| {
                let Some(file) = &mut self.file else {
                    ui.add_space(20.0);
                    ui.label(RichText::new("Pick a file. You can edit your own cfg files here.").color(DIM));
                    return;
                };
                let path = &file.path;
                ui.horizontal(|ui| {
                    if ui.button("Copy all").clicked() {
                        ui.ctx().copy_text(file.text.clone());
                    }
                    if cfg!(windows) && ui.button("Show in Explorer").clicked() {
                        show_in_explorer(path);
                    }
                    let shown = RichText::new(path.display().to_string()).size(11.0).color(DIM);
                    ui.add(egui::Label::new(shown).truncate());
                });
                ui.add_space(4.0);
                if file.disk.is_some() {
                    ScrollArea::vertical().auto_shrink([false, false]).id_salt(path).show(ui, |ui| {
                        let editor = TextEdit::multiline(&mut file.text)
                            .id_salt(path)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(30);
                        if ui.add(editor).changed() {
                            self.message = None;
                        }
                    });
                    return;
                }
                if file.origin == Origin::Account {
                    let note = "Read-only. Change these from Overview, Settings and Binds.";
                    ui.label(RichText::new(note).color(DIM));
                }
                let text = &file.text;
                let lines: Vec<&str> = text.lines().collect();
                let font = FontId::monospace(13.0);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ScrollArea::both().auto_shrink([false, false]).id_salt(path).show_rows(
                    ui,
                    17.0,
                    lines.len(),
                    |ui, range| {
                        for i in range {
                            let line = lines[i].replace('\t', "    ");
                            ui.horizontal(|ui| {
                                let number = format!("{:>4}", i + 1);
                                ui.label(RichText::new(number).font(font.clone()).color(LINE));
                                ui.label(RichText::new(line).font(font.clone()));
                            });
                        }
                    },
                );
            },
        );
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let side = egui::Frame::NONE.fill(SIDE).inner_margin(14);
        egui::Panel::left("side").exact_size(210.0).resizable(false).frame(side).show(ui, |ui| {
            self.sidebar(ui);
        });
        if self.unsaved() > 0 || self.message.is_some() {
            let bar = egui::Frame::NONE.fill(CARD).inner_margin(Margin::symmetric(16, 10));
            egui::Panel::bottom("footer").frame(bar).show(ui, |ui| self.footer(ui));
        }
        let body = egui::Frame::NONE.fill(BG).inner_margin(16);
        egui::CentralPanel::default().frame(body).show(ui, |ui| {
            if self.current_id().is_none() {
                return self.no_accounts(ui);
            }
            match self.tab {
                Tab::Overview => {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.overview(ui));
                }
                Tab::Sync => {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.sync_page(ui));
                }
                Tab::Settings => self.settings(ui),
                Tab::Binds => self.binds(ui),
                Tab::Files => self.files(ui),
            }
        });
    }
}

/// A menu of common commands. Returns the one picked.
fn action_menu(ui: &mut Ui) -> Option<&'static str> {
    let mut picked = None;
    ui.menu_button("Actions", |ui| {
        ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for (command, label) in catalog::ACTIONS {
                if ui.button(*label).on_hover_text(*command).clicked() {
                    picked = Some(*command);
                    ui.close();
                }
            }
        });
    });
    picked
}

/// The key pressed this frame. The inner `None` means the player cancelled.
fn pressed(ui: &Ui) -> Option<Option<String>> {
    use egui::{Event, PointerButton};
    ui.input_mut(|input| {
        let modifiers = input.modifiers;
        let mut found = None;
        // Taken out of the queue, so Tab or Space doesn't also work the buttons.
        input.events.retain(|event| {
            let key = match event {
                Event::Key { key: Key::Escape, pressed: true, .. } => Some(None),
                Event::Key { key, physical_key, pressed: true, .. } => {
                    keys::from_key(physical_key.unwrap_or(*key)).map(Some)
                }
                // Left click is the way out, so that button is only in the list.
                Event::PointerButton { button: PointerButton::Primary, pressed: true, .. } => Some(None),
                Event::PointerButton { button, pressed: true, .. } => Some(Some(keys::from_mouse(*button).into())),
                Event::MouseWheel { delta, .. } if delta.y != 0.0 => {
                    Some(Some(if delta.y > 0.0 { "MWHEELUP" } else { "MWHEELDOWN" }.into()))
                }
                _ => return true,
            };
            found = found.take().or(key);
            false
        });
        let held = [(modifiers.shift, "SHIFT"), (modifiers.ctrl, "CTRL"), (modifiers.alt, "ALT")];
        found.or_else(|| held.iter().find(|(on, _)| *on).map(|(_, name)| Some((*name).to_owned())))
    })
}

#[cfg(windows)]
fn show_in_explorer(path: &Path) {
    use std::os::windows::process::CommandExt;
    // Explorer needs this exact quoting, which `arg` would change.
    let select = format!("/select,\"{}\"", path.display());
    let _ = std::process::Command::new("explorer.exe").raw_arg(select).spawn();
}

#[cfg(not(windows))]
fn show_in_explorer(_: &Path) {}

fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.override_text_color = Some(TEXT);
        v.panel_fill = BG;
        v.extreme_bg_color = CARD;
        v.selection.bg_fill = Color32::from_rgb(92, 70, 28);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(42, 49, 62);
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 4.0);
    });
}

fn wide_button(ui: &mut Ui, active: bool, title: &str, sub: Option<&str>) -> egui::Response {
    let height = if sub.is_some() { 42.0 } else { 30.0 };
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let fill = match (active, response.hovered()) {
        (true, _) => Color32::from_rgb(52, 47, 36),
        (_, true) => CARD,
        _ => Color32::TRANSPARENT,
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    let color = if active { ACCENT } else { TEXT };
    let y = if sub.is_some() { rect.top() + 14.0 } else { rect.center().y };
    painter.text(pos2(rect.left() + 10.0, y), Align2::LEFT_CENTER, title, FontId::proportional(14.0), color);
    if let Some(sub) = sub {
        let at = pos2(rect.left() + 10.0, rect.top() + 30.0);
        painter.text(at, Align2::LEFT_CENTER, sub, FontId::proportional(11.0), DIM);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, title));
    response
}

fn card(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE.fill(CARD).corner_radius(8).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        contents(ui);
    });
    ui.add_space(6.0);
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).size(15.0).strong().color(ACCENT));
}

fn row(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE.fill(CARD).corner_radius(5).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.set_width(ui.available_width());
            contents(ui);
        });
    });
}

fn right<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), contents);
}

fn search(ui: &mut Ui, text: &mut String) {
    right(ui, |ui| ui.add(TextEdit::singleline(text).hint_text("Search").desired_width(200.0)));
}

fn fact(ui: &mut Ui, label: &str, value: &str) {
    ui.allocate_ui(vec2(112.0, 38.0), |ui| {
        ui.vertical(|ui| {
            ui.set_width(112.0);
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(label).size(11.0).color(DIM));
            ui.label(RichText::new(value).size(14.0));
        });
    });
}

/// One setting. Returns the new value when the player changes it.
fn setting_row(
    ui: &mut Ui,
    s: &Setting,
    value: Option<&str>,
    changed: bool,
    autoexec: Option<&str>,
) -> Option<String> {
    let mut new = None;
    egui::Frame::NONE.fill(CARD).corner_radius(5).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.label(s.label).on_hover_text(s.name);
            right(ui, |ui| match value {
                Some(value) => {
                    let color = if changed { ACCENT } else { TEXT };
                    if s.choices().next().is_some() {
                        egui::ComboBox::from_id_salt(s.name)
                            .width(150.0)
                            .selected_text(RichText::new(s.describe(value)).color(color))
                            .show_ui(ui, |ui| {
                                for (choice, name) in s.choices() {
                                    if ui.selectable_label(same(choice, value), name).clicked() {
                                        new = Some(choice.to_owned());
                                    }
                                }
                            });
                    } else if let Ok(mut number) = value.parse::<f64>() {
                        let (low, high, step) = s.range();
                        let decimals = if step >= 1.0 { 0 } else { 3 };
                        let drag = egui::DragValue::new(&mut number)
                            .range(low..=high)
                            .clamp_existing_to_range(false)
                            .speed(step)
                            .max_decimals(decimals);
                        if ui.add_sized([72.0, 22.0], drag).changed() {
                            // Three decimals at most, without trailing zeros.
                            new = Some(((number * 1000.0).round() / 1000.0).to_string());
                        }
                    } else {
                        ui.label(RichText::new(value).color(color));
                    }
                    if changed {
                        let default = format!("default {}", s.describe(s.default));
                        ui.label(RichText::new(default).size(11.0).color(DIM));
                    }
                }
                None if s.default.is_empty() => {
                    ui.label(RichText::new("Not saved").color(DIM));
                }
                None => {
                    ui.label(RichText::new(format!("{} (default)", s.describe(s.default))).color(DIM));
                }
            });
        });
        if !s.note.is_empty() {
            ui.label(RichText::new(s.note).size(12.0).color(DIM));
        }
        if let Some(theirs) = autoexec.filter(|v| value.is_none_or(|value| !same(value, v))) {
            let text = format!("autoexec.cfg sets this to {} when it runs.", s.describe(theirs));
            ui.label(RichText::new(text).size(12.0).color(ACCENT));
        }
    });
    new
}

fn difference_row(ui: &mut Ui, difference: &Difference) {
    let setting = SETTINGS.iter().find(|s| s.name == difference.name);
    let describe = |value: &Option<String>| match (value, setting) {
        (Some(value), Some(setting)) => setting.describe(value),
        (Some(value), None) => value.clone(),
        (None, _) => "not set".into(),
    };
    let name = setting.map_or(difference.name.as_str(), |s| s.label);
    let text = format!("{name}: {} becomes {}", describe(&difference.other), describe(&difference.main));
    ui.label(RichText::new(text).size(12.0));
}

fn ago(millis: u64) -> String {
    let then = UNIX_EPOCH + Duration::from_millis(millis);
    let minutes = SystemTime::now().duration_since(then).unwrap_or_default().as_secs() / 60;
    match minutes {
        0 => "just now".into(),
        1..60 => format!("{minutes} min ago"),
        60..1440 => format!("{} h ago", minutes / 60),
        _ => format!("{} days ago", minutes / 1440),
    }
}

const BACKDROPS: [[Color32; 2]; 3] = [
    [Color32::from_rgb(112, 124, 136), Color32::from_rgb(74, 80, 86)],
    [Color32::from_rgb(196, 170, 126), Color32::from_rgb(150, 124, 88)],
    [Color32::from_rgb(24, 27, 33), Color32::from_rgb(12, 14, 18)],
];

/// The crosshair at real size on the left and enlarged on the right.
fn preview(ui: &mut Ui, crosshair: &Crosshair, [top, bottom]: [Color32; 2]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let mut mesh = egui::Mesh::default();
    for (corner, color) in [
        (rect.left_top(), top),
        (rect.right_top(), top),
        (rect.left_bottom(), bottom),
        (rect.right_bottom(), bottom),
    ] {
        mesh.colored_vertex(corner, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(mesh);

    let left = Rect::from_min_size(rect.min, vec2(rect.width() * 0.35, rect.height()));
    let big = Rect::from_min_max(pos2(left.right(), rect.top()), rect.max);
    painter.vline(left.right(), rect.y_range(), Stroke::new(1.0, Color32::from_black_alpha(60)));

    let shapes = crosshair.shapes();
    let reach = shapes.iter().fold(1.0f32, |reach, shape| match shape {
        Shape::Bar(edges) => edges.iter().fold(reach, |r, e| r.max(e.abs())),
        Shape::Arc(radius, ..) => reach.max(radius + crosshair.thickness),
    }) + 1.0;
    let physical = ui.ctx().pixels_per_point();
    let zoom = ((big.height() / 2.0 - 26.0) * physical / reach).floor().clamp(1.0, 10.0);
    for (area, scale) in [(left, 1.0), (big, zoom)] {
        // Snap to whole screen pixels so thin lines stay sharp.
        let centre = area.center();
        let centre = pos2((centre.x * physical).round() / physical, (centre.y * physical).round() / physical);
        draw(&painter.with_clip_rect(area), centre, scale / physical, crosshair, &shapes);
        let name = if scale == 1.0 { "Actual pixels".to_owned() } else { format!("{scale}x") };
        let at = area.left_bottom() + vec2(8.0, -6.0);
        painter.text(at, Align2::LEFT_BOTTOM, name, FontId::proportional(11.0), Color32::from_white_alpha(190));
    }
}

fn draw(painter: &egui::Painter, centre: Pos2, scale: f32, c: &Crosshair, shapes: &[Shape]) {
    let color = |[r, g, b, a]: [u8; 4]| Color32::from_rgba_unmultiplied(r, g, b, a);
    let arc = |radius: f32, from: f32, to: f32, width: f32, color: Color32| {
        let points = (0..=48)
            .map(|i| {
                let angle = from + (to - from) * i as f32 / 48.0;
                centre + Vec2::angled(angle) * radius * scale
            })
            .collect();
        painter.add(egui::Shape::line(points, Stroke::new(width * scale, color)));
    };
    let bar = |[l, t, r, b]: [f32; 4], color: Color32| {
        let rect = Rect::from_min_max(centre + vec2(l, t) * scale, centre + vec2(r, b) * scale);
        painter.rect_filled(rect, CornerRadius::ZERO, color);
    };
    // A full outline is one pixel all round. A half outline covers the top and left edges.
    let far = if c.outline == Outline::Full { 1.0 } else { 0.0 };
    if c.outline != Outline::None {
        for shape in shapes {
            match *shape {
                Shape::Bar([l, t, r, b]) => {
                    bar([l - 1.0, t - 1.0, r + far, b + far], color(c.outline_color));
                }
                Shape::Arc(radius, from, to) => {
                    arc(radius, from, to, c.thickness + 1.0 + far, color(c.outline_color));
                }
            }
        }
    }
    for shape in shapes {
        match *shape {
            Shape::Bar(edges) => bar(edges, color(c.color)),
            Shape::Arc(radius, from, to) => arc(radius, from, to, c.thickness, color(c.color)),
        }
    }
}
