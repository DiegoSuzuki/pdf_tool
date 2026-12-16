use crate::widgets::{drop_zone, file_list};
use crate::{App, FileState, Footer, ask_save, plural, saved, unprotected_note};
use eframe::egui;
use pdf_tool::merge;

impl App {
    pub fn merge_view(&mut self, ui: &mut egui::Ui) {
        let n = self.merge.len();
        if drop_zone(ui, "PDFs", "Adicionar PDFs…", n > 0)
            && let Some(f) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files()
        {
            self.add_files(ui.ctx(), f);
            return;
        }
        if n == 0 {
            return;
        }
        ui.add_space(8.0);
        let heading = format!("{}, na ordem do PDF final", plural(n, "arquivo", "arquivos"));
        if let Some(a) = file_list(ui, &self.merge, &heading) {
            self.apply(ui.ctx(), a);
        }
    }

    pub fn merge_footer(&self) -> Footer {
        let n = self.merge.len();
        let pages: u32 = self.merge.iter().map(|f| if let FileState::Ready(n) = f.state { n } else { 0 }).sum();
        let bad = self.merge.iter().any(|f| matches!(f.state, FileState::Bad(_)));
        let locked = self.merge.iter().any(|f| f.state == FileState::Locked);
        let protected = self.merge.iter().any(|f| f.protected);
        let loading = self.merge.iter().any(|f| f.state == FileState::Loading);
        let info = match n {
            0 => "Adicione pelo menos 2 PDFs.".into(),
            _ if bad => "Remova o arquivo com erro para continuar.".into(),
            _ if locked => "Digite a senha do arquivo protegido para continuar.".into(),
            1 => "Adicione mais 1 PDF para unificar.".into(),
            _ if loading => "Lendo os arquivos…".into(),
            _ => format!("O PDF final terá {}{}.", plural(pages as usize, "página", "páginas"), unprotected_note(protected)),
        };
        Footer {
            info,
            label: if n > 1 { format!("Unificar {n} PDFs…") } else { "Unificar PDFs…".into() },
            enabled: n > 1 && !bad && !loading && !locked,
        }
    }

    pub fn merge_go(&mut self, ctx: &egui::Context) {
        if let Some(out) = ask_save("unificado.pdf", self.merge.first()) {
            self.merge_to(ctx, out);
        }
    }

    pub fn merge_to(&mut self, ctx: &egui::Context, out: std::path::PathBuf) {
        let files: Vec<_> = self.merge.iter().map(|f| f.path.clone()).collect();
        let passwords = self.passwords.clone();
        self.spawn(ctx, "Unificando PDFs…", move || {
            merge::run(&files, &out, &passwords)?;
            Ok(saved(out))
        });
    }
}
