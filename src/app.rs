use crate::{
    catalog::{self, SETTINGS, Setting, same},
    crosshair::{Crosshair, Outline, Shape},
    steam::{self, Config, Origin, Steam},
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Key, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, TextEdit, Ui, Vec2, pos2, vec2,
};
use std::path::{Path, PathBuf};

const BG: Color32 = Color32::from_rgb(17, 20, 26);
const SIDE: Color32 = Color32::from_rgb(22, 26, 34);
const CARD: Color32 = Color32::from_rgb(29, 34, 44);
const LINE: Color32 = Color32::from_rgb(46, 53, 67);
const TEXT: Color32 = Color32::from_rgb(222, 227, 235);
const DIM: Color32 = Color32::from_rgb(146, 156, 173);
const ACCENT: Color32 = Color32::from_rgb(240, 178, 61);

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Overview,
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

pub struct App {
    folder: String,
    steam: Option<Steam>,
    account: usize,
    config: Config,
    tab: Tab,
    filter: Filter,
    search: String,
    file: Option<(PathBuf, String)>,
    backdrop: usize,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, root: Option<PathBuf>) -> App {
        style(&cc.egui_ctx);
        let root = root.or_else(steam::default_root);
        let mut app = App {
            folder: root.as_ref().map(|r| r.display().to_string()).unwrap_or_default(),
            steam: None,
            account: 0,
            config: Config::default(),
            tab: Tab::Overview,
            filter: Filter::Useful,
            search: String::new(),
            file: None,
            backdrop: 0,
        };
        if let Some(root) = root {
            app.open(&root);
        }
        app
    }

    fn open(&mut self, root: &Path) {
        let current = self.current_id();
        let steam = Steam::open(root);
        self.account = steam.accounts.iter().position(|a| Some(a.id) == current).unwrap_or(0);
        self.steam = Some(steam);
        self.load();
    }

    fn current_id(&self) -> Option<u32> {
        Some(self.steam.as_ref()?.accounts.get(self.account)?.id)
    }

    fn load(&mut self) {
        self.file = None;
        self.config = self
            .steam
            .as_ref()
            .and_then(|steam| Some(steam.load(steam.accounts.get(self.account)?)))
            .unwrap_or_default();
    }

    fn reload(&mut self) {
        if let Some(root) = self.steam.as_ref().map(|s| s.root.clone()) {
            self.open(&root);
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.label(RichText::new("ConfigCenter").size(19.0).strong().color(ACCENT));
        ui.label(RichText::new("CS2 config viewer").color(DIM));
        ui.add_space(14.0);
        for (tab, name) in [
            (Tab::Overview, "Overview"),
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
        let height = (ui.available_height() - 64.0).max(60.0);
        ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            for (i, account) in self.steam.iter().flat_map(|s| &s.accounts).enumerate() {
                let sub = format!("ID {}", account.id);
                if wide_button(ui, i == self.account, &account.name, Some(&sub)).clicked() {
                    chosen = Some(i);
                }
            }
        });
        if let Some(i) = chosen.filter(|i| *i != self.account) {
            self.account = i;
            self.load();
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.label(RichText::new("Read-only: never changes your files").size(11.0).color(DIM));
            if ui.button("Refresh (F5)").clicked() || ui.input(|i| i.key_pressed(Key::F5)) {
                self.reload();
            }
        });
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
        let crosshair = Crosshair::read(&self.config.settings);
        let has_crosshair = self.config.settings.keys().any(|k| k.starts_with("cl_crosshair"));
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Crosshair").size(16.0).strong());
                ui.label(RichText::new(crosshair.style_name()).color(ACCENT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(has_crosshair, egui::Button::new("Copy as console commands"))
                        .clicked()
                    {
                        ui.ctx().copy_text(Crosshair::commands(&self.config.settings));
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
            for note in notes {
                ui.label(RichText::new(note).size(12.0).color(DIM));
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let [r, g, b, a] = crosshair.color;
                fact(ui, "Length", &format!("{}", crosshair.length));
                fact(ui, "Gap", &format!("{}", crosshair.gap));
                fact(ui, "Thickness", &format!("{}", crosshair.thickness));
                fact(ui, "Colour", &format!("{r}, {g}, {b}"));
                fact(ui, "Opacity", &format!("{}%", (a as f32 / 2.55).round()));
                fact(ui, "Outline", match crosshair.outline {
                    Outline::None => "None",
                    Outline::Full => "Full",
                    Outline::Half => "Half",
                });
                fact(ui, "Dot", if crosshair.dot { "Yes" } else { "No" });
                fact(ui, "T shape", if crosshair.t_style { "Yes" } else { "No" });
            });
        });

        card(ui, |ui| {
            ui.label(RichText::new("At a glance").size(16.0).strong());
            ui.add_space(4.0);
            let get = |name: &str| self.config.settings.get(name).map(String::as_str);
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
            for setting in SETTINGS {
                let saved = self.config.settings.get(setting.name).map(String::as_str);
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
                setting_row(ui, setting, saved, changed, autoexec);
                shown += 1;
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

    fn binds(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(format!("{} binds", self.config.binds.len()));
            search(ui, &mut self.search);
        });
        ui.add_space(6.0);
        let needle = self.search.trim().to_lowercase();
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for bind in &self.config.binds {
                let action = catalog::action(&bind.command);
                let found = [&bind.key, &bind.command, action.unwrap_or_default()]
                    .iter()
                    .any(|t| t.to_lowercase().contains(&needle));
                if !found {
                    continue;
                }
                row(ui, |ui| {
                    let key = RichText::new(bind.key.to_uppercase()).monospace().color(ACCENT);
                    let left = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(vec2(130.0, 18.0), left, |ui| {
                        ui.set_min_width(130.0);
                        ui.label(key);
                    });
                    match action {
                        Some(action) => ui.label(action),
                        None => ui.label(RichText::new("Custom command").color(DIM)),
                    };
                    if bind.autoexec {
                        ui.label(RichText::new("from autoexec.cfg").size(11.0).color(ACCENT));
                    }
                    right(ui, |ui| {
                        let command = RichText::new(&bind.command).monospace().color(DIM);
                        ui.add(egui::Label::new(command).truncate())
                    });
                });
            }
        });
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
                                let current = self.file.as_ref().is_some_and(|(p, _)| *p == file.path);
                                let size = format!("{:.1} KB", file.size as f32 / 1024.0);
                                if ui.selectable_label(current, &file.label).on_hover_text(size).clicked() {
                                    open = Some(file.path.clone());
                                }
                            }
                        });
                }
            });
        });
        if let Some(path) = open {
            let text = steam::read_text(&path).unwrap_or_else(|e| format!("Can't read this file: {e}"));
            self.file = Some((path, text));
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(Margin::symmetric(12, 0))).show(
            ui,
            |ui| {
                let Some((path, text)) = &self.file else {
                    ui.add_space(20.0);
                    ui.label(RichText::new("Pick a file to read it.").color(DIM));
                    return;
                };
                ui.horizontal(|ui| {
                    if ui.button("Copy all").clicked() {
                        ui.ctx().copy_text(text.clone());
                    }
                    if cfg!(windows) && ui.button("Show in Explorer").clicked() {
                        show_in_explorer(path);
                    }
                    let shown = RichText::new(path.display().to_string()).size(11.0).color(DIM);
                    ui.add(egui::Label::new(shown).truncate());
                });
                ui.add_space(4.0);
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
                Tab::Settings => self.settings(ui),
                Tab::Binds => self.binds(ui),
                Tab::Files => self.files(ui),
            }
        });
    }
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

fn setting_row(ui: &mut Ui, s: &Setting, saved: Option<&str>, changed: bool, autoexec: Option<&str>) {
    egui::Frame::NONE.fill(CARD).corner_radius(5).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.label(s.label).on_hover_text(s.name);
            right(ui, |ui| match saved {
                Some(value) => {
                    let color = if changed { ACCENT } else { TEXT };
                    ui.label(RichText::new(s.describe(value)).strong().color(color));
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
        if let Some(value) = autoexec.filter(|v| saved.is_none_or(|saved| !same(saved, v))) {
            let text = format!("autoexec.cfg sets this to {} when it runs.", s.describe(value));
            ui.label(RichText::new(text).size(12.0).color(ACCENT));
        }
    });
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
