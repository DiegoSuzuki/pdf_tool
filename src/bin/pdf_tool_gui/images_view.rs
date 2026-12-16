use crate::theme::strong;
use crate::widgets::{drop_zone, file_list, focus_ring};
use crate::{App, FileState, Footer, IMAGE_EXTS, ask_save, plural, saved};
use eframe::egui;
use pdf_tool::{PageSize, convert};

impl App {
    pub fn images_view(&mut self, ui: &mut egui::Ui) {
        let n = self.images.len();
        if drop_zone(ui, "imagens", "Adicionar imagens…", n > 0)
            && let Some(f) = rfd::FileDialog::new().add_filter("Imagens", IMAGE_EXTS).pick_files()
        {
            self.add_files(ui.ctx(), f);
            return;
        }
        if n == 0 {
            return;
        }
        ui.add_space(8.0);
        let heading = format!("{}, na ordem do PDF final", plural(n, "imagem", "imagens"));
        let action = file_list(ui, &self.images, &heading);

        ui.add_space(10.0);
        ui.label(strong("Tamanho da página"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            for (size, text) in [(PageSize::A4, "A4"), (PageSize::Letter, "Carta"), (PageSize::Image, "Igual à imagem")] {
                let r = ui.radio_value(&mut self.page, size, text);
                focus_ring(ui, &r);
                if r.changed() {
                    self.touch();
                }
            }
        });
        if let Some(a) = action {
            self.apply(ui.ctx(), a);
        }
    }

    pub fn images_footer(&self) -> Footer {
        let n = self.images.len();
        let bad = self.images.iter().any(|f| matches!(f.state, FileState::Bad(_)));
        let loading = self.images.iter().any(|f| f.state == FileState::Loading);
        let info = match n {
            0 => "Adicione pelo menos 1 imagem.".into(),
            _ if bad => "Remova a imagem com erro para continuar.".into(),
            _ if loading => "Lendo as imagens…".into(),
            _ => format!("O PDF final terá {}.", plural(n, "página", "páginas")),
        };
        Footer {
            info,
            label: if n > 0 { format!("Converter {}…", plural(n, "imagem", "imagens")) } else { "Converter imagens…".into() },
            enabled: n > 0 && !bad && !loading,
        }
    }

    pub fn images_go(&mut self, ctx: &egui::Context) {
        if let Some(out) = ask_save("imagens.pdf", self.images.first()) {
            self.images_to(ctx, out);
        }
    }

    pub fn images_to(&mut self, ctx: &egui::Context, out: std::path::PathBuf) {
        let files: Vec<_> = self.images.iter().map(|f| f.path.clone()).collect();
        let page = self.page;
        self.spawn(ctx, "Convertendo imagens…", move || {
            convert::run(&files, &out, page)?;
            Ok(saved(out))
        });
    }
}
