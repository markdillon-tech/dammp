use super::*;
use egui::{Color32 as C, RichText as R, Stroke, Vec2};

const BG: C = C::from_rgb(16, 21, 28);
const SIDE: C = C::from_rgb(20, 26, 34);
const PANEL: C = C::from_rgb(25, 33, 43);
const LINE: C = C::from_rgb(44, 55, 69);
const TEXT: C = C::from_rgb(233, 239, 246);
const MUTED: C = C::from_rgb(142, 158, 178);
const MINT: C = C::from_rgb(115, 224, 182);
const TINT: C = C::from_rgb(30, 59, 53);

pub fn configure(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut style = egui::Style::default();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = PANEL;
    style.visuals.extreme_bg_color = SIDE;
    style.visuals.faint_bg_color = PANEL;
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.selection.bg_fill = TINT;
    style.visuals.selection.stroke = Stroke::new(1.0, MINT);
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    style.visuals.widgets.inactive.bg_fill = C::from_rgb(35, 45, 58);
    style.visuals.widgets.inactive.weak_bg_fill = C::from_rgb(35, 45, 58);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals.widgets.hovered.bg_fill = C::from_rgb(44, 61, 74);
    style.visuals.widgets.hovered.weak_bg_fill = C::from_rgb(44, 61, 74);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, MINT);
    style.visuals.widgets.active.bg_fill = TINT;
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    style.spacing.item_spacing = Vec2::new(8.0, 7.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.spacing.interact_size = Vec2::new(32.0, 30.0);
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(26.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.0));
    ctx.set_global_style(style);
    if let Ok(font) = std::fs::read("/System/Library/Fonts/SFNS.ttf") {
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("system".into(), egui::FontData::from_owned(font).into());
        fonts
            .families
            .get_mut(&egui::FontFamily::Proportional)
            .unwrap()
            .insert(0, "system".into());
        ctx.set_fonts(fonts);
    }
}
fn small(ui: &mut egui::Ui, text: &str) {
    ui.label(R::new(text).size(12.0).color(MUTED));
}
fn desc(ui: &mut egui::Ui, text: &str) {
    ui.label(R::new(text).size(13.0).color(MUTED));
}
fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(12)
        .inner_margin(14)
}
fn primary(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(R::new(label).strong().color(BG))
            .fill(MINT)
            .stroke(Stroke::NONE)
            .corner_radius(8)
            .min_size(Vec2::new(112.0, 32.0)),
    )
    .clicked()
}
fn secondary(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(label)
            .corner_radius(8)
            .min_size(Vec2::new(92.0, 30.0)),
    )
    .clicked()
}
fn field(ui: &mut egui::Ui, value: &mut String, hint: &str) {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .margin(Vec2::new(9.0, 8.0))
            .font(egui::TextStyle::Body),
    );
}

impl Desktop {
    fn service_ready(&self, index: usize) -> bool {
        self.state.health[index].display().state == health::State::Ready
    }
    fn component_version(&self, name: &str) -> String {
        self.state
            .versions
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{name}: ")))
            .unwrap_or("unavailable")
            .to_owned()
    }
    pub(super) fn render(&mut self, ui: &mut egui::Ui) {
        let collapsed = self.sidebar_collapsed;
        egui::Panel::left("navigation")
            .resizable(false)
            .exact_size(if collapsed { 64.0 } else { 148.0 })
            .frame(egui::Frame::new().fill(SIDE).inner_margin(12))
            .show(ui, |ui| {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(R::new("☰").color(BG).size(18.0))
                                .fill(MINT)
                                .min_size(Vec2::splat(30.0)),
                        )
                        .on_hover_text(if collapsed {
                            "Expand sidebar"
                        } else {
                            "Collapse sidebar"
                        })
                        .clicked()
                    {
                        self.sidebar_collapsed = !collapsed;
                    }
                    if !collapsed {
                        ui.vertical(|ui| {
                            ui.label(R::new("DAMMP").size(16.0).strong());
                            small(ui, "LOCAL STACK");
                        });
                    }
                });
                ui.add_space(14.0);
                if !collapsed {
                    small(ui, "WORKSPACE");
                }
                ui.add_space(7.0);
                for (i, (number, label)) in [
                    ("01", "Overview"),
                    ("02", "Databases"),
                    ("03", "Sites"),
                    ("04", "Activity"),
                    ("05", "Settings"),
                ]
                .iter()
                .enumerate()
                {
                    let active = self.tab == i;
                    let response = ui
                        .add(
                            egui::Button::new(
                                R::new(if collapsed {
                                    number.to_string()
                                } else {
                                    format!("{number}   {label}")
                                })
                                .size(13.0)
                                .color(if active {
                                    MINT
                                } else {
                                    MUTED
                                }),
                            )
                            .fill(if active { TINT } else { C::TRANSPARENT })
                            .stroke(Stroke::NONE)
                            .corner_radius(8)
                            .min_size(Vec2::new(ui.available_width(), 34.0)),
                        )
                        .on_hover_text(*label);
                    if response.clicked() {
                        self.tab = i;
                        if i == 4 && self.state.versions.is_empty() {
                            self.act(Action::Versions)
                        }
                        if i == 3 && self.state.log.is_empty() {
                            self.act(Action::Log("manager.log".into()))
                        }
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    if collapsed {
                        small(ui, "0.6.4");
                        return;
                    }
                    small(ui, "Personal edition  ·  0.6.4");
                    ui.add_space(12.0);
                    egui::Frame::new()
                        .fill(PANEL)
                        .corner_radius(10)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.label(R::new("Only on this Mac").size(13.0).strong());
                            small(ui, "Private. Local. Yours.");
                        });
                });
                #[cfg(test)]
                crate::ui_tests::capture(ui, "navigation", ui.min_rect(), ui.clip_rect());
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(16))
            .show(ui, |ui| {
                let headings = [
                    ("Overview", "A little less setup. A lot more building."),
                    ("Databases", "A safe place to import, back up and restore."),
                    ("Sites", "Give your next project a local home."),
                    ("Activity", "A clear view of what your stack is doing."),
                    ("Settings", "Your components, credentials and preferences."),
                ];
                let (title, subtitle) = headings[self.tab];
                ui.label(R::new(title).size(20.0).strong());
                if self.tab != 0 {
                    desc(ui, subtitle);
                }
                ui.add_space(8.0);
                let footer = ui.max_rect().bottom() - 42.0;
                let content_height = (footer - ui.cursor().top() - 10.0).max(200.0);
                let _content = ui.add_enabled_ui(!self.busy, |ui| match self.tab {
                    0 => self.overview(ui),
                    1 => self.databases(ui),
                    2 => self.sites(ui),
                    3 => self.activity(ui, content_height),
                    _ => self.settings(ui),
                });
                #[cfg(test)]
                crate::ui_tests::capture(
                    ui,
                    "content",
                    _content.response.rect,
                    ui.max_rect().intersect(ui.clip_rect()),
                );
                let y = ui.cursor().top().max(footer);
                ui.add_space((y - ui.cursor().top()).max(0.0));
                ui.separator();
                ui.add_space(5.0);
                let _status = ui.horizontal(|ui| {
                    if self.busy {
                        ui.spinner();
                    } else {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            r.center(),
                            3.0,
                            if self.state.retention_error.is_some()
                                || self.state.message.starts_with("Action failed")
                            {
                                C::from_rgb(239, 143, 132)
                            } else {
                                MINT
                            },
                        );
                    }
                    let message = if let Some(error) = &self.state.retention_error {
                        error.as_str()
                    } else if self.state.message.is_empty() {
                        "Ready when you are."
                    } else {
                        &self.state.message
                    };
                    ui.add(egui::Label::new(R::new(message).size(13.0).color(MUTED)).truncate())
                        .on_hover_text(message);
                });
                #[cfg(test)]
                crate::ui_tests::capture(
                    ui,
                    "footer",
                    _status.response.rect,
                    ui.max_rect().intersect(ui.clip_rect()),
                );
            });
    }
    fn overview(&mut self, ui: &mut egui::Ui) {
        let running = self.state.status.iter().filter(|s| **s).count();
        ui.horizontal(|ui| {
            let ready = self
                .state
                .health
                .iter()
                .filter(|h| h.display().state == health::State::Ready)
                .count();
            ui.label(R::new(format!("{ready}/3 ready · {running}/3 running")).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if running > 0 && secondary(ui, "Stop all") {
                    self.act(Action::Stop)
                }
                if running < 3 && primary(ui, "Start all") {
                    self.act(Action::Start)
                }
            });
        });
        ui.add_space(8.0);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let width = ui.available_width();
            egui::Grid::new("service-controls")
                .num_columns(5)
                .spacing(Vec2::new(12.0, 6.0))
                .show(ui, |ui| {
                    for label in ["SERVICE", "VERSION", "HEALTH", "CONNECTION", "CONTROL"] {
                        small(ui, label);
                    }
                    ui.end_row();
                    for (i, (name, component, address)) in [
                        ("MariaDB", "MariaDB", "127.0.0.1:3307"),
                        ("PHP-FPM", "PHP", "Unix socket"),
                        ("Caddy", "Caddy", "127.0.0.1:8741 / :8742"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.add_sized(
                            [width * 0.15, 32.0],
                            egui::Label::new(R::new(*name).strong()),
                        );
                        ui.add_sized(
                            [width * 0.10, 32.0],
                            egui::Label::new(R::new(self.component_version(component)).color(MINT)),
                        );
                        let health = self.state.health[i].display();
                        let color = match health.state {
                            health::State::Ready => MINT,
                            health::State::Starting | health::State::Degraded => {
                                C::from_rgb(232, 181, 105)
                            }
                            health::State::Stopped => MUTED,
                        };
                        ui.label(
                            R::new(format!("● {}", health.state.label()))
                                .size(12.0)
                                .color(color),
                        )
                        .on_hover_text(&health.detail);
                        ui.add_sized(
                            [width * 0.29, 32.0],
                            egui::Label::new(R::new(*address).size(12.0).color(MUTED)).truncate(),
                        )
                        .on_hover_text(*address);
                        let button_name = ["MariaDB", "PHP", "Caddy"][i];
                        if self.state.status[i] {
                            if secondary(ui, &format!("Stop {button_name}")) {
                                self.act(Action::StopService(i))
                            }
                        } else if secondary(ui, &format!("Start {button_name}")) {
                            self.act(Action::StartService(i))
                        }
                        ui.end_row();
                    }
                });
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.service_ready(1) && self.service_ready(2),
                    egui::Button::new("Open website ↗"),
                )
                .clicked()
            {
                self.open("http://127.0.0.1:8741")
            }
            if ui
                .add_enabled(
                    (0..3).all(|i| self.service_ready(i)),
                    egui::Button::new("Open phpMyAdmin ↗"),
                )
                .clicked()
            {
                self.open("http://127.0.0.1:8742")
            }
            small(
                ui,
                &format!("phpMyAdmin {}", self.component_version("phpMyAdmin")),
            );
        });
        if self.state.status[2] && !self.state.status[1] {
            desc(ui, "Start PHP-FPM to serve PHP pages.");
        } else if self.state.status[1] && self.state.status[2] && !self.state.status[0] {
            desc(
                ui,
                "Start MariaDB for phpMyAdmin and database-backed sites.",
            );
        }
    }
    fn databases(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            desc(
                ui,
                &format!("{} managed databases", self.state.databases.len()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary(ui, "Open backups ↗") {
                    self.open(&(self.state.root.clone() + "/backups"))
                }
            });
        });
        ui.add_space(5.0);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let path_width = (ui.available_width() - 270.0).max(180.0);
            ui.horizontal(|ui| {
                ui.add_sized([52.0, 30.0], egui::Label::new(R::new("Import").strong()));
                ui.add(
                    egui::TextEdit::singleline(&mut self.sql)
                        .hint_text("SQL backup file")
                        .desired_width(path_width)
                        .margin(Vec2::new(8.0, 7.0)),
                );
                if ui.button("Browse…").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("SQL backup", &["sql"])
                        .pick_file()
                    {
                        self.sql = p.display().to_string()
                    }
                }
                if ui
                    .add_enabled(
                        self.service_ready(0) && !self.sql.is_empty(),
                        egui::Button::new("Import SQL"),
                    )
                    .clicked()
                {
                    self.act(Action::Import(self.sql.clone()))
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.add_sized([52.0, 30.0], egui::Label::new(R::new("Backup").strong()));
                egui::ComboBox::from_id_salt("database")
                    .width(path_width + 82.0)
                    .selected_text(if self.selected.is_empty() {
                        "Select a database"
                    } else {
                        &self.selected
                    })
                    .show_ui(ui, |ui| {
                        for name in &self.state.databases {
                            ui.selectable_value(&mut self.selected, name.clone(), name);
                        }
                    });
                if ui
                    .add_enabled(
                        self.service_ready(0) && !self.selected.is_empty(),
                        egui::Button::new("Create backup"),
                    )
                    .clicked()
                {
                    self.act(Action::Backup(self.selected.clone()))
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.add_sized([52.0, 30.0], egui::Label::new(R::new("Restore").strong()));
                ui.add(
                    egui::TextEdit::singleline(&mut self.backup)
                        .hint_text("Backup folder")
                        .desired_width(path_width)
                        .margin(Vec2::new(8.0, 7.0)),
                );
                if ui.button("Browse…").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .set_directory(PathBuf::from(&self.state.root).join("backups"))
                        .pick_folder()
                    {
                        self.backup = p.display().to_string()
                    }
                }
                if ui
                    .add_enabled(
                        self.service_ready(0) && !self.backup.is_empty(),
                        egui::Button::new("Restore"),
                    )
                    .clicked()
                {
                    self.act(Action::Restore(self.backup.clone()))
                }
            });
        });
        ui.add_space(6.0);
        small(ui,"Import and restore create new sandboxes. Existing databases and active site files are preserved.");
        if !self.service_ready(0) {
            small(
                ui,
                "MariaDB must be Ready before database actions are enabled.",
            );
        }
    }
    fn sites(&mut self, ui: &mut egui::Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.strong(if self.webroot.is_empty() {
                    "DAMMP welcome page"
                } else {
                    "Custom PHP project"
                });
                small(ui, "127.0.0.1:8741");
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Public folder");
                let width = (ui.available_width() - 94.0).max(180.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.webroot)
                        .hint_text("Blank = welcome page")
                        .desired_width(width)
                        .margin(Vec2::new(8.0, 7.0)),
                );
                if ui.button("Browse…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.webroot = p.display().to_string()
                    }
                }
            });
            ui.horizontal(|ui| {
                if primary(ui, "Save site") {
                    self.act(Action::Root(self.webroot.clone()))
                }
                if secondary(ui, "Use welcome page") {
                    self.webroot.clear();
                }
            });
        });
        ui.add_space(6.0);
        small(
            ui,
            "Choose a project's public folder; Laravel routes fall back to index.php.",
        );
        small(
            ui,
            "Stop PHP and Caddy before saving. Existing XAMPP folders remain excluded.",
        );
    }
    fn activity(&mut self, ui: &mut egui::Ui, height: f32) {
        ui.horizontal_wrapped(|ui| {
            for (label, file) in [
                ("Manager", "manager.log"),
                ("Database", "mariadb.log"),
                ("PHP", "php-fpm.log"),
                ("Web server", "caddy.log"),
                ("Requests", "web-access.log"),
            ] {
                if secondary(ui, label) {
                    self.state.log.clear();
                    self.act(Action::Log(file.into()))
                }
            }
        });
        ui.add_space(10.0);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::both()
                .max_height((height - 132.0).max(80.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if self.state.log.is_empty() {
                        desc(ui, "Choose a service above to view its latest activity.");
                    } else {
                        ui.label(
                            R::new(&self.state.log)
                                .monospace()
                                .size(12.0)
                                .color(C::from_rgb(183, 204, 211)),
                        );
                    }
                });
        });
        ui.add_space(10.0);
        if secondary(ui, "Open log folder  ↗") {
            self.open(&(self.state.root.clone() + "/logs"))
        }
        small(
            ui,
            "Private logs · 5 MiB rotation · 3 archives · 7-day archive retention",
        );
    }
    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |cols| {
            card().show(&mut cols[0], |ui| {
                ui.set_width(ui.available_width());
                ui.strong("Components");
                egui::Grid::new("component-versions")
                    .spacing(Vec2::new(16.0, 4.0))
                    .show(ui, |ui| {
                        for name in ["PHP", "MariaDB", "Caddy", "phpMyAdmin"] {
                            ui.label(name);
                            ui.label(R::new(self.component_version(name)).color(MINT));
                            ui.end_row();
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.button("Refresh versions").clicked() {
                        self.act(Action::Versions)
                    }
                    if ui.button("Check updates").clicked() {
                        self.act(Action::Updates)
                    }
                });
                small(ui, "Uses Homebrew's cached catalog; updates are manual.");
                if !self.state.updates.is_empty() {
                    ui.add(
                        egui::Label::new(R::new(&self.state.updates).size(12.0).color(MUTED))
                            .truncate(),
                    )
                    .on_hover_text(&self.state.updates);
                }
            });
            card().show(&mut cols[1], |ui| {
                ui.set_width(ui.available_width());
                ui.strong("Database access");
                ui.horizontal(|ui| {
                    ui.label("Username");
                    ui.monospace("dillon_admin");
                });
                small(ui, "127.0.0.1:3307");
                ui.checkbox(&mut self.credentials, "Reveal password");
                if self.credentials {
                    let path = PathBuf::from(&self.state.root).join("config/credentials.json");
                    if let Ok(bytes) = std::fs::read(path) {
                        if let Ok(c) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                            let mut password =
                                c["admin_password"].as_str().unwrap_or("").to_owned();
                            field(ui, &mut password, "");
                            if ui.button("Copy password").clicked() {
                                ui.ctx().copy_text(password)
                            }
                        }
                    }
                }
            });
        });
        ui.add_space(7.0);
        ui.horizontal(|ui| {
            if secondary(ui, "Open data folder ↗") {
                self.open(&self.state.root.clone())
            }
            if ui
                .add_enabled(
                    !self.state.status.iter().any(|s| *s),
                    egui::Button::new("Repair configuration"),
                )
                .clicked()
            {
                self.act(Action::Setup)
            }
        });
        small(
            ui,
            "Loopback only · Owner-only files · No login service or automatic updates",
        );
    }
}
