//! Testes de ponta a ponta das funções, com PDFs montados na hora.
use lopdf::{Document, Object, Stream, dictionary};
use pdf_tool::{PageSize, convert, merge, page_count, split};
use std::path::{Path, PathBuf};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pdf_tool_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// PDF cujas páginas têm MediaBox herdado e conteúdo "% rótulo-N".
fn make(path: &Path, label: &str, pages: u32, width: i64) {
    let mut doc = Document::with_version("1.5");
    let root = doc.new_object_id();
    // Páginas criadas de trás para a frente: os ids não seguem a ordem.
    let mut kids: Vec<Object> = (1..=pages)
        .rev()
        .map(|n| {
            let c = doc.add_object(Stream::new(dictionary! {}, format!("% {label}-{n}\n").into_bytes()));
            doc.add_object(dictionary! { "Type" => "Page", "Parent" => root, "Contents" => c }).into()
        })
        .collect();
    kids.reverse();
    doc.objects.insert(
        root,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => pages,
            "MediaBox" => vec![0.into(), 0.into(), width.into(), 500.into()],
        }),
    );
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    doc.trailer.set("Root", cat);
    doc.save(path).unwrap();
}

fn labels(path: &Path) -> Vec<String> {
    let doc = Document::load(path).unwrap();
    let text = |id| String::from_utf8(doc.get_page_content(id)).unwrap();
    doc.page_iter().map(|id| text(id).trim().trim_start_matches("% ").to_string()).collect()
}

#[test]
fn unificar_mantem_ordem_e_tamanho_de_cada_pagina() {
    let d = dir("merge");
    let (a, b, out) = (d.join("a.pdf"), d.join("b.pdf"), d.join("o.pdf"));
    make(&a, "a", 3, 300);
    make(&b, "b", 2, 700);
    merge::run(&[b.clone(), a, b], &out).unwrap();
    assert_eq!(labels(&out), ["b-1", "b-2", "a-1", "a-2", "a-3", "b-1", "b-2"]);

    let doc = Document::load(&out).unwrap();
    let widths: Vec<i64> = doc
        .page_iter()
        .map(|id| doc.get_dictionary(id).unwrap().get(b"MediaBox").unwrap().as_array().unwrap()[2].as_i64().unwrap())
        .collect();
    assert_eq!(widths, [700, 700, 300, 300, 300, 700, 700]);
}

#[test]
fn separar_por_pagina_e_por_intervalo() {
    let d = dir("split");
    let a = d.join("a.pdf");
    make(&a, "a", 10, 300);
    split::run(&a, &d.join("p"), None).unwrap();
    assert_eq!(std::fs::read_dir(d.join("p")).unwrap().count(), 10);
    assert_eq!(labels(&d.join("p/a_07.pdf")), ["a-7"]);
    split::run(&a, &d.join("r"), Some("2-4,10")).unwrap();
    assert_eq!(labels(&d.join("r/a_02-04.pdf")), ["a-2", "a-3", "a-4"]);
    assert_eq!(labels(&d.join("r/a_10.pdf")), ["a-10"]);
}

#[test]
fn converter_imagens() {
    let d = dir("img");
    let (j, p, out) = (d.join("a.jpg"), d.join("b.png"), d.join("o.pdf"));
    image::RgbImage::from_pixel(40, 30, image::Rgb([9, 99, 200])).save(&j).unwrap();
    image::RgbaImage::from_pixel(40, 30, image::Rgba([9, 99, 200, 90])).save(&p).unwrap();
    convert::run(&[j, p], &out, PageSize::A4).unwrap();
    assert_eq!(page_count(&out), Ok(2));
}

#[test]
fn pdf_invalido_tem_mensagem() {
    let f = dir("bad").join("x.pdf");
    std::fs::write(&f, "nada").unwrap();
    assert!(page_count(&f).unwrap_err().contains("danificado"));
    assert!(page_count(Path::new("nao-existe.pdf")).unwrap_err().contains("abrir"));
}
