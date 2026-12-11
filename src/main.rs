mod catalog;
mod scan;

use catalog::{Impact, Recommendation};
use eframe::egui;
use egui::{Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Id, Margin, Rect, RichText, Sense, Stroke, StrokeKind, TextStyle, Vec2};
use scan::{Entry, SourceKind};
use std::sync::mpsc;
use std::time::Duration;

// Tokens (framed-sheet): marco tintado claro, hoja blanca, un solo acento.
const GROUND: Color32 = Color32::from_rgb(0xF9, 0xFB, 0xFC);
const SURFACE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const RAISED: Color32 = Color32::from_rgb(0xF4, 0xF6, 0xF8);
const ACTIVE_BG: Color32 = Color32::from_rgb(0xEB, 0xED, 0xEE);
const BORDER: Color32 = Color32::from_rgb(0xE8, 0xEA, 0xEC);
const RULE: Color32 = Color32::from_rgb(0xF0, 0xF1, 0xF2);
const CONTROL: Color32 = Color32::from_rgb(0xCD, 0xCE, 0xD1);
const INK: Color32 = Color32::from_rgb(0x13, 0x14, 0x16);
const MUTED: Color32 = Color32::from_rgb(0x5D, 0x5F, 0x60);
const FAINT: Color32 = Color32::from_rgb(0x8A, 0x8D, 0x8F);
const ACCENT: Color32 = Color32::from_rgb(0x1B, 0x6C, 0x80);
const POS: Color32 = Color32::from_rgb(0x1E, 0x7B, 0x4F);
const NEG: Color32 = Color32::from_rgb(0xC4, 0x24, 0x2A);
const WARN: Color32 = Color32::from_rgb(0xAE, 0x6F, 0x0C);
// Pasteles semánticos (solo para datos/estado, nunca para el chrome)
const PILL_GREEN_BG: Color32 = Color32::from_rgb(0xED, 0xF3, 0xEC);
const PILL_GREEN_TX: Color32 = Color32::from_rgb(0x34, 0x65, 0x38);
const PILL_AMBER_BG: Color32 = Color32::from_rgb(0xFB, 0xF3, 0xDB);
const PILL_AMBER_TX: Color32 = Color32::from_rgb(0x85, 0x5D, 0x00);
const PILL_RED_BG: Color32 = Color32::from_rgb(0xFD, 0xEB, 0xEC);
const PILL_RED_TX: Color32 = Color32::from_rgb(0x9F, 0x2F, 0x2D);
const PILL_GREY_BG: Color32 = Color32::from_rgb(0xEB, 0xED, 0xEE);
const PILL_GREY_TX: Color32 = Color32::from_rgb(0x35, 0x37, 0x36);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab { Resumen, Aplicaciones, Servicios, Tareas, Desactivados }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter { Todas, Seguras, Terceros, AltoImpacto }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort { Nombre, Impacto }

struct App {
    entries: Vec<Entry>,
    scanning: bool,
    rx: Option<mpsc::Receiver<Vec<Entry>>>,
    tab: Tab,
    search: String,
    filter: Filter,
    sort: Sort,
    expanded: Option<String>,
    confirm_disable: Option<usize>,
    pending_bulk: bool,
    status: Option<(String, bool)>, // (mensaje, es_error)
    admin: bool,
    show_ms_services: bool,
    ctx: egui::Context,
}

fn configure_theme(ctx: &egui::Context) {
    // Fuente por defecto del sistema (Segoe UI en Windows): cero descarga, cero peso extra.
    let _ = FontDefinitions::default();

    let mut ts = egui::Style::default().text_styles.clone();
    ts.insert(TextStyle::Heading, egui::FontId::new(22.0, FontFamily::Proportional));
    ts.insert(TextStyle::Body, egui::FontId::new(14.0, FontFamily::Proportional));
    ts.insert(TextStyle::Button, egui::FontId::new(13.0, FontFamily::Proportional));
    ts.insert(TextStyle::Small, egui::FontId::new(12.0, FontFamily::Proportional));
    ts.insert(TextStyle::Monospace, egui::FontId::new(11.5, FontFamily::Monospace));
    let mut style = egui::Style::default();
    style.text_styles = ts;
    style.spacing.item_spacing = Vec2::new(12.0, 10.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.visuals = egui::Visuals::light();
    let v = &mut style.visuals;
    v.panel_fill = GROUND;
    v.window_fill = SURFACE;
    v.override_text_color = Some(INK);
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, SURFACE);
    v.widgets.inactive.bg_fill = SURFACE;
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.inactive.corner_radius = CornerRadius::same(6);
    v.widgets.hovered.bg_fill = RAISED;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.hovered.corner_radius = CornerRadius::same(6);
    v.widgets.active.bg_fill = ACTIVE_BG;
    v.widgets.active.bg_stroke = Stroke::new(1.0, CONTROL);
    v.widgets.active.corner_radius = CornerRadius::same(6);
    v.widgets.open.bg_fill = ACTIVE_BG;
    v.widgets.open.corner_radius = CornerRadius::same(6);
    v.hyperlink_color = ACCENT;
    ctx.set_style(style);
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_theme(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(scan::scan_all());
        });
        App {
            entries: Vec::new(),
            scanning: true,
            rx: Some(rx),
            tab: Tab::Resumen,
            search: String::new(),
            filter: Filter::Todas,
            sort: Sort::Nombre,
            expanded: None,
            confirm_disable: None,
            pending_bulk: false,
            status: None,
            admin: scan::is_admin(),
            show_ms_services: false,
            ctx: cc.egui_ctx.clone(),
        }
    }

    fn refresh(&mut self) {
        if self.scanning { return; }
        self.scanning = true;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(scan::scan_all()); });
    }

    fn poll_scan(&mut self) {
        if !self.scanning { return; }
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(entries) => {
                    self.entries = entries;
                    self.scanning = false;
                    self.rx = None;
                    self.status = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.ctx.request_repaint_after(Duration::from_millis(200));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.scanning = false;
                    self.rx = None;
                }
            }
        }
    }

    fn request_toggle(&mut self, idx: usize, enable: bool) {
        if idx >= self.entries.len() { return; }
        if !enable {
            let e = &self.entries[idx];
            if e.explanation.protected || e.impact() == Impact::Alto || e.kind == SourceKind::Service {
                self.confirm_disable = Some(idx);
                return;
            }
        }
        self.apply_toggle(idx, enable);
    }

    fn apply_toggle(&mut self, idx: usize, enable: bool) {
        let entry = self.entries[idx].clone();
        match scan::set_enabled(&entry, enable) {
            Ok(msg) => {
                self.entries[idx].enabled = enable;
                self.status = Some((msg, false));
            }
            Err(e) => {
                let hint = if !self.admin && matches!(entry.kind, SourceKind::RegistryMachine | SourceKind::Service | SourceKind::StartupFolderMachine) {
                    " Prueba con «Reiniciar como administrador» (abajo a la izquierda)."
                } else { "" };
                self.status = Some((format!("{e}{hint}"), true));
            }
        }
        self.confirm_disable = None;
    }

    fn apply_bulk(&mut self) {
        let idxs: Vec<usize> = self.entries.iter().enumerate()
            .filter(|(_, e)| e.enabled && e.safe_to_disable() && !e.explanation.protected)
            .map(|(i, _)| i)
            .collect();
        let mut ok = 0usize;
        let mut fail = 0usize;
        for idx in idxs {
            let entry = self.entries[idx].clone();
            match scan::set_enabled(&entry, false) {
                Ok(_) => {
                    self.entries[idx].enabled = false;
                    ok += 1;
                }
                Err(_) => fail += 1,
            }
        }
        self.pending_bulk = false;
        let extra = if fail > 0 { format!("; {fail} no se pudieron apagar (pueden necesitar administrador)") } else { String::new() };
        self.status = Some((
            format!("{ok} entradas apagadas del inicio{extra}. Puedes revertirlas en «Desactivados»."),
            fail > 0,
        ));
    }

    fn matches(&self, e: &Entry) -> bool {
        match self.filter {
            Filter::Todas => {}
            Filter::Seguras => if !e.safe_to_disable() { return false; }
            Filter::Terceros => if !e.third_party() { return false; }
            Filter::AltoImpacto => if e.impact() != Impact::Alto { return false; }
        }
        let q = self.search.trim().to_lowercase();
        if q.is_empty() { return true; }
        format!("{} {} {}", e.name, e.command, e.explanation.what)
            .to_lowercase()
            .contains(&q)
    }

    fn sorted_indices(&self, mut idxs: Vec<usize>) -> Vec<usize> {
        match self.sort {
            Sort::Nombre => idxs.sort_by(|&a, &b| self.entries[a].name.to_lowercase().cmp(&self.entries[b].name.to_lowercase())),
            Sort::Impacto => idxs.sort_by(|&a, &b| {
                self.entries[b].impact().rank().cmp(&self.entries[a].impact().rank())
                    .then(self.entries[a].name.to_lowercase().cmp(&self.entries[b].name.to_lowercase()))
            }),
        }
        idxs
    }
}

// ------------------------------------------------------------------ dibujo
fn pill(ui: &mut egui::Ui, text: &str, bg: Color32, tx: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin { left: 8, right: 8, top: 2, bottom: 2 })
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(tx));
        });
}

fn impact_pill(ui: &mut egui::Ui, impact: Impact) {
    let (bg, tx) = match impact {
        Impact::Bajo => (PILL_GREEN_BG, PILL_GREEN_TX),
        Impact::Medio => (PILL_AMBER_BG, PILL_AMBER_TX),
        Impact::Alto => (PILL_RED_BG, PILL_RED_TX),
    };
    pill(ui, impact.label(), bg, tx);
}

/// Interruptor propio: 38×22, pastilla + círculo. Sin librerías.
fn toggle_switch(ui: &mut egui::Ui, on: bool, protected: bool) -> bool {
    let size = Vec2::new(38.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if protected && on {
        resp.clone().on_hover_text("Protegido por Arranque: es del sistema o de seguridad y no se puede apagar desde aquí.");
    } else if on {
        resp.clone().on_hover_text("Encendido al iniciar. Pulsa para que ya no se encienda con Windows.");
    } else {
        resp.clone().on_hover_text("Apagado. Pulsa para que vuelva a encenderse con Windows.");
    }
    let fill = if protected && on { FAINT } else if on { ACCENT } else { CONTROL };
    let r = Rect::from_min_size(rect.min, size);
    ui.painter().rect_filled(r, CornerRadius::same(11), fill);
    let cx = if on { r.max.x - 11.0 } else { r.min.x + 11.0 };
    let cy = r.center().y;
    let c = egui::Pos2::new(cx, cy);
    ui.painter().circle_filled(c, 8.0, SURFACE);
    resp.clicked()
}

fn nav_row(ui: &mut egui::Ui, label: &str, count: Option<usize>, active: bool) -> bool {
    let width = ui.available_width();
    let height = 36.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let text_color = if active { INK } else { MUTED };
    if active {
        ui.painter().rect_filled(rect, CornerRadius::same(8), ACTIVE_BG);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), RAISED);
    }
    let inner = rect.shrink2(Vec2::new(12.0, 0.0));
    ui.painter().text(
        egui::pos2(inner.left(), inner.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::new(14.0, FontFamily::Proportional),
        text_color,
    );
    if let Some(n) = count {
        ui.painter().text(
            egui::pos2(inner.right(), inner.center().y),
            egui::Align2::RIGHT_CENTER,
            format!("{n}"),
            egui::FontId::new(12.0, FontFamily::Proportional),
            FAINT,
        );
    }
    resp.clicked()
}

fn section_heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).size(13.0).strong().color(MUTED));
    ui.add_space(2.0);
}

impl App {
    fn entry_row(&mut self, ui: &mut egui::Ui, idx: usize) {
        let e = self.entries[idx].clone();
        let expanded = self.expanded.as_deref() == Some(e.id.as_str());

        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, RULE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 10 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let clicked = toggle_switch(ui, e.enabled, e.explanation.protected);
                    if clicked && e.explanation.protected {
                        self.status = Some((format!("«{}» está protegido: es un servicio central de Windows y apagarlo puede romper el sistema. Por eso Arranque no lo cambia.", e.name), true));
                    } else if clicked {
                        self.request_toggle(idx, !e.enabled);
                    }
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 92.0);
                        ui.horizontal(|ui| {
                            let name_color = if e.enabled { INK } else { MUTED };
                            ui.add(
                                egui::Label::new(RichText::new(&e.name).size(14.0).strong().color(name_color))
                                    .wrap_mode(egui::TextWrapMode::Truncate),
                            );
                            impact_pill(ui, e.impact());
                            if e.explanation.recommendation == Recommendation::Seguro {
                                pill(ui, "Seguro desactivar", PILL_GREEN_BG, PILL_GREEN_TX);
                            }
                        });
                        ui.add(
                            egui::Label::new(RichText::new(&e.explanation.what).size(12.5).color(MUTED))
                                .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(truncate(&e.command, 110))
                                    .font(egui::FontId::new(11.0, FontFamily::Monospace))
                                    .color(FAINT),
                            )
                            .wrap_mode(egui::TextWrapMode::Truncate),
                        );
                    });
                    let detail_label = if expanded { "Ocultar" } else { "Detalles" };
                    if ui.button(detail_label).clicked() {
                        self.expanded = if expanded { None } else { Some(e.id.clone()) };
                    }
                });

                if expanded {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                    egui::Grid::new(Id::new(format!("detail-{}", e.id)))
                        .num_columns(2)
                        .spacing(Vec2::new(16.0, 8.0))
                        .show(ui, |ui| {
                            detail_cell(ui, "Qué es", &e.explanation.what, false);
                            detail_cell(ui, "Si lo desactivas", &e.explanation.if_disabled, false);
                            detail_cell(ui, "Recomendación", e.explanation.recommendation.label(), false);
                            detail_cell(ui, "Origen", e.kind.label(), false);
                            detail_cell(ui, "Comando", &e.command, true);
                        });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button("Abrir ubicación en el Explorador").clicked() {
                            scan::open_location(&e.command);
                        }
                        if e.enabled && !e.explanation.protected {
                            if ui.button("Que no se encienda con Windows").clicked() {
                                self.request_toggle(idx, false);
                            }
                        }
                        if !e.enabled {
                            if ui.button("Que vuelva a encenderse").clicked() {
                                self.request_toggle(idx, true);
                            }
                        }
                    });
                }
            });
    }

    fn list_of(&mut self, ui: &mut egui::Ui, mut idxs: Vec<usize>) {
        idxs = self.sorted_indices(idxs);
        if idxs.is_empty() {
            ui.add_space(18.0);
            ui.label(RichText::new("Nada que mostrar con esta búsqueda.").size(14.0).color(MUTED));
            return;
        }
        for idx in idxs {
            self.entry_row(ui, idx);
            ui.add_space(2.0);
        }
    }

    fn grouped_list(&mut self, ui: &mut egui::Ui, kinds: &[SourceKind]) {
        let mut any = false;
        for &kind in kinds {
            let idxs: Vec<usize> = self.entries.iter().enumerate()
                .filter(|(_, e)| e.kind == kind && self.matches(e))
                .map(|(i, _)| i)
                .collect();
            if idxs.is_empty() { continue; }
            any = true;
            section_heading(ui, kind.label());
            let n = idxs.len();
            self.list_of(ui, idxs);
            let _ = n;
        }
        if !any {
            ui.add_space(18.0);
            ui.label(RichText::new("Nada coincide con la búsqueda.").size(14.0).color(MUTED));
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, count: usize) {
        ui.horizontal(|ui| {
            for (f, label) in [
                (Filter::Todas, "Todas"),
                (Filter::Seguras, "Seguras de desactivar"),
                (Filter::Terceros, "De terceros"),
                (Filter::AltoImpacto, "Impacto alto"),
            ] {
                let selected = self.filter == f;
                let resp = ui.selectable_label(selected, label);
                if resp.clicked() { self.filter = f; }
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                egui::ComboBox::from_id_salt("sortcombo")
                    .selected_text(match self.sort { Sort::Nombre => "Orden: Nombre", Sort::Impacto => "Orden: Impacto" })
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.sort, Sort::Nombre, "Nombre");
                        ui.selectable_value(&mut self.sort, Sort::Impacto, "Impacto");
                    });
                ui.label(RichText::new(format!("{count} entradas")).size(12.5).color(FAINT));
            });
        });
        ui.add_space(2.0);
    }

    fn view_resumen(&mut self, ui: &mut egui::Ui) {
        let total = self.entries.len();
        let third = self.entries.iter().filter(|e| e.third_party()).count();
        let safe_on = self.entries.iter().filter(|e| e.enabled && e.safe_to_disable()).count();
        let enabled = self.entries.iter().filter(|e| e.enabled).count();

        ui.label(RichText::new("Qué se enciende con tu PC").size(22.0).strong().color(INK));
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!(
                "{third} entradas son de terceros y {safe_on} se pueden apagar sin perder ninguna función: solo dejan de abrirse solas. Todo es reversible desde esta misma ventana."
            ))
            .size(14.0)
            .color(MUTED),
        );
        ui.add_space(10.0);

        // KPI como tipografía en un solo contenedor (sin tarjetas de colores)
        egui::Frame::new()
            .fill(RAISED)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin { left: 20, right: 20, top: 14, bottom: 14 })
            .show(ui, |ui| {
                ui.columns(4, |cols| {
                    kpi(&mut cols[0], "Entradas en total", &format!("{total}"), MUTED);
                    kpi(&mut cols[1], "De terceros", &format!("{third}"), MUTED);
                    kpi(&mut cols[2], "Seguras de desactivar", &format!("{safe_on}"), POS);
                    kpi(&mut cols[3], "Activas ahora", &format!("{enabled}"), MUTED);
                });
            });

        if safe_on > 0 {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let btn = egui::Button::new(
                    RichText::new(format!("Apagar ahora las {safe_on} seguras de desactivar")).color(SURFACE),
                )
                .fill(INK);
                if ui.add(btn).clicked() {
                    self.pending_bulk = true;
                }
                ui.label(
                    RichText::new("Se confirma antes; todo se puede revertir en «Desactivados».")
                        .size(12.5)
                        .color(FAINT),
                );
            });
        }

        ui.add_space(14.0);
        section_heading(ui, "Las que más te conviene revisar");
        let mut review: Vec<usize> = self.entries.iter().enumerate()
            .filter(|(_, e)| e.enabled && e.third_party() && e.safe_to_disable())
            .map(|(i, _)| i)
            .collect();
        review.sort_by(|&a, &b| {
            self.entries[b].impact().rank().cmp(&self.entries[a].impact().rank())
                .then(self.entries[a].name.to_lowercase().cmp(&self.entries[b].name.to_lowercase()))
        });
        review.truncate(6);
        if review.is_empty() {
            ui.label(RichText::new("Ninguna: todo lo de terceros ya está revisado o desactivado.").size(13.5).color(MUTED));
        } else {
            for idx in review {
                self.entry_row(ui, idx);
                ui.add_space(2.0);
            }
        }

        ui.add_space(10.0);
        section_heading(ui, "Por origen");
        for kind in [
            SourceKind::RegistryUser,
            SourceKind::RegistryMachine,
            SourceKind::StartupFolderUser,
            SourceKind::StartupFolderMachine,
            SourceKind::ScheduledTask,
            SourceKind::Service,
        ] {
            let n = self.entries.iter().filter(|e| e.kind == kind).count();
            let on = self.entries.iter().filter(|e| e.kind == kind && e.enabled).count();
            if n == 0 { continue; }
            ui.horizontal(|ui| {
                ui.label(RichText::new(kind.label()).size(13.5).color(INK));
                ui.label(RichText::new(format!("{on} de {n} activas")).size(12.5).color(FAINT));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Ver lista").clicked() {
                        self.tab = match kind {
                            SourceKind::ScheduledTask => Tab::Tareas,
                            SourceKind::Service => Tab::Servicios,
                            _ => Tab::Aplicaciones,
                        };
                    }
                });
            });
            ui.add_space(2.0);
        }
    }
}

fn kpi(ui: &mut egui::Ui, label: &str, value: &str, value_color: Color32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(12.5).color(MUTED));
        ui.label(RichText::new(value).size(28.0).color(value_color));
    });
}

fn detail_cell(ui: &mut egui::Ui, label: &str, value: &str, mono: bool) {
    ui.label(RichText::new(label).size(12.5).strong().color(MUTED));
    let text = if mono {
        RichText::new(value).font(egui::FontId::new(11.5, FontFamily::Monospace)).color(INK)
    } else {
        RichText::new(value).size(13.0).color(INK)
    };
    ui.label(text);
    ui.end_row();
}

fn truncate(s: &str, max: usize) -> String {
    let one_line: String = s.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    if one_line.chars().count() <= max {
        one_line
    } else {
        let cut: String = one_line.chars().take(max).collect();
        format!("{cut}…")
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_scan();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.confirm_disable.is_none() && !self.pending_bulk {
            self.expanded = None;
            self.search.clear();
        }

        // Barra superior (48 px) sobre el marco tintado: búsqueda centrada.
        egui::TopBottomPanel::top("topbar")
            .exact_height(48.0)
            .frame(
                egui::Frame::new()
                    .fill(GROUND)
                    .inner_margin(Margin { left: 16, right: 16, top: 8, bottom: 8 }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let search_w = 548.0_f32.min(ui.available_width() * 0.6);
                    let left_space = ((ui.available_width() - search_w - 170.0) / 2.0).max(0.0);
                    ui.add_space(left_space);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Buscar por nombre, ruta o explicación…")
                            .desired_width(search_w),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Actualizar lista").clicked() {
                            self.refresh();
                        }
                    });
                });
            });

        // Barra de estado inferior.
        egui::TopBottomPanel::bottom("statusbar")
            .exact_height(36.0)
            .frame(
                egui::Frame::new()
                    .fill(GROUND)
                    .inner_margin(Margin { left: 16, right: 16, top: 8, bottom: 8 }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    match &self.status {
                        Some((msg, is_error)) => {
                            let color = if *is_error { NEG } else { POS };
                            ui.label(RichText::new(msg).size(12.5).color(color));
                        }
                        None => {
                            ui.label(
                                RichText::new("Listo. Nada sale de tu equipo: todo se lee y se guarda en local.")
                                    .size(12.5)
                                    .color(FAINT),
                            );
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("Arranque 1.0 · cero uso en segundo plano").size(12.0).color(FAINT));
                    });
                });
            });

        // Barra lateral (228 px) sobre el mismo marco tintado.
        egui::SidePanel::left("sidebar")
            .exact_width(228.0)
            .frame(
                egui::Frame::new()
                    .fill(GROUND)
                    .inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 14 }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), Sense::hover());
                    ui.painter().rect_filled(rect, CornerRadius::same(7), ACCENT);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "A",
                        egui::FontId::new(16.0, FontFamily::Proportional),
                        SURFACE,
                    );
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Arranque").size(15.0).strong().color(INK));
                        ui.label(RichText::new("Inicio de Windows").size(12.0).color(MUTED));
                    });
                });
                ui.add_space(10.0);

                let c_app = self.entries.iter().filter(|e| e.kind.is_app()).count();
                let c_svc = self.entries.iter().filter(|e| e.kind == SourceKind::Service).count();
                let c_task = self.entries.iter().filter(|e| e.kind == SourceKind::ScheduledTask).count();
                let c_off = self.entries.iter().filter(|e| !e.enabled).count();
                if nav_row(ui, "Resumen", None, self.tab == Tab::Resumen) { self.tab = Tab::Resumen; }
                ui.add_space(2.0);
                if nav_row(ui, "Aplicaciones", Some(c_app), self.tab == Tab::Aplicaciones) { self.tab = Tab::Aplicaciones; }
                ui.add_space(2.0);
                if nav_row(ui, "Servicios automáticos", Some(c_svc), self.tab == Tab::Servicios) { self.tab = Tab::Servicios; }
                ui.add_space(2.0);
                if nav_row(ui, "Tareas programadas", Some(c_task), self.tab == Tab::Tareas) { self.tab = Tab::Tareas; }
                ui.add_space(2.0);
                if nav_row(ui, "Desactivados", Some(c_off), self.tab == Tab::Desactivados) { self.tab = Tab::Desactivados; }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(RichText::new("Cómo apagar algo").size(13.0).strong().color(INK));
                ui.label(
                    RichText::new("Cada interruptor cambia el inicio ahora mismo. Todo lo que quites queda guardado y lo reactivas desde «Desactivados».")
                        .size(12.5)
                        .color(MUTED),
                );
                ui.add_space(10.0);
                if self.admin {
                    pill(ui, "Con permisos de administrador", PILL_GREEN_BG, PILL_GREEN_TX);
                } else {
                    ui.label(
                        RichText::new("Sin permisos de administrador: lo de tu usuario se puede cambiar; el registro del sistema y los servicios, no.")
                            .size(12.5)
                            .color(MUTED),
                    );
                    ui.add_space(6.0);
                    if ui.button("Reiniciar como administrador").clicked() {
                        scan::relaunch_as_admin();
                    }
                }
            });

        // Hoja blanca con el contenido.
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(GROUND))
            .show(ctx, |ui| {
                let sheet = egui::Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(16))
                    .outer_margin(Margin { left: 0, right: 8, top: 0, bottom: 8 })
                    .inner_margin(Margin { left: 24, right: 24, top: 20, bottom: 20 });
                let avail = ui.available_size();
                sheet.show(ui, |ui| {
                    // La hoja llena el ancho disponible (no abraza el contenido).
                    ui.set_width((avail.x - 56.0).max(200.0));
                    ui.set_min_height(ui.available_height());
                    if self.scanning && self.entries.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(120.0);
                            ui.spinner();
                            ui.add_space(10.0);
                            ui.label(RichText::new("Leyendo el inicio de Windows…").size(15.0).color(MUTED));
                            ui.label(RichText::new("Registro, carpetas de inicio, tareas y servicios de tu equipo.").size(12.5).color(FAINT));
                        });
                        return;
                    }

                    match self.tab {
                        Tab::Resumen => {
                            egui::ScrollArea::vertical().id_salt("resumen-scroll").show(ui, |ui| {
                                self.view_resumen(ui);
                            });
                        }
                        Tab::Aplicaciones => {
                            ui.label(RichText::new("Aplicaciones que se encienden contigo").size(22.0).strong().color(INK));
                            ui.label(RichText::new("Registro y carpetas de inicio. Son los que ves en el Administrador de tareas; aquí además se explica cada uno.").size(13.5).color(MUTED));
                            ui.add_space(8.0);
                            let n = self.entries.iter().filter(|e| e.kind.is_app() && self.matches(e)).count();
                            self.toolbar(ui, n);
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                self.grouped_list(ui, &[
                                    SourceKind::RegistryUser,
                                    SourceKind::RegistryMachine,
                                    SourceKind::StartupFolderUser,
                                    SourceKind::StartupFolderMachine,
                                ]);
                            });
                        }
                        Tab::Servicios => {
                            ui.label(RichText::new("Servicios automáticos").size(22.0).strong().color(INK));
                            ui.label(RichText::new("Programas del sistema y de terceros que arrancan con Windows aunque no abras nada.").size(13.5).color(MUTED));
                            ui.add_space(8.0);
                            egui::Frame::new()
                                .fill(PILL_AMBER_BG)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 10 })
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("Los servicios de Windows están protegidos: apagarlos puede romper el sistema. Solo se pueden apagar los de terceros, y siempre con confirmación.")
                                            .size(13.0)
                                            .color(PILL_AMBER_TX),
                                    );
                                });
                            ui.add_space(8.0);
                            ui.checkbox(&mut self.show_ms_services, "Mostrar también los servicios de Windows (protegidos)");
                            let n = self.entries.iter().filter(|e| {
                                e.kind == SourceKind::Service
                                    && (self.show_ms_services || e.third_party())
                                    && self.matches(e)
                            }).count();
                            self.toolbar(ui, n);
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                let idxs: Vec<usize> = self.entries.iter().enumerate()
                                    .filter(|(_, e)| e.kind == SourceKind::Service && (self.show_ms_services || e.third_party()) && self.matches(e))
                                    .map(|(i, _)| i)
                                    .collect();
                                self.list_of(ui, idxs);
                            });
                        }
                        Tab::Tareas => {
                            ui.label(RichText::new("Tareas programadas al iniciar").size(22.0).strong().color(INK));
                            ui.label(RichText::new("Se ejecutan al abrir sesión o al arrancar Windows. Las de Microsoft están protegidas; las tuyas se pueden apagar.").size(13.5).color(MUTED));
                            ui.add_space(8.0);
                            let n = self.entries.iter().filter(|e| e.kind == SourceKind::ScheduledTask && self.matches(e)).count();
                            self.toolbar(ui, n);
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                let idxs: Vec<usize> = self.entries.iter().enumerate()
                                    .filter(|(_, e)| e.kind == SourceKind::ScheduledTask && self.matches(e))
                                    .map(|(i, _)| i)
                                    .collect();
                                self.list_of(ui, idxs);
                            });
                        }
                        Tab::Desactivados => {
                            ui.label(RichText::new("Desactivados").size(22.0).strong().color(INK));
                            ui.label(RichText::new("Todo lo que has apagado desde Arranque. Nada se ha borrado: cada interruptor lo devuelve a su sitio.").size(13.5).color(MUTED));
                            ui.add_space(8.0);
                            let n = self.entries.iter().filter(|e| !e.enabled && self.matches(e)).count();
                            self.toolbar(ui, n);
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                let idxs: Vec<usize> = self.entries.iter().enumerate()
                                    .filter(|(_, e)| !e.enabled && self.matches(e))
                                    .map(|(i, _)| i)
                                    .collect();
                                if idxs.is_empty() {
                                    ui.label(RichText::new("Todavía no has desactivado nada. Cuando lo hagas, quedará guardado aquí.").size(14.0).color(MUTED));
                                } else {
                                    self.list_of(ui, idxs);
                                }
                            });
                        }
                    }
                });
            });

        // Confirmación para apagar servicios / impacto alto / protegidos.
        if let Some(idx) = self.confirm_disable {
            if idx < self.entries.len() {
                let e = self.entries[idx].clone();
                let mut open = true;
                egui::Window::new("Confirmar")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        ui.set_width(420.0);
                        ui.label(RichText::new(format!("¿Apagar «{}» del inicio?", e.name)).size(16.0).strong().color(INK));
                        ui.add_space(6.0);
                        ui.label(RichText::new(&e.explanation.if_disabled).size(13.5).color(MUTED));
                        ui.add_space(6.0);
                        ui.label(RichText::new("Podrás volver a encenderlo cuando quieras desde «Desactivados». Se aplica en el próximo inicio de Windows.").size(13.0).color(MUTED));
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancelar").clicked() {
                                self.confirm_disable = None;
                                open = false;
                            }
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                let btn = egui::Button::new(RichText::new("Sí, apagar del inicio").color(SURFACE))
                                    .fill(NEG);
                                if ui.add(btn).clicked() {
                                    self.apply_toggle(idx, false);
                                }
                            });
                        });
                    });
                if !open {
                    self.confirm_disable = None;
                }
            } else {
                self.confirm_disable = None;
            }
        }

        // Confirmación para apagar en lote todas las seguras.
        if self.pending_bulk {
            let names: Vec<String> = self.entries.iter()
                .filter(|e| e.enabled && e.safe_to_disable() && !e.explanation.protected)
                .map(|e| e.name.clone())
                .collect();
            let total = names.len();
            egui::Window::new("Apagar las seguras")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(440.0);
                    ui.label(RichText::new(format!("¿Apagar {total} entradas del inicio?")).size(16.0).strong().color(INK));
                    ui.add_space(6.0);
                    ui.label(RichText::new("Son las marcadas «Seguro desactivar»: los programas no se borran ni pierden funciones, solo dejan de abrirse solos. Todo queda en «Desactivados» para revertirlo.").size(13.5).color(MUTED));
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                        for n in names.iter().take(40) {
                            ui.label(RichText::new(format!("• {n}")).size(13.0).color(INK));
                        }
                        if total > 40 {
                            ui.label(RichText::new(format!("…y {} más", total - 40)).size(13.0).color(MUTED));
                        }
                    });
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancelar").clicked() {
                            self.pending_bulk = false;
                        }
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            let btn = egui::Button::new(RichText::new("Sí, apagarlas").color(SURFACE)).fill(INK);
                            if ui.add(btn).clicked() {
                                self.apply_bulk();
                            }
                        });
                    });
                });
        }

        let _ = StrokeKind::Middle;
    }
}

#[cfg(windows)]
extern "system" {
    fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
}

fn main() -> eframe::Result {
    // DPI-aware de verdad (PerMonitorV2): sin esto, Windows estira el dibujo
    // y la ventana se ve borrosa o recortada en pantallas con escala >100%.
    #[cfg(windows)]
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4);
    }
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--scan") {
        let entries = scan::scan_all();
        println!("{}", serde_json::to_string_pretty(&entries).unwrap());
        eprintln!("{} entradas", entries.len());
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("Arranque 1.0.0");
        return Ok(());
    }
    if let Some(pos) = args.iter().position(|a| a == "--set") {
        let id = args.get(pos + 1).cloned().unwrap_or_default();
        let on = args.get(pos + 2).map(|s| s == "on").unwrap_or(false);
        let entries = scan::scan_all();
        match entries.iter().find(|e| e.id == id) {
            Some(entry) => {
                let entry = entry.clone();
                match scan::set_enabled(&entry, on) {
                    Ok(msg) => println!("OK {msg}"),
                    Err(e) => {
                        eprintln!("ERROR {e}");
                        std::process::exit(2);
                    }
                }
            }
            None => {
                eprintln!("ERROR no se encontró la entrada: {id}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }

    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Arranque — qué se enciende con tu PC")
            .with_inner_size([1040.0, 660.0])
            .with_min_inner_size([720.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Arranque",
        opts,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
