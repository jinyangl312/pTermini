use crate::process::Task;
use crate::spec::{Form, PfindMode, Spec, TYPES, result_folder_command};
use eframe::egui::{
    self, Align, Button, Color32, Frame, Layout, RichText, ScrollArea, TextEdit, Ui,
};
use rfd::FileDialog;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const INK: Color32 = Color32::from_rgb(28, 36, 44);
const MUTED: Color32 = Color32::from_rgb(83, 94, 106);
const BLUE: Color32 = Color32::from_rgb(28, 88, 157);
const PALE: Color32 = Color32::from_rgb(247, 249, 251);
const RULE: Color32 = Color32::from_rgb(219, 225, 231);
const GREEN: Color32 = Color32::from_rgb(31, 102, 85);
const RED: Color32 = Color32::from_rgb(180, 38, 45);
const ERROR: Color32 = Color32::from_rgb(139, 30, 40);
const BODY: f32 = 15.0;
const SECTION: f32 = 18.0;
const TITLE: f32 = 22.0;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const EMAIL: &str = "jinyangli312@gmail.com";
const LIMIT: usize = 2000;
const LOG_DELAY: Duration = Duration::from_millis(250);

fn theme(ctx: &egui::Context) {
    let mut style = egui::Style {
        visuals: egui::Visuals::light(),
        ..Default::default()
    };
    for (kind, font) in &mut style.text_styles {
        font.size = if *kind == egui::TextStyle::Heading {
            TITLE
        } else {
            BODY
        };
    }
    style.visuals.override_text_color = Some(INK);
    style.visuals.text_cursor.blink = false;
    style.visuals.panel_fill = Color32::WHITE;
    style.visuals.window_fill = Color32::WHITE;
    let widgets = &mut style.visuals.widgets;
    widgets.inactive.bg_fill = Color32::WHITE;
    widgets.inactive.weak_bg_fill = Color32::WHITE;
    widgets.inactive.bg_stroke = egui::Stroke::new(1.0, RULE);
    widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, RULE);
    widgets.hovered.weak_bg_fill = PALE;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    ctx.set_theme(egui::Theme::Light);
    ctx.set_style_of(egui::Theme::Light, style);
    if let Some(root) = std::env::var_os("WINDIR") {
        use egui::FontFamily::{Monospace, Proportional};
        let directory = PathBuf::from(root).join("Fonts");
        let mut fonts = egui::FontDefinitions::default();
        for (file, families) in [
            ("msyh.ttc", vec![Proportional, Monospace]),
            ("segoeui.ttf", vec![Proportional]),
            ("consola.ttf", vec![Monospace]),
        ] {
            if let Ok(data) = std::fs::read(directory.join(file)) {
                fonts
                    .font_data
                    .insert(file.into(), egui::FontData::from_owned(data).into());
                for family in families {
                    fonts
                        .families
                        .entry(family)
                        .or_default()
                        .insert(0, file.into());
                }
            }
        }
        ctx.set_fonts(fonts);
    }
}

fn heading(title: &str) -> RichText {
    RichText::new(title).size(SECTION).strong()
}

fn group(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    Frame::new()
        .stroke(egui::Stroke::new(1.0, RULE))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui);
        });
}

fn right(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    ui.with_layout(Layout::right_to_left(Align::Center), contents);
}

fn browse(ui: &mut Ui, label: &str) -> bool {
    ui.add_sized([104.0, 30.0], Button::new(label).frame(true))
        .clicked()
}

enum Picker {
    File(&'static [&'static str]),
    Folder,
    Result,
}

fn field(ui: &mut Ui, label: &str, path: &mut String, hint: &str, picker: Picker) -> bool {
    let mut picked_path = false;
    let caption = ui
        .horizontal(|ui| {
            ui.set_height(30.0);
            let caption = ui.strong(label);
            right(ui, |ui| {
                let dialog = || FileDialog::new().set_title(label);
                let picked = match picker {
                    Picker::Result => {
                        if browse(ui, "Folder") {
                            dialog().pick_folder()
                        } else if browse(ui, ".spectra") {
                            dialog()
                                .add_filter("pFind results", &["spectra"])
                                .pick_file()
                        } else {
                            None
                        }
                    }
                    Picker::Folder if browse(ui, "Browse") => dialog().pick_folder(),
                    Picker::File(extensions) if browse(ui, "Browse") => dialog()
                        .add_filter(label, extensions)
                        .add_filter("All files", &["*"])
                        .pick_file(),
                    _ => None,
                };
                if let Some(selected) = picked {
                    *path = selected.display().to_string();
                    picked_path = true;
                }
            });
            caption
        })
        .inner;
    let input = TextEdit::singleline(path)
        .id_salt(label)
        .hint_text(hint)
        .desired_width(f32::INFINITY);
    let response = ui.add(input).labelled_by(caption.id);
    let changed = picked_path || response.changed();
    if !path.is_empty() {
        response.on_hover_text(path.as_str());
    }
    changed
}

fn spectra(ui: &mut Ui, paths: &mut String) {
    let caption = ui
        .horizontal(|ui| {
            ui.set_height(30.0);
            let count = paths.lines().filter(|line| !line.trim().is_empty()).count();
            let caption = ui.strong(format!("Spectra ({count})"));
            right(ui, |ui| {
                if browse(ui, "Add files")
                    && let Some(files) = FileDialog::new()
                        .set_title("Select spectra")
                        .add_filter("PF2 or RAW", &["pf2", "raw"])
                        .pick_files()
                {
                    for file in files {
                        let file = file.display().to_string();
                        if paths
                            .lines()
                            .any(|line| line.trim().trim_matches('"') == file)
                        {
                            continue;
                        }
                        if !paths.is_empty() && !paths.ends_with('\n') {
                            paths.push('\n');
                        }
                        paths.push_str(&file);
                    }
                }
                if count > 0 && ui.button("Clear").clicked() {
                    paths.clear();
                }
            });
            caption
        })
        .inner;
    ScrollArea::vertical()
        .id_salt("spectra-list")
        .max_height(96.0)
        .show(ui, |ui| {
            ui.add(
                TextEdit::multiline(paths)
                    .id_salt("spectra")
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("One PF2 or RAW path per line"),
            )
            .labelled_by(caption.id);
        });
}

fn condition(ui: &mut Ui, value: &mut bool, all: bool, available: bool, label: &str, tip: &str) {
    let mut selected = available && (all || *value);
    if ui
        .add_enabled(available && !all, egui::Checkbox::new(&mut selected, label))
        .on_hover_text(tip)
        .on_disabled_hover_text(if available {
            "Clear No filter to edit conditions."
        } else {
            "Select a linker first."
        })
        .changed()
    {
        *value = selected;
    }
}

fn filters(ui: &mut Ui, form: &mut Form) {
    ui.separator();
    ui.strong("Filter for new terminal")
        .on_hover_text("Any selected condition is enough. A qualifying C-terminal cut also gives a downstream N-terminus.");
    ui.columns(2, |columns| {
        let has_linker = form.has_linker();
        condition(&mut columns[0], &mut form.scans, form.all, true, "Spectra ≥ 2",
            "At least two distinct scans for the same protein and cut, for either N- or C-terminal evidence.");
        condition(&mut columns[1], &mut form.near, form.all, true, "Start position ≤ 60 aa",
            "Direct N-terminal evidence only: the start is within the first 60 residues (1-based).");
        condition(&mut columns[0], &mut form.with_mono, form.all, has_linker, "With mono/loop",
            "A mono- or loop-link anywhere on the peptide qualifies either type of cut, even with one scan.");
        columns[1].checkbox(&mut form.all, "No filter")
            .on_hover_text("Keep all eligible N- and C-termini. Uncheck to restore your conditions.");
    });
}

fn linker_picker(
    ui: &mut Ui,
    form: &mut Form,
    previous: &Form,
    list: &mut Result<Vec<String>, String>,
) {
    let existing = form.pfind() == PfindMode::Existing;
    let hint = if existing {
        "Select or paste an xlink.ini path"
    } else {
        "Default: bin/xlink.ini"
    };
    let changed = field(
        ui,
        "Load xlink.ini from (optional)",
        &mut form.ini,
        hint,
        Picker::File(&["ini"]),
    );
    if changed || form.pfind() != previous.pfind() {
        *list = form.load_linkers(false);
    } else if ui.is_enabled()
        && ui
            .ctx()
            .input(|input| input.events.contains(&egui::Event::WindowFocused(true)))
    {
        *list = form.load_linkers(true);
    }
    let mut choice = None;
    ui.horizontal(|ui| {
        ui.set_height(30.0);
        ui.strong("Linker:");
        let names = match list {
            Ok(names) if names.is_empty() => {
                let prompt = if existing {
                    "Choose an INI file to enable mono/loop."
                } else {
                    "Choose an INI file or pFind bin folder."
                };
                ui.label(RichText::new(prompt).color(MUTED));
                return;
            }
            Ok(names) => names,
            Err(error) => {
                ui.add(egui::Label::new(RichText::new(error.as_str()).color(ERROR)).truncate())
                    .on_hover_text(error.as_str());
                return;
            }
        };
        let selected = if form.linker.is_empty() {
            "Select a linker"
        } else {
            &form.linker
        };
        let select = ui
            .add_sized(
                [ui.available_width(), 30.0],
                Button::new(selected).truncate(),
            )
            .on_hover_text(format!("Choose linker: {selected}"));
        egui::Popup::menu(&select)
            .width(select.rect.width())
            .show(|ui| {
                ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    if ui.radio(form.linker.is_empty(), "None").clicked() {
                        choice = Some(String::new());
                        ui.close();
                    }
                    for name in names.iter() {
                        if ui.radio(form.linker == *name, name).clicked() {
                            choice = Some(name.clone());
                            ui.close();
                        }
                    }
                });
            });
    });
    if let Some(name) = choice {
        *list = form.select_linker(&name);
    }
}

const CHECKING_FASTA: &str = "Checking UniProt and original target FASTA";

fn batch_progress(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("Fetching UniProt batch ") else {
        return false;
    };
    let (counts, detail) = rest.split_once(' ').unwrap_or((rest, ""));
    let Some((index, total)) = counts.split_once('/') else {
        return false;
    };
    let (Ok(index), Ok(total)) = (index.parse::<usize>(), total.parse::<usize>()) else {
        return false;
    };
    total > 0
        && index <= total
        && (matches!(detail, "" | "..." | "…" | "from rest.uniprot.org")
            || detail
                .strip_prefix("from rest.uniprot.org (")
                .and_then(|count| count.strip_suffix(" accessions)"))
                .is_some_and(|count| count.parse::<usize>().is_ok()))
}

fn push_log(lines: &mut VecDeque<String>, text: String) -> bool {
    if batch_progress(&text)
        && let Some(row) = lines
            .iter_mut()
            .rev()
            .find(|line| line.as_str() == CHECKING_FASTA || batch_progress(line))
    {
        *row = text;
        return false;
    }
    let dropped = lines.len() >= LIMIT;
    if dropped {
        lines.pop_front();
    }
    lines.push_back(text);
    dropped
}

#[derive(Default)]
struct LogBatch {
    lines: VecDeque<String>,
    dropped: bool,
}

fn minimized(ctx: &egui::Context) -> bool {
    ctx.input(|input| input.viewport().minimized == Some(true))
}

fn queue_line(ctx: &egui::Context, inbox: &Mutex<LogBatch>, text: String) {
    let first = {
        let mut batch = inbox.lock().unwrap();
        let first = batch.lines.is_empty();
        batch.dropped |= push_log(&mut batch.lines, text);
        first
    };
    if first && !minimized(ctx) {
        ctx.request_repaint_after(LOG_DELAY);
    }
}

pub struct App {
    form: Form,
    linker_list: Result<Vec<String>, String>,
    task: Option<Task>,
    pending: Option<Spec>,
    state: (&'static str, Color32),
    start: Option<Instant>,
    elapsed: Duration,
    inbox: Arc<Mutex<LogBatch>>,
    log: VecDeque<String>,
    dropped: bool,
    target: Option<PathBuf>,
    note: String,
    confirm: bool,
    about: bool,
    icon: egui::TextureHandle,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        theme(ctx);
        let data = crate::icon();
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [data.width as usize, data.height as usize],
            &data.rgba,
        );
        Self {
            form: Form::default(),
            linker_list: Ok(Vec::new()),
            task: None,
            pending: None,
            state: ("Ready", MUTED),
            start: None,
            elapsed: Duration::ZERO,
            inbox: Arc::default(),
            log: VecDeque::new(),
            dropped: false,
            target: None,
            note: String::new(),
            confirm: false,
            about: false,
            icon: ctx.load_texture("09D", image, egui::TextureOptions::LINEAR),
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        let form = &mut self.form;
        let previous = form.clone();
        group(ui, |ui| {
            ui.label(heading("General"));
            field(
                ui,
                "UniProt FASTA",
                &mut form.fasta,
                "Select or paste a FASTA path",
                Picker::File(&["fasta", "fa", "faa"]),
            );
        });
        group(ui, |ui| {
            ui.label(heading("UniProt Annotation"));
            ui.strong("Peptide Type");
            ui.horizontal(|ui| {
                for (flag, name) in form.types.iter_mut().zip(TYPES) {
                    ui.checkbox(flag, name);
                }
            });
        });
        group(ui, |ui| {
            ui.label(heading("pFind Annotation"));
            let mut mode = form.pfind();
            ui.horizontal(|ui| {
                ui.radio_value(&mut mode, PfindMode::Existing, "Existing results");
                ui.radio_value(&mut mode, PfindMode::Search, "New search");
                ui.radio_value(&mut mode, PfindMode::Skip, "Skip pFind")
                    .on_hover_text("Use UniProt annotations only.");
            });
            form.set_pfind(mode);
            if mode != PfindMode::Skip {
                linker_picker(ui, form, &previous, &mut self.linker_list);
                if mode == PfindMode::Search {
                    if field(
                        ui,
                        "pFind bin folder",
                        &mut form.bin,
                        "Select the bin folder",
                        Picker::Folder,
                    ) && form.uses_bin_ini()
                    {
                        self.linker_list = form.load_linkers(false);
                        ui.ctx().request_repaint();
                    }
                    spectra(ui, &mut form.spectra);
                    let forced = form.mono_filter();
                    let mut add = form.needs_linker();
                    if ui
                        .add_enabled(
                            form.has_linker() && !forced,
                            egui::Checkbox::new(&mut add, "Add mono/loop modifications"),
                        )
                        .on_hover_text(
                            "Search for mono/loop modifications without changing the filter.",
                        )
                        .on_disabled_hover_text(if forced {
                            "Required by With mono/loop."
                        } else {
                            "Select a linker first."
                        })
                        .changed()
                    {
                        form.add_mono = add;
                    }
                } else {
                    field(
                        ui,
                        "pFind result",
                        &mut form.result,
                        "Folder or .spectra file",
                        Picker::Result,
                    );
                }
                filters(ui, form);
                if previous.all && !form.all && form.has_linker() {
                    self.linker_list = form.load_linkers(true);
                }
                if mode != previous.pfind() {
                    ui.scroll_to_cursor(Some(Align::BOTTOM));
                }
            }
        });
        if previous != *form {
            self.note.clear();
            self.target = None;
            self.state = ("Ready", MUTED);
            self.start = None;
            ui.ctx().request_repaint();
        }
    }

    fn push(&mut self, text: String) {
        self.dropped |= push_log(&mut self.log, text);
    }

    fn drain_log(&mut self) {
        let batch = std::mem::take(&mut *self.inbox.lock().unwrap());
        if batch.dropped || self.log.is_empty() {
            self.log = batch.lines;
            self.dropped |= batch.dropped;
        } else {
            for text in batch.lines {
                self.push(text);
            }
        }
    }

    fn run(&mut self, ctx: &egui::Context) {
        self.target = None;
        self.start = None;
        self.note.clear();
        self.log.clear();
        self.dropped = false;
        match self.form.validate() {
            Ok(spec) if spec.missing_json.is_some() => {
                self.state = ("Ready", MUTED);
                self.pending = Some(spec);
            }
            Ok(spec) => self.launch(ctx, spec),
            Err(error) => {
                if self.form.has_linker() {
                    self.linker_list = self.form.load_linkers(true);
                }
                self.note = error;
                self.state = ("Check settings", ERROR);
            }
        }
    }

    fn launch(&mut self, ctx: &egui::Context, spec: Spec) {
        self.inbox = Arc::default();
        let inbox = Arc::clone(&self.inbox);
        let log_ctx = ctx.clone();
        let done_ctx = ctx.clone();
        let start = Instant::now();
        match Task::spawn(
            spec,
            move |text| queue_line(&log_ctx, &inbox, text),
            move || done_ctx.request_repaint(),
        ) {
            Ok(task) => {
                self.task = Some(task);
                self.state = ("Running", BLUE);
                self.start = Some(start);
                self.elapsed = Duration::ZERO;
            }
            Err(error) => self.fail(error),
        }
    }

    fn fail(&mut self, error: String) {
        self.state = ("Failed", ERROR);
        self.note.clone_from(&error);
        self.push(error);
    }

    fn actions(&mut self, ui: &mut Ui) {
        if !self.note.is_empty() {
            ScrollArea::vertical()
                .id_salt("notice")
                .max_height(40.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.label(RichText::new(&self.note).color(ERROR));
                });
        }
        let (text, color, enabled) = match &self.task {
            Some(task) if task.stopping => ("Stopping…", RED, false),
            Some(_) => ("Stop build", RED, true),
            None => ("Start", BLUE, self.pending.is_none()),
        };
        let action = Button::new((
            egui::Atom::grow(),
            heading(text).color(Color32::WHITE),
            egui::Atom::grow(),
        ))
        .fill(color)
        .min_size(egui::vec2(ui.available_width(), 44.0));
        if ui.add_enabled(enabled, action).clicked() {
            if self.task.is_some() {
                self.confirm = true;
            } else {
                self.run(ui.ctx());
            }
            ui.ctx().request_repaint();
        }
    }

    fn console(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            ui.label(heading("Run log"));
            ui.label(RichText::new(self.state.0).color(self.state.1));
            if self.task.is_none() && self.start.is_some() {
                let secs = self.elapsed.as_secs();
                ui.label(RichText::new(format!("{:02}:{:02}", secs / 60, secs % 60)).color(MUTED));
            }
            right(ui, |ui| {
                if ui
                    .add_enabled(!self.log.is_empty(), Button::new("Export log"))
                    .on_hover_text("Save the retained log as UTF-8")
                    .clicked()
                    && let Some(path) = FileDialog::new()
                        .set_title("Export log")
                        .set_file_name("pTermini.log")
                        .add_filter("Log files", &["log", "txt"])
                        .save_file()
                    && let Err(error) = std::fs::write(
                        path,
                        self.log.iter().cloned().collect::<Vec<_>>().join("\n"),
                    )
                {
                    self.note = format!("Could not export log: {error}");
                }
            });
        });
        ui.add_space(9.0);
        Frame::new()
            .fill(PALE)
            .stroke(egui::Stroke::new(1.0, RULE))
            .corner_radius(5)
            .inner_margin(12)
            .show(ui, |ui| {
                if self.dropped {
                    ui.label(RichText::new(format!("Last {LIMIT} lines")).color(MUTED));
                }
                ui.spacing_mut().item_spacing.y = 2.0;
                let height = ui.text_style_height(&egui::TextStyle::Monospace);
                ScrollArea::both()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show_rows(ui, height, self.log.len(), |ui, rows| {
                        for index in rows {
                            ui.add(
                                egui::Label::new(RichText::new(&self.log[index]).monospace())
                                    .extend(),
                            );
                        }
                    });
            });
    }

    fn output(&mut self, ui: &mut Ui) {
        let current = self.target.as_ref().filter(|path| path.is_file());
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            ui.strong("Output FASTA");
            right(ui, |ui| {
                if ui
                    .add_enabled(current.is_some(), Button::new("Open result folder"))
                    .clicked()
                    && let Some(path) = current
                    && let Err(error) = result_folder_command(path).and_then(|mut command| {
                        command
                            .spawn()
                            .map_err(|error| format!("Cannot open result folder: {error}"))
                    })
                {
                    self.note = error;
                }
            });
        });
        if let Some(path) = current {
            let path = path.display().to_string();
            ui.add(egui::Label::new(RichText::new(&path).color(MUTED)).truncate())
                .on_hover_text(path);
        } else {
            ui.label("");
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(json) = self
            .pending
            .as_ref()
            .and_then(|spec| spec.missing_json.as_ref())
        {
            let modal = egui::Modal::new(egui::Id::unique("annotations")).show(ctx, |ui| {
                ui.set_width(440.0);
                ui.heading("Fetch annotations from UniProt?");
                ui.label("Only public accession IDs will be sent to UniProt. No protein sequences will be sent.");
                ui.add_space(4.0);
                ui.label("To work offline, place this file next to the FASTA or choose another local JSON file:");
                ui.add(egui::Label::new(RichText::new(json.file_name().unwrap().to_string_lossy()).strong()).truncate())
                    .on_hover_text(json.display().to_string());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let local = ui.button("Use local JSON…").clicked();
                    let mut fetch = false;
                    right(ui, |ui| {
                        fetch = ui.add(Button::new(RichText::new("Fetch and start").color(Color32::WHITE)).fill(BLUE)).clicked();
                        if ui.button("Cancel").clicked() {
                            ui.close();
                        }
                    });
                    (local, fetch)
                }).inner
            });
            let (local, fetch) = modal.inner;
            if modal.should_close() {
                self.pending = None;
            } else if fetch {
                let spec = self.pending.take().unwrap();
                self.launch(ctx, spec.fetch());
            } else if local
                && let Some(file) = FileDialog::new()
                    .set_title("Use local UniProt JSON and start")
                    .add_filter("UniProt JSON", &["json"])
                    .pick_file()
            {
                match self.pending.take().unwrap().local(file) {
                    Ok(spec) => self.launch(ctx, spec),
                    Err(error) => self.fail(error),
                }
            }
        }
        if self.confirm
            && let Some(task) = self.task.as_mut()
        {
            let modal = egui::Modal::new(egui::Id::unique("stop-build")).show(ctx, |ui| {
                ui.set_max_width(390.0);
                ui.heading("Stop this build?");
                ui.label("Only this task and its workers will stop. Partial files may remain.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Keep running").clicked() {
                        ui.close();
                    }
                    if ui
                        .add(Button::new(RichText::new("Stop now").color(Color32::WHITE)).fill(RED))
                        .clicked()
                    {
                        match task.stop() {
                            Ok(()) => self.state = ("Stopping", RED),
                            Err(error) => self.note = format!("Cannot stop task: {error}"),
                        }
                        ui.close();
                    }
                });
            });
            if modal.should_close() {
                self.confirm = false;
            }
        }
        if self.about {
            let modal = egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
                ui.set_width(360.0);
                ui.horizontal(|ui| {
                    ui.label("About");
                    right(ui, |ui| {
                        if ui.button("Close").clicked() {
                            ui.close();
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Image::new(&self.icon)
                            .fit_to_exact_size(egui::vec2(64.0, 64.0))
                            .alt_text("pTermini"),
                    );
                    ui.vertical(|ui| {
                        ui.strong("pTermini");
                        ui.label(format!("Version: {VERSION}"));
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.strong("Support & Feedback: ");
                    if ui
                        .link(RichText::new(EMAIL).underline())
                        .on_hover_text("Copy email")
                        .clicked()
                    {
                        ui.ctx().copy_text(EMAIL.to_owned());
                    }
                });
            });
            if modal.should_close() {
                self.about = false;
            }
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [1.0; 4]
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let Some(task) = &self.task else {
            return;
        };
        let start = self.start.unwrap();
        let (ended, result) = match task.finished.try_recv() {
            Ok(finished) => finished,
            Err(TryRecvError::Empty) => {
                if !minimized(ctx) {
                    self.drain_log();
                }
                return;
            }
            Err(TryRecvError::Disconnected) => (
                Instant::now(),
                Err(std::io::Error::other("Task disconnected")),
            ),
        };
        self.elapsed = ended.saturating_duration_since(start);
        self.drain_log();
        let task = self.task.take().unwrap();
        self.confirm = false;
        if task.stopping {
            self.state = ("Stopped", MUTED);
            self.push("Build stopped. Partial files may remain.".into());
        } else {
            match result {
                Ok(target) => {
                    self.state = ("Completed", GREEN);
                    self.target = Some(target);
                }
                Err(error) => self.fail(error.to_string()),
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let dialog_open = self.confirm || self.about || self.pending.is_some();
        let panel = Frame::new()
            .fill(Color32::WHITE)
            .inner_margin(egui::Margin::symmetric(20, 14));
        let strip = Frame::new().fill(PALE);
        egui::Panel::top("header")
            .frame(strip.inner_margin(egui::Margin::symmetric(16, 9)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("pTermini").size(TITLE).strong());
                    right(ui, |ui| {
                        if ui.button("About").clicked() {
                            self.about = true;
                        }
                    });
                });
            });
        egui::Panel::bottom("version")
            .resizable(false)
            .frame(
                strip
                    .stroke(egui::Stroke::new(1.0, RULE))
                    .inner_margin(egui::Margin::symmetric(16, 6)),
            )
            .show(ui, |ui| {
                ui.label(RichText::new(format!("Version {VERSION}")).color(MUTED));
            });
        egui::Panel::left("setup")
            .resizable(false)
            .exact_size(410.0)
            .frame(panel)
            .show(ui, |ui| {
                egui::Panel::bottom("actions")
                    .resizable(false)
                    .frame(Frame::NONE)
                    .show(ui, |ui| self.actions(ui));
                ScrollArea::vertical()
                    .id_salt("settings")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_enabled_ui(self.task.is_none() && self.pending.is_none(), |ui| {
                            self.settings(ui)
                        });
                    });
            });
        egui::Panel::bottom("output")
            .resizable(false)
            .frame(panel)
            .show(ui, |ui| self.output(ui));
        egui::CentralPanel::default()
            .frame(panel)
            .show(ui, |ui| self.console(ui));
        if dialog_open {
            self.dialogs(ui.ctx());
        }
        if dialog_open != (self.confirm || self.about || self.pending.is_some()) {
            ui.ctx().request_repaint();
        }
    }
}
