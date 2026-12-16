use crate::theme::{RADIUS, palette, strong, title};
use crate::widgets::{Icon, button, card, drop_zone, focus_ring, icon, modal, primary};
use crate::{App, FileState, Footer, Outcome, plural};
use eframe::egui::{self, Stroke};
use pdf_tool::split;

/// Quantos nomes a prévia mostra antes de resumir.
const SHOWN: usize = 6;

impl App {
    fn ranges(&self) -> Option<&str> {
        self.split_by_ranges.then_some(self.split_ranges.as_str())
    }

    /// Nomes que serão gerados, ou o erro dos intervalos. None: ainda não dá para saber.
    fn split_names(&self) -> Option<Result<Vec<String>, String>> {
        let f = self.split_file.as_ref()?;
        let FileState::Ready(total) = f.state else { return None };
        if self.split_by_ranges && self.split_ranges.trim().is_empty() {
            return None;
        }
        let ranges = split::resolve_ranges(self.ranges(), total).map_err(|e| e.to_string());
        Some(ranges.map(|r| r.into_iter().map(|r| split::output_name(&f.path, r, total)).collect()))
    }

    fn pick_split(&mut self, ctx: &egui::Context) {
        if let Some(f) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file() {
            self.add_files(ctx, vec![f]);
        }
    }

    pub fn split_view(&mut self, ui: &mut egui::Ui) {
        let p = palette(ui);
        let Some(f) = &self.split_file else {
            if drop_zone(ui, "um PDF", "Escolher PDF…", false) {
                self.pick_split(ui.ctx());
            }
            return;
        };
        let (detail, color) = match &f.state {
            FileState::Loading => ("Lendo o arquivo…".into(), p.dim),
            FileState::Ready(n) => (format!("{}, {}, em {}", plural(*n as usize, "página", "páginas"), f.size, f.folder()), p.dim),
            FileState::Locked => ("Protegido por senha.".into(), p.dim),
            FileState::Bad(e) => (e.clone(), p.err),
        };
        let total = if let FileState::Ready(n) = f.state { n } else { 0 };
        if card(ui, Icon::Doc, &f.name, Some((&detail, color)), &f.path.display().to_string(), "Trocar…") {
            self.pick_split(ui.ctx());
            return;
        }
        if f.state == FileState::Locked {
            let (id, name) = (f.id, f.name.clone());
            ui.add_space(8.0);
            if button(ui, "Digitar senha…").clicked() {
                self.ask_password(id, name);
            }
        }
        if total == 0 {
            return;
        }

        ui.add_space(10.0);
        ui.label(strong("Como separar"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            for (by_ranges, text) in [(false, "Um arquivo por página"), (true, "Por intervalos de páginas")] {
                let r = ui.radio_value(&mut self.split_by_ranges, by_ranges, text);
                focus_ring(ui, &r);
                if r.changed() {
                    self.touch();
                }
            }
        });

        let names = self.split_names();
        if self.split_by_ranges {
            let error = names.as_ref().and_then(|n| n.as_ref().err());
            ui.add_space(10.0);
            let label = ui.label("Intervalos, separados por vírgula");
            let id = egui::Id::unique("ranges");
            let stroke = match error {
                Some(_) => Stroke::new(2.0, p.err),
                None if ui.memory(|m| m.has_focus(id)) => Stroke::new(2.0, p.acc),
                None => Stroke::new(1.0, p.ctl),
            };
            let hint = if total > 5 { format!("1-3, 5, 6-{total}") } else { format!("1-{total}") };
            let frame = egui::Frame::new().fill(p.bg).stroke(stroke).corner_radius(RADIUS);
            let edit = egui::TextEdit::singleline(&mut self.split_ranges)
                .id(id)
                .hint_text(hint)
                .desired_width(260.0)
                .frame(frame.inner_margin(egui::Margin::symmetric(10, 7)));
            if ui.add(edit).labelled_by(label.id).changed() {
                self.touch();
            }
            match error {
                Some(e) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        icon(ui, Icon::Error, 16.0, p.err);
                        ui.colored_label(p.err, e);
                    });
                }
                None => {
                    ui.weak("Cada intervalo vira um arquivo.");
                }
            }
        }

        if let Some(Ok(names)) = &names {
            ui.add_space(10.0);
            ui.label(strong(plural(names.len(), "arquivo será gerado", "arquivos serão gerados")));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                for n in names.iter().take(SHOWN) {
                    ui.label(n);
                }
                if names.len() > SHOWN {
                    ui.weak(format!("e mais {}", names.len() - SHOWN));
                }
            });
        }

        ui.add_space(10.0);
        ui.label(strong("Salvar em"));
        let dir = self.split_dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default();
        if card(ui, Icon::Folder, &dir, None, &dir, "Alterar…") {
            let mut d = rfd::FileDialog::new();
            if let Some(dir) = &self.split_dir {
                d = d.set_directory(dir);
            }
            if let Some(d) = d.pick_folder() {
                self.touch();
                self.split_dir = Some(d);
            }
        }
    }

    pub fn split_footer(&self) -> Footer {
        let state = self.split_file.as_ref().map(|f| &f.state);
        let names = self.split_names();
        let count = names.as_ref().and_then(|n| n.as_ref().ok()).map_or(0, Vec::len);
        let info = match (state, &names) {
            (None, _) => "Escolha o PDF que quer separar.",
            (Some(FileState::Bad(_)), _) => "Escolha outro PDF para continuar.",
            (Some(FileState::Locked), _) => "Digite a senha para continuar.",
            (Some(FileState::Loading), _) => "Lendo o arquivo…",
            (_, None) => "Digite os intervalos que quer separar.",
            (_, Some(Err(_))) => "Corrija os intervalos para continuar.",
            _ if self.split_file.as_ref().is_some_and(|f| f.protected) => "Os arquivos gerados ficarão sem senha.",
            _ => "O PDF original não é alterado.",
        };
        Footer {
            info: info.into(),
            label: if count > 0 { format!("Gerar {}", plural(count, "arquivo", "arquivos")) } else { "Separar PDF".into() },
            enabled: count > 0,
        }
    }

    pub fn split_go(&mut self, ctx: &egui::Context) {
        let (Some(Ok(names)), Some(dir)) = (self.split_names(), &self.split_dir) else { return };
        match names.iter().filter(|n| dir.join(n).exists()).count() {
            0 => self.split_run(ctx),
            n => self.confirm_overwrite = Some(n),
        }
    }

    fn split_run(&mut self, ctx: &egui::Context) {
        let (Some(Ok(names)), Some(dir), Some(f)) = (self.split_names(), self.split_dir.clone(), &self.split_file) else { return };
        let (input, ranges) = (f.path.clone(), self.ranges().map(str::to_owned));
        let passwords = self.passwords.clone();
        self.spawn(ctx, "Separando PDF…", move || {
            split::run(&input, &dir, ranges.as_deref(), &passwords)?;
            let text = format!("{} em {}", plural(names.len(), "arquivo gerado", "arquivos gerados"), dir.display());
            Ok(Outcome { text, file: None, folder: dir })
        });
    }

    /// Confirmação antes de substituir arquivos que já existem.
    pub fn overwrite_ui(&mut self, ctx: &egui::Context) {
        let Some(n) = self.confirm_overwrite else { return };
        let dialog = modal(ctx, "overwrite").show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(title(format!("Substituir {}?", plural(n, "arquivo", "arquivos"))));
            ui.add_space(4.0);
            ui.label("A pasta de saída já tem arquivos com os mesmos nomes. O conteúdo atual deles será perdido.");
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let yes = primary(ui, "Substituir", true).clicked();
                let no = button(ui, "Cancelar").clicked();
                (yes, no)
            })
            .inner
        });
        let (yes, no) = dialog.inner;
        if yes || no || dialog.should_close() {
            self.confirm_overwrite = None;
        }
        if yes {
            self.split_run(ctx);
        }
    }
}
