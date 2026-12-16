#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod images_view;
mod merge_view;
mod split_view;
#[cfg(test)]
mod tests;
mod theme;
mod widgets;

use eframe::egui::{self, Align, Layout, Margin, ThemePreference, vec2};
use pdf_tool::{OpenError, PageSize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use theme::{palette, strong, title};
use widgets::{Icon, ListAction, button, icon, nav_item, primary, segmented};

const DEDICATION: &str = "Feito com carinho para minha esposa Lihh";
const HEART_PNG: &[u8] = include_bytes!("../../../assets/heart.png");
const APP_PNG: &[u8] = include_bytes!("../../../assets/app.png");
const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff"];
const TOAST_SECS: f64 = 10.0;

#[derive(PartialEq, Clone, Copy, Debug)]
enum View {
    Merge,
    Split,
    Images,
}

#[derive(Clone, PartialEq, Debug)]
enum FileState {
    Loading,
    /// Pronto, com a quantidade de páginas.
    Ready(u32),
    /// Precisa de senha.
    Locked,
    Bad(String),
}

#[derive(Clone)]
struct FileItem {
    id: u64,
    path: PathBuf,
    name: String,
    size: String,
    is_image: bool,
    state: FileState,
    /// Foi aberto com senha; o PDF gerado sai sem ela.
    protected: bool,
    thumb: Option<egui::TextureHandle>,
}

impl FileItem {
    fn new(path: PathBuf) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            size: std::fs::metadata(&path).map(|m| human_size(m.len())).unwrap_or_default(),
            is_image: is_image(&path),
            path,
            state: FileState::Loading,
            protected: false,
            thumb: None,
        }
    }

    fn folder(&self) -> String {
        self.path.parent().map(|p| p.display().to_string()).unwrap_or_default()
    }
}

/// O que uma tarefa concluída deixou no disco.
struct Outcome {
    text: String,
    file: Option<PathBuf>,
    folder: PathBuf,
}

enum Status {
    Idle,
    Busy(&'static str),
    Done(Outcome),
    Failed(String),
}

enum Msg {
    File { id: u64, state: FileState, protected: bool, thumb: Option<egui::TextureHandle> },
    Finished(View, Result<Outcome, String>),
}

struct Toast {
    text: String,
    undo: Option<(View, Vec<FileItem>)>,
    until: f64,
}

/// Janela que pede a senha de um arquivo.
struct AskPassword {
    id: u64,
    name: String,
    input: String,
    wrong: bool,
    checking: bool,
}

/// Rodapé da tela: resumo (ou motivo do bloqueio) e botão principal.
struct Footer {
    info: String,
    label: String,
    enabled: bool,
}

struct App {
    view: View,
    theme: ThemePreference,
    merge: Vec<FileItem>,
    images: Vec<FileItem>,
    page: PageSize,
    split_file: Option<FileItem>,
    split_dir: Option<PathBuf>,
    split_by_ranges: bool,
    split_ranges: String,
    /// Quantos arquivos já existentes seriam substituídos; aberto = pede confirmação.
    confirm_overwrite: Option<usize>,
    ask: Option<AskPassword>,
    /// Senhas que já funcionaram, só na memória e só enquanto o programa está aberto.
    passwords: Vec<String>,
    status: [Status; 3],
    toast: Option<Toast>,
    show_about: bool,
    show_dedication: bool,
    heart: egui::TextureHandle,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

fn decode_png(bytes: &[u8]) -> image::RgbaImage {
    image::load_from_memory(bytes).expect("imagem embutida").to_rgba8()
}

fn texture(ctx: &egui::Context, name: &str, img: &image::RgbaImage) -> egui::TextureHandle {
    let size = [img.width() as usize, img.height() as usize];
    ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        theme::install(ctx);
        let (tx, rx) = channel();
        Self {
            view: View::Merge,
            theme: ThemePreference::System,
            merge: vec![],
            images: vec![],
            page: PageSize::A4,
            split_file: None,
            split_dir: None,
            split_by_ranges: false,
            split_ranges: String::new(),
            confirm_overwrite: None,
            ask: None,
            passwords: vec![],
            status: [Status::Idle, Status::Idle, Status::Idle],
            toast: None,
            show_about: false,
            show_dedication: false,
            heart: texture(ctx, "heart", &decode_png(HEART_PNG)),
            tx,
            rx,
        }
    }

    fn status(&mut self) -> &mut Status {
        &mut self.status[self.view as usize]
    }

    fn busy(&mut self) -> bool {
        matches!(self.status(), Status::Busy(_))
    }

    /// A tela mudou: o resultado anterior e o "Desfazer" deixam de valer.
    fn touch(&mut self) {
        *self.status() = Status::Idle;
        self.toast = None;
    }

    fn list(&mut self, view: View) -> &mut Vec<FileItem> {
        if view == View::Images { &mut self.images } else { &mut self.merge }
    }

    /// Executa a tarefa em outra thread para não travar a janela.
    fn spawn<F>(&mut self, ctx: &egui::Context, text: &'static str, job: F)
    where
        F: FnOnce() -> anyhow::Result<Outcome> + Send + 'static,
    {
        self.touch();
        *self.status() = Status::Busy(text);
        let (tx, ctx, view) = (self.tx.clone(), ctx.clone(), self.view);
        std::thread::spawn(move || {
            // Um arquivo malformado não pode deixar a tela presa em "processando".
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("falha inesperada ao processar o arquivo")))
                .map_err(|e| explain(&e));
            let _ = tx.send(Msg::Finished(view, r));
            ctx.request_repaint();
        });
    }

    /// Lê páginas e miniaturas em segundo plano.
    fn inspect(&self, ctx: &egui::Context, items: &[FileItem]) {
        let jobs: Vec<_> = items.iter().map(|f| (f.id, f.path.clone(), f.is_image)).collect();
        let (tx, ctx, passwords) = (self.tx.clone(), ctx.clone(), self.passwords.clone());
        std::thread::spawn(move || {
            for (id, path, is_image) in jobs {
                let read = || {
                    if !is_image {
                        let first = pdf_tool::page_count(&path, &[]);
                        let protected = matches!(first, Err(OpenError::Locked { .. }));
                        let pages = if protected { pdf_tool::page_count(&path, &passwords) } else { first };
                        let state = match pages {
                            Ok(n) => FileState::Ready(n),
                            Err(OpenError::Locked { .. }) => FileState::Locked,
                            Err(OpenError::Bad(e)) => FileState::Bad(e),
                        };
                        return (state, protected, None);
                    }
                    match pdf_tool::convert::decode(&path) {
                        Ok((_, _, img)) => {
                            let small = img.thumbnail(132, 102).to_rgba8();
                            (FileState::Ready(1), false, Some(texture(&ctx, "thumb", &small)))
                        }
                        Err(_) => (FileState::Bad("Não foi possível ler: imagem danificada ou formato não aceito.".into()), false, None),
                    }
                };
                let (state, protected, thumb) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read))
                    .unwrap_or_else(|_| (FileState::Bad("Não foi possível ler este arquivo.".into()), false, None));
                if tx.send(Msg::File { id, state, protected, thumb }).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Finished(view, r) => {
                    self.status[view as usize] = match r {
                        Ok(o) => Status::Done(o),
                        Err(e) => Status::Failed(e),
                    }
                }
                Msg::File { id, state, protected, thumb } => {
                    self.password_checked(ctx, id, &state);
                    let undo = self.toast.iter_mut().filter_map(|t| t.undo.as_mut()).flat_map(|(_, l)| l);
                    let all = self.merge.iter_mut().chain(&mut self.images).chain(&mut self.split_file).chain(undo);
                    for f in all.filter(|f| f.id == id) {
                        f.state = state.clone();
                        f.thumb = thumb.clone();
                        f.protected = protected;
                    }
                }
            }
        }
    }

    /// Abre a janela de senha para um arquivo.
    fn ask_password(&mut self, id: u64, name: String) {
        self.ask = Some(AskPassword { id, name, input: String::new(), wrong: false, checking: false });
    }

    /// Resultado da conferência da senha digitada.
    fn password_checked(&mut self, ctx: &egui::Context, id: u64, state: &FileState) {
        let Some(ask) = self.ask.as_mut().filter(|a| a.id == id && a.checking) else { return };
        if *state == FileState::Locked {
            (ask.wrong, ask.checking) = (true, false);
            self.passwords.pop();
            return;
        }
        self.ask = None;
        // A mesma senha costuma valer para outros arquivos que ainda estão fechados.
        let others: Vec<_> = self
            .merge
            .iter()
            .chain(&self.split_file)
            .filter(|f| f.id != id && f.state == FileState::Locked)
            .cloned()
            .collect();
        self.inspect(ctx, &others);
    }

    fn password_ui(&mut self, ctx: &egui::Context) {
        let Some(ask) = &mut self.ask else { return };
        let id = egui::Id::unique("password");
        let first = ctx.data(|d| d.get_temp::<u64>(id)) != Some(ask.id);
        let dialog = widgets::modal(ctx, "password-dialog").show(ctx, |ui| {
            let p = palette(ui);
            ui.set_width(380.0);
            ui.label(title("PDF protegido por senha"));
            ui.add_space(4.0);
            ui.add(egui::Label::new(format!("Digite a senha para abrir \"{}\".", ask.name)).wrap());
            ui.add_space(8.0);
            let stroke = if ask.wrong { egui::Stroke::new(2.0, p.err) } else { egui::Stroke::new(1.0, p.ctl) };
            let frame = egui::Frame::new().fill(p.bg).stroke(stroke).corner_radius(theme::RADIUS);
            let label = ui.label("Senha");
            let field = egui::TextEdit::singleline(&mut ask.input)
                .id(id)
                .password(true)
                .interactive(!ask.checking)
                .desired_width(f32::INFINITY)
                .frame(frame.inner_margin(Margin::symmetric(10, 7)));
            let field = ui.add(field).labelled_by(label.id);
            if first {
                field.request_focus();
            }
            if field.changed() {
                ask.wrong = false;
            }
            if ask.wrong {
                ui.horizontal(|ui| {
                    icon(ui, Icon::Error, 16.0, p.err);
                    ui.colored_label(p.err, "Senha incorreta. Confira maiúsculas e minúsculas.");
                });
            } else {
                ui.weak("A senha não é gravada. O PDF gerado ficará sem senha.");
            }
            ui.add_space(10.0);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                let ready = !ask.input.is_empty() && !ask.checking;
                let ok = primary(ui, if ask.checking { "Abrindo…" } else { "Abrir" }, ready).clicked();
                let cancel = button(ui, "Cancelar").clicked();
                (ready && (ok || enter), cancel)
            })
            .inner
        });
        ctx.data_mut(|d| d.insert_temp(id, ask.id));
        let (submit, cancel) = dialog.inner;
        if submit {
            ask.checking = true;
            let (id, password) = (ask.id, std::mem::take(&mut ask.input));
            self.passwords.push(password);
            let files: Vec<_> = self.merge.iter().chain(&self.split_file).filter(|f| f.id == id).cloned().collect();
            self.inspect(ctx, &files);
        } else if !ask.checking && (cancel || dialog.should_close()) {
            self.ask = None;
        }
        if self.ask.is_none() {
            ctx.data_mut(|d| d.remove::<u64>(id));
        }
    }

    /// Recebe arquivos do seletor ou do arrastar e soltar, conforme a tela.
    fn add_files(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        if paths.is_empty() || self.busy() {
            return;
        }
        self.touch();
        let total = paths.len();
        let images = self.view == View::Images;
        let mut items: Vec<_> =
            paths.into_iter().filter(|p| if images { is_image(p) } else { ext(p) == "pdf" }).map(FileItem::new).collect();
        let ignored = total - items.len();
        if self.view == View::Split {
            items.truncate(1);
        }
        self.inspect(ctx, &items);
        if self.view == View::Split {
            if let Some(f) = items.pop() {
                self.split_dir = f.path.parent().map(Path::to_path_buf);
                self.split_file = Some(f);
            }
        } else {
            self.list(self.view).extend(items);
        }
        if ignored > 0 {
            let kind = if images { "imagens aceitas" } else { "PDF" };
            let text = format!("{} (só {kind}).", plural(ignored, "arquivo ignorado", "arquivos ignorados"));
            self.show_toast(ctx, text, None);
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context, text: String, undo: Option<(View, Vec<FileItem>)>) {
        self.toast = Some(Toast { text, undo, until: ctx.input(|i| i.time) + TOAST_SECS });
    }

    fn apply(&mut self, ctx: &egui::Context, action: ListAction) {
        self.touch();
        let view = self.view;
        let list = self.list(view);
        let before = list.clone();
        let text = match action {
            ListAction::Move(from, to) => {
                let f = list.remove(from);
                list.insert(to, f);
                return;
            }
            ListAction::Unlock(i) => {
                let (id, name) = (list[i].id, list[i].name.clone());
                self.ask_password(id, name);
                return;
            }
            ListAction::Remove(i) => format!("\"{}\" saiu da lista.", list.remove(i).name),
            ListAction::Clear => {
                list.clear();
                "Lista limpa.".into()
            }
        };
        self.show_toast(ctx, text, Some((view, before)));
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (view, ic, text) in [
            (View::Merge, Icon::Merge, "Unificar PDFs"),
            (View::Split, Icon::Split, "Separar PDF"),
            (View::Images, Icon::Images, "Imagens → PDF"),
        ] {
            if nav_item(ui, ic, text, self.view == view).clicked() && self.view != view {
                self.view = view;
                self.toast = None;
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            if nav_item(ui, Icon::Info, "Sobre", false).clicked() {
                self.show_about = true;
                self.show_dedication = false;
            }
            ui.add_space(6.0);
            let options =
                [(ThemePreference::System, "Sistema"), (ThemePreference::Light, "Claro"), (ThemePreference::Dark, "Escuro")];
            if segmented(ui, &mut self.theme, &options) {
                ui.ctx().set_theme(self.theme);
            }
        });
    }

    /// Faixa de resultado e rodapé. Retorna true se o botão principal foi acionado.
    fn bottom(&mut self, ui: &mut egui::Ui, footer: &Footer) -> bool {
        let p = palette(ui);
        let status = &self.status[self.view as usize];
        let clicked = egui::Panel::bottom("foot")
            .resizable(false)
            .exact_size(62.0)
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin::symmetric(24, 0)))
            .show(ui, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let busy = matches!(status, Status::Busy(_));
                    let clicked = primary(ui, &footer.label, footer.enabled && !busy).clicked();
                    ui.add_space(8.0);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if let Status::Busy(text) = status {
                            ui.add(egui::Spinner::new().size(18.0).color(p.acc));
                            ui.label(*text);
                        } else {
                            let color = if footer.enabled { p.ink } else { p.dim };
                            ui.add(egui::Label::new(egui::RichText::new(&footer.info).color(color)).wrap());
                        }
                    });
                    clicked
                })
                .inner
            })
            .inner;

        let (ok, text) = match status {
            Status::Done(o) => (true, &o.text),
            Status::Failed(e) => (false, e),
            _ => return clicked,
        };
        egui::Panel::bottom("note")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(70.0)
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin { left: 24, right: 24, top: 4, bottom: 12 }))
            .show(ui, |ui| {
                widgets::note_frame(&p, ok).show(ui, |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Status::Done(o) = status {
                            if button(ui, "Abrir pasta").clicked() {
                                reveal(o.file.as_deref(), &o.folder);
                            }
                            if let Some(f) = &o.file
                                && button(ui, "Abrir arquivo").clicked()
                            {
                                open(f);
                            }
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            icon(ui, if ok { Icon::Ok } else { Icon::Error }, 18.0, if ok { p.ok } else { p.err });
                            ui.add(egui::Label::new(text).wrap()).on_hover_text(text);
                        });
                    });
                });
            });
        clicked
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else { return };
        let left = toast.until - ctx.input(|i| i.time);
        if left <= 0.0 {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        let mut undo = false;
        egui::Area::new(egui::Id::unique("toast"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_BOTTOM, [92.0, -76.0])
            .show(ctx, |ui| {
                let p = palette(ui);
                egui::Frame::new().fill(p.toast).corner_radius(6).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let text = egui::RichText::new(&toast.text).color(p.toast_ink);
                        ui.add(egui::Label::new(text).extend());
                        if toast.undo.is_some() {
                            ui.spacing_mut().button_padding.x = 6.0;
                            let r = ui.add(egui::Button::new(strong("Desfazer").color(p.toast_act)).frame(false));
                            widgets::focus_ring(ui, &r);
                            undo = r.clicked();
                        }
                    });
                });
            });
        if undo && let Some((view, items)) = self.toast.take().and_then(|t| t.undo) {
            *self.list(view) = items;
        }
    }

    fn about_ui(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let modal = widgets::modal(ctx, "about").show(ctx, |ui| {
            ui.set_width(380.0);
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                let heart = egui::Image::new(&self.heart)
                    .fit_to_exact_size(vec2(72.0, 72.0))
                    .sense(egui::Sense::click())
                    .alt_text("Coração");
                if ui.add(heart).double_clicked() {
                    self.show_dedication = !self.show_dedication;
                }
                if self.show_dedication {
                    ui.label(egui::RichText::new(DEDICATION).italics());
                }
                ui.add_space(6.0);
                ui.label(title("PDF Tool"));
                ui.label(format!("Versão {}", env!("CARGO_PKG_VERSION")));
                ui.weak("Unifica, separa PDFs e converte imagens em PDF.");
                ui.add_space(12.0);
                button(ui, "Fechar").clicked()
            })
            .inner
        });
        if modal.inner || modal.should_close() {
            self.show_about = false;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);

        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !self.show_about && self.confirm_overwrite.is_none() && self.ask.is_none() {
            self.add_files(&ctx, dropped);
        }

        let p = palette(ui);
        egui::Panel::left("side")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(184.0)
            .frame(egui::Frame::new().fill(p.side).inner_margin(8))
            .show(ui, |ui| self.sidebar(ui));

        let footer = match self.view {
            View::Merge => self.merge_footer(),
            View::Split => self.split_footer(),
            View::Images => self.images_footer(),
        };
        let go = self.bottom(ui, &footer);

        let (heading, help) = match self.view {
            View::Merge => ("Unificar PDFs", "Junta vários PDFs em um só, na ordem da lista."),
            View::Split => ("Separar PDF", "Divide um PDF em arquivos menores."),
            View::Images => ("Imagens → PDF", "Cada imagem vira uma página. Aceita JPG, PNG, BMP, GIF, WEBP e TIFF."),
        };
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(self.view as usize).auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin { left: 24, right: 24, top: 18, bottom: 14 }).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(title(heading));
                    ui.weak(help);
                    ui.add_space(8.0);
                    let enabled = !self.busy();
                    ui.add_enabled_ui(enabled, |ui| match self.view {
                        View::Merge => self.merge_view(ui),
                        View::Split => self.split_view(ui),
                        View::Images => self.images_view(ui),
                    });
                });
            });
        });

        if go {
            match self.view {
                View::Merge => self.merge_go(&ctx),
                View::Split => self.split_go(&ctx),
                View::Images => self.images_go(&ctx),
            }
        }
        self.overwrite_ui(&ctx);
        self.password_ui(&ctx);
        self.toast_ui(&ctx);
        self.about_ui(&ctx);
    }
}

/// Diálogo "Salvar como" para PDF, garantindo a extensão.
fn ask_save(name: &str, near: Option<&FileItem>) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(name);
    if let Some(dir) = near.and_then(|f| f.path.parent()) {
        d = d.set_directory(dir);
    }
    d.save_file().map(|p| if ext(&p) == "pdf" { p } else { PathBuf::from(format!("{}.pdf", p.display())) })
}

/// Complemento do resumo quando a saída perde a proteção.
fn unprotected_note(protected: bool) -> &'static str {
    if protected { " e ficará sem senha" } else { "" }
}

fn saved(file: PathBuf) -> Outcome {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Outcome { text: format!("PDF salvo como {name}"), folder: file.parent().unwrap_or(Path::new(".")).to_path_buf(), file: Some(file) }
}

/// Traduz os erros mais comuns em uma orientação; o resto mostra o detalhe técnico.
fn explain(e: &anyhow::Error) -> String {
    let io = e.chain().find_map(|c| {
        c.downcast_ref::<std::io::Error>().or(match c.downcast_ref::<lopdf::Error>() {
            Some(lopdf::Error::IO(io)) => Some(io),
            _ => None,
        })
    });
    let why = match io {
        Some(io) if matches!(io.raw_os_error(), Some(32 | 33)) => {
            "o arquivo está aberto em outro programa. Feche-o e tente de novo.".into()
        }
        Some(io) if io.kind() == std::io::ErrorKind::PermissionDenied => "sem permissão para gravar nesta pasta. Escolha outra.".into(),
        Some(io) if io.kind() == std::io::ErrorKind::StorageFull => "o disco está cheio. Libere espaço e tente de novo.".into(),
        Some(io) if io.kind() == std::io::ErrorKind::NotFound => {
            "um arquivo ou pasta não foi encontrado. Ele pode ter sido movido ou apagado.".into()
        }
        _ => format!("{e:#}"),
    };
    format!("Não foi possível concluir: {why}")
}

/// Caminho completo: só o nome faria o Windows procurar primeiro na pasta do programa.
fn explorer() -> std::process::Command {
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
    std::process::Command::new(windows.join("explorer.exe"))
}

fn open(path: &Path) {
    let _ = explorer().arg(path).spawn();
}

/// Abre a pasta no Explorer, com o arquivo selecionado quando houver.
fn reveal(file: Option<&Path>, folder: &Path) {
    #[cfg(windows)]
    if let Some(f) = file {
        use std::os::windows::process::CommandExt;
        let _ = explorer().raw_arg(format!("/select,\"{}\"", f.display())).spawn();
        return;
    }
    let _ = file;
    open(folder);
}

fn ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}

fn is_image(p: &Path) -> bool {
    IMAGE_EXTS.contains(&ext(p).as_str())
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn human_size(bytes: u64) -> String {
    let kb = bytes as f64 / 1024.0;
    if kb < 1000.0 { format!("{} KB", kb.ceil()) } else { format!("{:.1} MB", kb / 1024.0).replace('.', ",") }
}

fn main() -> eframe::Result<()> {
    pdf_tool::harden();
    let icon = decode_png(APP_PNG);
    let (width, height) = icon.dimensions();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 620.0])
            .with_min_inner_size([640.0, 480.0])
            .with_icon(egui::IconData { rgba: icon.into_raw(), width, height }),
        ..Default::default()
    };
    eframe::run_native("PDF Tool", options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))))
}
