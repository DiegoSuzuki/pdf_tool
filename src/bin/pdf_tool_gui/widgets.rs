//! Componentes reutilizados pelas telas.

use crate::FileItem;
use crate::theme::{Palette, RADIUS, font, palette, strong};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Id, Label, Layout, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, Role, pos2, vec2,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Merge,
    Split,
    Images,
    Info,
    Error,
    Ok,
    Up,
    Down,
    Close,
    Doc,
    Add,
    Folder,
    Grip,
}

/// Desenha o ícone (grade de 20×20) dentro do retângulo.
pub fn paint_icon(ui: &Ui, icon: Icon, rect: Rect, color: Color32) {
    let k = rect.width() / 20.0;
    let stroke = Stroke::new((1.5 * k).max(1.3), color);
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * k;
    let p = ui.painter();
    let lines = |all: &[&[(f32, f32)]]| {
        for l in all {
            p.line(l.iter().map(|&(x, y)| at(x, y)).collect(), stroke);
        }
    };
    match icon {
        Icon::Merge => lines(&[&[(3., 3.), (9., 3.), (9., 8.), (13., 10.), (17., 10.)], &[(3., 17.), (9., 17.), (9., 12.), (13., 10.)]]),
        Icon::Split => lines(&[&[(3., 10.), (8., 10.), (12., 4.), (17., 4.)], &[(8., 10.), (12., 16.), (17., 16.)]]),
        Icon::Images => {
            p.rect_stroke(Rect::from_min_max(at(3., 4.), at(17., 16.)), 1.5 * k, stroke, StrokeKind::Middle);
            p.circle_stroke(at(7.5, 8.5), 1.3 * k, stroke);
            lines(&[&[(4., 15.), (8.5, 11.), (11.5, 13.5), (14., 11.), (17., 14.)]]);
        }
        Icon::Info | Icon::Error | Icon::Ok => {
            p.circle_stroke(at(10., 10.), 7. * k, stroke);
            match icon {
                Icon::Ok => lines(&[&[(6.5, 10.5), (9., 13.), (13.5, 7.5)]]),
                Icon::Info => lines(&[&[(10., 9.), (10., 14.)], &[(10., 5.8), (10., 7.2)]]),
                _ => lines(&[&[(10., 6.), (10., 11.)], &[(10., 12.8), (10., 14.2)]]),
            }
        }
        Icon::Up => lines(&[&[(10., 16.), (10., 4.)], &[(5., 9.), (10., 4.), (15., 9.)]]),
        Icon::Down => lines(&[&[(10., 4.), (10., 16.)], &[(5., 11.), (10., 16.), (15., 11.)]]),
        Icon::Close => lines(&[&[(5., 5.), (15., 15.)], &[(15., 5.), (5., 15.)]]),
        Icon::Doc => lines(&[&[(12., 2.), (5., 2.), (5., 18.), (16., 18.), (16., 6.), (12., 2.), (12., 6.), (16., 6.)]]),
        Icon::Add => lines(&[&[(10., 3.), (10., 13.)], &[(6., 9.), (10., 13.), (14., 9.)], &[(3., 14.), (3., 17.), (17., 17.), (17., 14.)]]),
        Icon::Folder => lines(&[&[(2.5, 5.), (7.5, 5.), (9.5, 7.), (17.5, 7.), (17.5, 16.), (2.5, 16.), (2.5, 5.)]]),
        Icon::Grip => {
            for x in [7., 13.] {
                for y in [5., 10., 15.] {
                    p.circle_filled(at(x, y), 1.3 * k, color);
                }
            }
        }
    }
}

pub fn icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_icon(ui, icon, rect, color);
}

/// Contorno de foco, para quem navega pelo teclado.
pub fn focus_ring(ui: &Ui, r: &Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(2.0), RADIUS + 2, Stroke::new(2.0, palette(ui).acc), StrokeKind::Middle);
    }
}

pub fn button(ui: &mut Ui, text: &str) -> Response {
    let r = ui.add(egui::Button::new(text).min_size(vec2(0.0, 32.0)));
    focus_ring(ui, &r);
    r
}

pub fn primary(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let p = palette(ui);
    let b = egui::Button::new(strong(text).color(if enabled { p.acc_ink } else { p.dim }))
        .fill(if enabled { p.acc } else { p.raise })
        .stroke(Stroke::new(1.0, if enabled { p.acc } else { p.line }))
        .min_size(vec2(0.0, 36.0));
    // O estado desabilitado já tem cores próprias e legíveis.
    ui.visuals_mut().disabled_alpha = 1.0;
    let r = ui.add_enabled(enabled, b);
    focus_ring(ui, &r);
    r
}

pub fn link(ui: &mut Ui, text: &str) -> Response {
    let acc = palette(ui).acc;
    let r = ui.add(egui::Button::new(egui::RichText::new(text).color(acc).underline()).frame(false));
    focus_ring(ui, &r);
    r
}

/// Botão quadrado só com ícone; `id` fixo faz o foco acompanhar o item.
fn icon_button(ui: &Ui, id: Id, rect: Rect, ic: Icon, enabled: bool, label: &str) -> Response {
    let p = palette(ui);
    let enabled = enabled && ui.is_enabled();
    let r = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if enabled && r.hovered() {
        ui.painter().rect_filled(rect, RADIUS, p.sel);
    }
    paint_icon(ui, ic, Rect::from_center_size(rect.center(), vec2(18.0, 18.0)), if enabled { p.ink } else { p.line });
    focus_ring(ui, &r);
    r.on_hover_text(label)
}

pub fn nav_item(ui: &mut Ui, ic: Icon, text: &str, selected: bool) -> Response {
    let p = palette(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, text));
    if selected || r.hovered() {
        ui.painter().rect_filled(rect, RADIUS, if selected { p.sel } else { p.line });
    }
    paint_icon(
        ui,
        ic,
        Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y + 1.0), vec2(18.0, 18.0)),
        if selected { p.acc } else { p.ink },
    );
    // Texto só pintado: o botão já se anuncia aos leitores de tela.
    ui.painter().text(pos2(rect.left() + 38.0, rect.center().y), Align2::LEFT_CENTER, text, font(14.0, selected), p.ink);
    focus_ring(ui, &r);
    r
}

/// Opções lado a lado, uma só marcada.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, options: &[(T, &str)]) -> bool {
    let p = palette(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let w = rect.width() / options.len() as f32;
    let mut changed = false;
    for (i, (value, text)) in options.iter().enumerate() {
        let cell = Rect::from_min_size(rect.min + vec2(w * i as f32, 0.0), vec2(w, rect.height()));
        let r = ui.interact(cell, ui.scope_id().with(("seg", i)), Sense::click());
        let on = *value == *current;
        r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, *text));
        if on || r.hovered() {
            ui.painter().rect_filled(cell, RADIUS, if on { p.sel } else { p.line });
        }
        ui.painter().text(cell.center(), Align2::CENTER_CENTER, text, font(12.0, on), p.ink);
        focus_ring(ui, &r);
        if r.clicked() {
            *current = *value;
            changed = true;
        }
    }
    ui.painter().rect_stroke(rect, RADIUS, Stroke::new(1.0, p.line), StrokeKind::Inside);
    changed
}

/// Desenha dentro de um retângulo sem mexer no cursor do layout.
pub fn place<R>(ui: &mut Ui, rect: Rect, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
    add(&mut child)
}

/// Área de soltar arquivos. Grande quando a lista está vazia. Retorna true no clique do botão.
pub fn drop_zone(ui: &mut Ui, what: &str, btn: &str, compact: bool) -> bool {
    let p = palette(ui);
    let over = ui.is_enabled() && ui.input(|i| !i.raw.hovered_files.is_empty());
    let h = if compact { 58.0 } else { ui.available_height().max(190.0) };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    ui.painter().rect_filled(rect, 7, if over { p.sel } else { p.raise });
    let r = rect.shrink(1.0);
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    let edge = Stroke::new(1.5, if over { p.acc } else { p.ctl });
    ui.painter().extend(Shape::dashed_line(&corners, edge, 5.0, 4.0));

    if compact {
        let ic = Rect::from_center_size(pos2(rect.left() + 26.0, rect.center().y), vec2(20.0, 20.0));
        paint_icon(ui, Icon::Add, ic, p.dim);
        place(ui, rect.shrink2(vec2(14.0, 0.0)), Layout::right_to_left(Align::Center), |ui| {
            let clicked = button(ui, btn).clicked();
            let left = rect.with_min_x(rect.left() + 46.0);
            place(ui, left, Layout::left_to_right(Align::Center), |ui| ui.label(format!("Arraste mais {what} para cá")));
            clicked
        })
    } else {
        let c = rect.center();
        paint_icon(ui, Icon::Add, Rect::from_center_size(c - vec2(0.0, 44.0), vec2(36.0, 36.0)), p.dim);
        place(ui, rect.with_min_y(c.y - 12.0), Layout::top_down(Align::Center), |ui| {
            ui.label(strong(format!("Arraste {what} para cá")));
            ui.add_space(6.0);
            button(ui, btn).clicked()
        })
    }
}

/// Nome em cima, detalhe menor embaixo; corta com reticências o que não cabe.
pub fn two_lines(ui: &mut Ui, rect: Rect, top: &str, bottom: &str, bottom_color: Color32, hover: &str) {
    let rect = Rect::from_center_size(rect.center(), vec2(rect.width(), 38.0));
    place(ui, rect, Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(Label::new(top).truncate()).on_hover_text(hover);
        ui.add(Label::new(egui::RichText::new(bottom).small().color(bottom_color)).truncate()).on_hover_text(hover);
    });
}

/// Cartão de uma linha com ícone, textos e um botão à direita. Retorna true no clique.
pub fn card(ui: &mut Ui, ic: Icon, top: &str, bottom: Option<(&str, Color32)>, hover: &str, btn: &str) -> bool {
    let p = palette(ui);
    let h = if bottom.is_some() { 58.0 } else { 50.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    ui.painter().rect_stroke(rect, 7, Stroke::new(1.0, p.line), StrokeKind::Inside);
    paint_icon(ui, ic, Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), vec2(22.0, 22.0)), p.ink);
    let (clicked, right) = place(ui, rect.shrink2(vec2(12.0, 0.0)), Layout::right_to_left(Align::Center), |ui| {
        let r = button(ui, btn);
        (r.clicked(), r.rect.left())
    });
    let text = Rect::from_min_max(pos2(rect.left() + 46.0, rect.top()), pos2(right - 12.0, rect.bottom()));
    match bottom {
        Some((b, color)) => two_lines(ui, text, top, b, color, hover),
        None => place(ui, text, Layout::left_to_right(Align::Center), |ui| {
            ui.add(Label::new(top).truncate()).on_hover_text(hover);
        }),
    }
    clicked
}

pub enum ListAction {
    Move(usize, usize),
    Remove(usize),
    Unlock(usize),
    Clear,
}

struct DragRow(usize);

/// Lista ordenável de arquivos.
pub fn file_list(ui: &mut Ui, items: &[FileItem], heading: &str) -> Option<ListAction> {
    const ROW: f32 = 50.0;
    let p = palette(ui);
    let mut action = None;

    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    place(ui, head, Layout::left_to_right(Align::Center), |ui| ui.label(strong(heading)));
    place(ui, head, Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().button_padding.x = 2.0;
        if link(ui, "Limpar lista").clicked() {
            action = Some(ListAction::Clear);
        }
    });

    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW * items.len() as f32), Sense::hover());
    let last = items.len().saturating_sub(1);
    for (i, f) in items.iter().enumerate() {
        let row = Rect::from_min_size(all.min + vec2(0.0, ROW * i as f32), vec2(all.width(), ROW));
        if !ui.is_rect_visible(row) {
            continue;
        }
        if i > 0 {
            ui.painter().hline(row.x_range(), row.top(), Stroke::new(1.0, p.line));
        }
        let mid = row.center().y;

        // Só a alça arrasta; os botões fazem o mesmo pelo teclado.
        let grip = Rect::from_center_size(pos2(row.left() + 19.0, mid), vec2(28.0, ROW));
        let g = ui.interact(grip, Id::unique(("grip", f.id)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
        g.dnd_set_drag_payload(DragRow(i));
        paint_icon(ui, Icon::Grip, Rect::from_center_size(grip.center(), vec2(18.0, 18.0)), p.dim);
        ui.painter().text(pos2(row.left() + 52.0, mid), Align2::RIGHT_CENTER, i + 1, FontId::proportional(14.0), p.dim);

        let mut x = row.right() - 8.0 - 90.0;
        let buttons = [
            (Icon::Up, "up", i > 0, format!("Mover {} para cima", f.name)),
            (Icon::Down, "down", i < last, format!("Mover {} para baixo", f.name)),
            (Icon::Close, "del", true, format!("Remover {} da lista", f.name)),
        ];
        for (ic, key, enabled, label) in buttons {
            let r = Rect::from_min_size(pos2(x, mid - 15.0), vec2(30.0, 30.0));
            x += 30.0;
            if icon_button(ui, Id::unique((key, f.id)), r, ic, enabled, &label).clicked() {
                let focus = |key: &str| ui.memory_mut(|m| m.request_focus(Id::unique((key, f.id))));
                action = Some(match ic {
                    Icon::Up => {
                        // No topo a seta para cima desliga: o foco passa para a outra.
                        focus(if i == 1 { "down" } else { "up" });
                        ListAction::Move(i, i - 1)
                    }
                    Icon::Down => {
                        focus(if i + 1 == last { "up" } else { "down" });
                        ListAction::Move(i, i + 1)
                    }
                    _ => ListAction::Remove(i),
                });
            }
        }

        let mut left = row.left() + 62.0;
        if let Some(t) = &f.thumb {
            let slot = Rect::from_min_size(pos2(left, mid - 17.0), vec2(44.0, 34.0));
            let size = t.size_vec2();
            let fit = size * (slot.width() / size.x).min(slot.height() / size.y);
            egui::Image::new(t).corner_radius(3).paint_at(ui, Rect::from_center_size(slot.center(), fit));
        }
        if f.is_image {
            left += 54.0;
        }
        let (meta, detail, color) = match &f.state {
            crate::FileState::Loading => ("Lendo…".into(), f.folder(), p.dim),
            crate::FileState::Ready(n) if !f.is_image => (crate::plural(*n as usize, "página", "páginas"), f.folder(), p.dim),
            crate::FileState::Ready(_) => (String::new(), f.folder(), p.dim),
            crate::FileState::Locked => (String::new(), "Protegido por senha.".into(), p.dim),
            crate::FileState::Bad(e) => (String::new(), e.clone(), p.err),
        };
        let locked = f.state == crate::FileState::Locked;
        let meta_width = if locked { 236.0 } else if f.is_image { 164.0 } else { 196.0 };
        let meta_rect = Rect::from_min_max(pos2(row.right() - meta_width, mid - 17.0), pos2(row.right() - 108.0, mid + 17.0));
        let unlock = locked && place(ui, meta_rect, Layout::right_to_left(Align::Center), |ui| button(ui, "Digitar senha…").clicked());
        if unlock {
            action = Some(ListAction::Unlock(i));
        }
        place(ui, meta_rect, Layout::top_down(Align::Max), |ui| {
            if locked {
                return;
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            if meta.is_empty() {
                ui.add_space(8.0);
            }
            for t in [&meta, &f.size].into_iter().filter(|t| !t.is_empty()) {
                ui.label(egui::RichText::new(t).small().color(p.dim));
            }
        });
        let text = Rect::from_min_max(pos2(left, row.top()), pos2(meta_rect.left() - 4.0, row.bottom()));
        let hover = match &f.state {
            crate::FileState::Bad(e) => format!("{}\n{e}", f.path.display()),
            _ => f.path.display().to_string(),
        };
        two_lines(ui, text, &f.name, &detail, color, &hover);
    }
    ui.painter().rect_stroke(all, 7, Stroke::new(1.0, p.line), StrokeKind::Inside);

    // Arraste: linha azul onde o item vai cair.
    if let Some(from) = egui::DragAndDrop::payload::<DragRow>(ui.ctx())
        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
    {
        let from = from.0;
        let gap = (((pos.y - all.top()) / ROW).round().max(0.0) as usize).min(items.len());
        let y = all.top() + ROW * gap as f32;
        ui.painter().hline(all.x_range(), y, Stroke::new(3.0, p.acc));
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if ui.input(|i| i.pointer.any_released()) {
            egui::DragAndDrop::clear_payload(ui.ctx());
            let to = if from < gap { gap - 1 } else { gap };
            if from != to && from < items.len() {
                action = Some(ListAction::Move(from, to));
            }
        }
    }
    action
}

/// Faixa de resultado (sucesso ou erro) acima do rodapé.
pub fn note_frame(p: &Palette, ok: bool) -> egui::Frame {
    egui::Frame::new().fill(if ok { p.ok_bg } else { p.err_bg }).corner_radius(6).inner_margin(egui::Margin::symmetric(12, 9))
}

/// Moldura das janelas de diálogo.
pub fn modal(ctx: &egui::Context, id: &str) -> egui::Modal {
    let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(22);
    egui::Modal::new(Id::unique(id)).frame(frame)
}
