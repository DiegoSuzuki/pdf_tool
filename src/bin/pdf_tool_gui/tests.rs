//! Usa a interface de verdade, sem abrir janela: cliques, teclado e arrastar.

use super::*;
use egui_kittest::{Harness, kittest::Queryable};
use std::time::{Duration, Instant};

type H = Harness<'static, App>;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pdf_tool_gui_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn images(d: &Path, n: u32) -> Vec<PathBuf> {
    (1..=n)
        .map(|i| {
            let p = d.join(format!("foto {i}.png"));
            image::RgbImage::from_pixel(90, 40 + 20 * i, image::Rgb([(i * 60) as u8, 120, 170])).save(&p).unwrap();
            p
        })
        .collect()
}

fn pdf(d: &Path, name: &str, pages: u32) -> PathBuf {
    let p = d.join(name);
    pdf_tool::convert::run(&images(d, pages), &p, PageSize::A4).unwrap();
    p
}

fn harness(size: [f32; 2], dark: bool) -> H {
    let mut h = Harness::builder().with_size(size).with_step_dt(0.05).wgpu().build_eframe(|cc| App::new(&cc.egui_ctx));
    let theme = if dark { ThemePreference::Dark } else { ThemePreference::Light };
    h.ctx.set_theme(theme);
    h.state_mut().theme = theme;
    h.run_steps(3);
    h
}

fn wait(h: &mut H, done: impl Fn(&App) -> bool) {
    let start = Instant::now();
    loop {
        h.run_steps(1);
        if done(h.state()) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "tempo esgotado");
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(3);
}

fn add(h: &mut H, files: Vec<PathBuf>) {
    let ctx = h.ctx.clone();
    h.state_mut().add_files(&ctx, files);
    wait(h, |a| a.merge.iter().chain(&a.images).chain(&a.split_file).all(|f| f.state != FileState::Loading));
}

fn finish(h: &mut H) {
    wait(h, |a| !matches!(a.status[a.view as usize], Status::Busy(_)));
}

fn click(h: &mut H, label: &str) {
    // O primeiro: a barra lateral vem antes do botão principal de mesmo nome.
    h.get_all_by_label(label).next().unwrap().click();
    h.run_steps(4);
}

fn names(h: &H) -> Vec<&str> {
    h.state().merge.iter().map(|f| f.name.as_str()).collect()
}

/// Com PDF_TOOL_SHOTS definido, grava a tela nessa pasta.
fn shot(h: &mut H, name: &str) {
    if let Ok(d) = std::env::var("PDF_TOOL_SHOTS") {
        h.render().unwrap().save(Path::new(&d).join(format!("{name}.png"))).unwrap();
    }
}

#[test]
fn unificar_do_inicio_ao_fim() {
    let d = dir("merge");
    let mut h = harness([900.0, 620.0], false);
    h.get_by_label("Adicione pelo menos 2 PDFs.");
    shot(&mut h, "01-vazio");

    let files = vec![pdf(&d, "a.pdf", 2), pdf(&d, "b.pdf", 3), pdf(&d, "c.pdf", 1)];
    add(&mut h, files);
    h.get_by_label("O PDF final terá 6 páginas.");
    shot(&mut h, "02-unificar");

    click(&mut h, "Mover a.pdf para baixo");
    assert_eq!(names(&h), ["b.pdf", "a.pdf", "c.pdf"]);
    assert!(h.get_by_label("Mover a.pdf para baixo").is_focused());
    // O foco segue o item: Enter move de novo e, no fim da lista, passa para a outra seta.
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(names(&h), ["b.pdf", "c.pdf", "a.pdf"]);
    assert!(h.get_by_label("Mover a.pdf para cima").is_focused());

    click(&mut h, "Remover c.pdf da lista");
    assert_eq!(names(&h), ["b.pdf", "a.pdf"]);
    shot(&mut h, "03-desfazer");
    click(&mut h, "Desfazer");
    assert_eq!(names(&h), ["b.pdf", "c.pdf", "a.pdf"]);
    click(&mut h, "Limpar lista");
    assert!(names(&h).is_empty());
    click(&mut h, "Desfazer");

    let (ctx, out) = (h.ctx.clone(), d.join("final.pdf"));
    h.state_mut().merge_to(&ctx, out.clone());
    finish(&mut h);
    h.get_by_label("PDF salvo como final.pdf");
    h.get_by_label("Abrir arquivo");
    assert_eq!(pdf_tool::page_count(&out, &[]), Ok(6));
    shot(&mut h, "04-sucesso");
}

#[test]
fn arrastar_reordena() {
    let d = dir("drag");
    let mut h = harness([900.0, 620.0], false);
    let files = vec![pdf(&d, "a.pdf", 1), pdf(&d, "b.pdf", 1), pdf(&d, "c.pdf", 1)];
    add(&mut h, files);
    let y = |n: &str| h.get_by_label(&format!("Remover {n} da lista")).rect().center().y;
    let (ya, yc) = (y("a.pdf"), y("c.pdf"));
    let x = 184.0 + 24.0 + 19.0;
    h.hover_at(egui::pos2(x, ya));
    h.run_steps(2);
    h.drag_at(egui::pos2(x, ya));
    h.run_steps(2);
    h.hover_at(egui::pos2(x, yc));
    h.run_steps(2);
    h.hover_at(egui::pos2(x, yc + 20.0));
    h.run_steps(2);
    shot(&mut h, "05-arrastando");
    h.drop_at(egui::pos2(x, yc + 20.0));
    h.run_steps(3);
    assert_eq!(names(&h), ["b.pdf", "c.pdf", "a.pdf"]);
}

#[test]
fn arquivo_invalido_bloqueia_e_explica() {
    let d = dir("bad");
    let (bad, txt) = (d.join("ruim.pdf"), d.join("nota.txt"));
    std::fs::write(&bad, "nada").unwrap();
    std::fs::write(&txt, "nada").unwrap();
    let mut h = harness([900.0, 620.0], true);
    let files = vec![pdf(&d, "bom.pdf", 1), bad, txt];
    add(&mut h, files);
    h.get_by_label("Remova o arquivo com erro para continuar.");
    h.get_by_label("1 arquivo ignorado (só PDF).");
    shot(&mut h, "06-erro-escuro");
}

#[test]
fn separar_valida_e_confirma_substituicao() {
    use egui::accesskit::Role;
    let d = dir("split");
    let mut h = harness([900.0, 620.0], false);
    click(&mut h, "Separar PDF");
    let f = pdf(&d, "doc.pdf", 4);
    add(&mut h, vec![f]);
    h.get_by_label("Gerar 4 arquivos");
    click(&mut h, "Por intervalos de páginas");
    h.get_by_label("Digite os intervalos que quer separar.");

    h.get_by_role(Role::TextInput).focus();
    h.run_steps(2);
    h.get_by_role(Role::TextInput).type_text("1-2,9");
    h.run_steps(3);
    h.get_by_label("\"9\" passa do fim do PDF. Use no máximo 4.");
    shot(&mut h, "07-intervalo-invalido");
    h.state_mut().split_ranges = "1-2, 4".into();
    h.run_steps(3);
    h.get_by_label("doc_1-2.pdf");

    click(&mut h, "Gerar 2 arquivos");
    finish(&mut h);
    assert_eq!(pdf_tool::page_count(&d.join("doc_1-2.pdf"), &[]), Ok(2));
    shot(&mut h, "08-separado");

    // De novo: os arquivos já existem.
    std::fs::write(d.join("doc_4.pdf"), "meu").unwrap();
    click(&mut h, "Gerar 2 arquivos");
    h.get_by_label("Substituir 2 arquivos?");
    shot(&mut h, "09-substituir");
    click(&mut h, "Cancelar");
    assert_eq!(std::fs::read(d.join("doc_4.pdf")).unwrap(), b"meu");
    click(&mut h, "Gerar 2 arquivos");
    click(&mut h, "Substituir");
    finish(&mut h);
    assert_eq!(pdf_tool::page_count(&d.join("doc_4.pdf"), &[]), Ok(1));
}

#[test]
fn imagens_e_erro_ao_salvar() {
    let d = dir("img");
    let mut h = harness([640.0, 480.0], true);
    click(&mut h, "Imagens → PDF");
    add(&mut h, images(&d, 3));
    h.get_by_label("Converter 3 imagens…");
    shot(&mut h, "10-imagens-minimo");
    let (ctx, out) = (h.ctx.clone(), d.join("nao-existe").join("x.pdf"));
    h.state_mut().images_to(&ctx, out);
    finish(&mut h);
    let Status::Failed(e) = &h.state().status[View::Images as usize] else { panic!("deveria falhar") };
    assert!(e.contains("não foi encontrado"), "{e}");
    shot(&mut h, "11-falha-ao-salvar");
    let (ctx, out) = (h.ctx.clone(), d.join("ok.pdf"));
    h.state_mut().images_to(&ctx, out.clone());
    finish(&mut h);
    assert_eq!(pdf_tool::page_count(&out, &[]), Ok(3));
}

#[cfg(windows)]
#[test]
fn arquivo_aberto_em_outro_programa() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = dir("lock");
    let out = d.join("preso.pdf");
    let _lock = std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(&out).unwrap();
    let e = pdf_tool::convert::run(&images(&d, 1), &out, PageSize::A4).unwrap_err();
    assert!(explain(&e).contains("aberto em outro programa"), "{}", explain(&e));
}

#[test]
fn sobre_mostra_dedicatoria_com_dois_cliques() {
    let mut h = harness([640.0, 480.0], false);
    click(&mut h, "Sobre");
    assert!(h.query_by_label(DEDICATION).is_none());
    h.get_by_label("Coração").click();
    h.get_by_label("Coração").click();
    h.run_steps(4);
    h.get_by_label(DEDICATION);
    shot(&mut h, "12-sobre");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!h.state().show_about);
}

/// Copia um PDF protegendo-o com senha.
fn lock(src: &Path, name: &str, password: &str) -> PathBuf {
    let mut doc = lopdf::Document::load(src).unwrap();
    let id = lopdf::Object::string_literal("0123456789abcdef");
    doc.trailer.set("ID", vec![id.clone(), id]);
    let version = lopdf::EncryptionVersion::V2 {
        document: &doc,
        owner_password: "dono",
        user_password: password,
        key_length: 128,
        permissions: lopdf::Permissions::all(),
    };
    let state = lopdf::EncryptionState::try_from(version).unwrap();
    doc.encrypt(&state).unwrap();
    let out = src.with_file_name(name);
    doc.save(&out).unwrap();
    out
}

#[test]
fn senha_errada_certa_e_reaproveitada() {
    use egui::accesskit::Role;
    let d = dir("senha");
    let mut h = harness([900.0, 620.0], false);
    let a = pdf(&d, "a.pdf", 2);
    let files = vec![a.clone(), lock(&a, "b.pdf", "Segredo1"), lock(&a, "c.pdf", "Segredo1")];
    add(&mut h, files);
    h.get_by_label("Digite a senha do arquivo protegido para continuar.");
    shot(&mut h, "13-protegido");

    click(&mut h, "Digitar senha…");
    let field = h.get_by_role(Role::PasswordInput);
    assert!(field.is_focused());
    field.type_text("errada");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    wait(&mut h, |a| a.ask.as_ref().is_some_and(|a| a.wrong));
    h.get_by_label("Senha incorreta. Confira maiúsculas e minúsculas.");
    assert!(h.state().passwords.is_empty());
    shot(&mut h, "14-senha-errada");

    h.get_by_role(Role::PasswordInput).focus();
    h.run_steps(2);
    h.get_by_role(Role::PasswordInput).type_text("Segredo1");
    h.run_steps(2);
    click(&mut h, "Abrir");
    // A senha de b.pdf abre também c.pdf.
    wait(&mut h, |a| a.ask.is_none() && a.merge.iter().all(|f| f.state == FileState::Ready(2)));
    h.get_by_label("O PDF final terá 6 páginas e ficará sem senha.");

    let (ctx, out) = (h.ctx.clone(), d.join("livre.pdf"));
    h.state_mut().merge_to(&ctx, out.clone());
    finish(&mut h);
    assert_eq!(pdf_tool::page_count(&out, &[]), Ok(6));
}

#[test]
fn separar_com_senha() {
    let d = dir("senha2");
    let mut h = harness([640.0, 480.0], true);
    click(&mut h, "Separar PDF");
    let a = pdf(&d, "a.pdf", 2);
    let b = lock(&a, "b.pdf", "x y");
    add(&mut h, vec![b]);
    h.get_by_label("Digite a senha para continuar.");
    click(&mut h, "Digitar senha…");
    h.get_by_role(egui::accesskit::Role::PasswordInput).type_text("x y");
    h.run_steps(2);
    shot(&mut h, "15-senha-escuro");
    click(&mut h, "Abrir");
    wait(&mut h, |a| a.ask.is_none());
    h.get_by_label("Os arquivos gerados ficarão sem senha.");
    click(&mut h, "Gerar 2 arquivos");
    finish(&mut h);
    assert_eq!(pdf_tool::page_count(&d.join("b_2.pdf"), &[]), Ok(1));
}
