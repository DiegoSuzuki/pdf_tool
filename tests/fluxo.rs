//! Testes de ponta a ponta das funções, com PDFs montados na hora.
use lopdf::{Document, Object, Stream, dictionary};
use pdf_tool::{OpenError, PageSize, convert, merge, page_count, split};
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
    merge::run(&[b.clone(), a, b], &out, &[]).unwrap();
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
    split::run(&a, &d.join("p"), None, &[]).unwrap();
    assert_eq!(std::fs::read_dir(d.join("p")).unwrap().count(), 10);
    assert_eq!(labels(&d.join("p/a_07.pdf")), ["a-7"]);
    split::run(&a, &d.join("r"), Some("2-4,10"), &[]).unwrap();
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
    assert_eq!(page_count(&out, &[]), Ok(2));
}

#[test]
fn pdf_invalido_tem_mensagem() {
    let f = dir("bad").join("x.pdf");
    std::fs::write(&f, "nada").unwrap();
    assert!(page_count(&f, &[]).unwrap_err().to_string().contains("danificado"));
    assert!(page_count(Path::new("nao-existe.pdf"), &[]).unwrap_err().to_string().contains("abrir"));
}

/// PDF de 2 páginas cheio de itens que não podem vazar: tudo que é da página 2 ou do
/// documento leva "SEGREDO"; o que deve ficar na página 1 leva "PUBLICO".
fn make_sensitive(path: &Path) {
    let mut d = Document::with_version("1.7");
    let (root, p1, p2) = (d.new_object_id(), d.new_object_id(), d.new_object_id());
    let text = |s: &str| Object::string_literal(s);
    let image = |d: &mut Document, t: &str| {
        d.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1 }, t.into()))
    };
    let (i1, i2) = (image(&mut d, "IMAGEM_PUBLICO"), image(&mut d, "IMAGEM_SEGREDO"));
    // As duas páginas dividem a mesma lista de recursos.
    let shared = d.add_object(dictionary! { "XObject" => dictionary! { "Im1" => i1, "Im2" => i2 } });
    let layer = d.add_object(dictionary! { "Type" => "OCG", "Name" => text("camada") });
    let c1 = d.add_object(Stream::new(dictionary! {}, b"/Im1 Do % TEXTO_PUBLICO".to_vec()));
    let c2 = d.add_object(Stream::new(dictionary! {}, b"/Im2 Do % TEXTO_SEGREDO".to_vec()));
    let parent = d.new_object_id();
    let widget = |d: &mut Document, page: lopdf::ObjectId, v: &str| {
        d.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "Parent" => parent, "P" => page, "T" => text("nome"), "V" => text(v),
            "OC" => layer, "AA" => dictionary! { "K" => dictionary! { "S" => "JavaScript", "JS" => text("SEGREDO_SCRIPT") } },
        })
    };
    let (w1, w2) = (widget(&mut d, p1, "CAMPO_PUBLICO"), widget(&mut d, p2, "CAMPO_SEGREDO"));
    d.objects.insert(parent, dictionary! { "T" => text("pai"), "FT" => "Tx", "Kids" => vec![w1.into(), w2.into()] }.into());
    let link = |a: lopdf::Dictionary| Object::from(dictionary! { "Type" => "Annot", "Subtype" => "Link", "A" => a });
    let links = vec![
        w1.into(),
        link(dictionary! { "S" => "URI", "URI" => text("https://exemplo.com/PUBLICO") }),
        link(dictionary! { "S" => "Launch", "F" => text("SEGREDO.exe") }),
        link(dictionary! { "S" => "GoTo", "D" => vec![p2.into(), "Fit".into()] }),
    ];
    for (id, c, annots) in [(p1, c1, links), (p2, c2, vec![w2.into()])] {
        d.objects.insert(id, dictionary! { "Type" => "Page", "Parent" => root, "Contents" => c, "Annots" => annots }.into());
    }
    d.objects.insert(
        root,
        dictionary! {
            "Type" => "Pages", "Count" => 2, "Kids" => vec![p1.into(), p2.into()], "Resources" => shared,
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
        }
        .into(),
    );
    let tag = d.add_object(dictionary! { "S" => "P", "Pg" => p2, "ActualText" => text("SEGREDO_TAG") });
    let mark = d.add_object(dictionary! { "Title" => text("SEGREDO_MARCADOR"), "Dest" => vec![p2.into(), "Fit".into()] });
    let file = d.add_object(Stream::new(dictionary! { "Type" => "EmbeddedFile" }, b"SEGREDO_ANEXO".to_vec()));
    let cat = d.add_object(dictionary! {
        "Type" => "Catalog", "Pages" => root, "Outlines" => dictionary! { "First" => mark },
        "AcroForm" => dictionary! { "Fields" => vec![parent.into()] },
        "StructTreeRoot" => dictionary! { "Type" => "StructTreeRoot", "K" => tag },
        "Names" => dictionary! { "EmbeddedFiles" => dictionary! { "Names" => vec![text("a"), dictionary! { "EF" => dictionary! { "F" => file } }.into()] } },
        "OpenAction" => dictionary! { "S" => "JavaScript", "JS" => text("SEGREDO_SCRIPT") },
        "OCProperties" => dictionary! { "OCGs" => vec![layer.into()], "D" => dictionary! { "OFF" => vec![layer.into()] } },
    });
    let info = d.add_object(dictionary! { "Author" => text("SEGREDO_AUTOR") });
    d.trailer.set("Root", cat);
    d.trailer.set("Info", info);
    d.save(path).unwrap();
}

/// Todo o conteúdo do arquivo, descomprimido, em texto.
fn dump(path: &Path) -> String {
    let d = Document::load(path).unwrap();
    let mut s = format!("{:?}", d.trailer);
    for o in d.objects.values() {
        s += &match o {
            Object::Stream(x) => format!("{:?} {}", x.dict, String::from_utf8_lossy(&x.get_plain_content().unwrap())),
            o => format!("{o:?}"),
        };
    }
    s
}

#[test]
fn separar_nao_leva_nada_das_outras_paginas() {
    let d = dir("vaza");
    let f = d.join("f.pdf");
    make_sensitive(&f);
    assert!(dump(&f).contains("SEGREDO_AUTOR"), "o teste precisa enxergar os segredos no original");
    split::run(&f, &d, Some("1"), &[]).unwrap();
    let out = dump(&d.join("f_1.pdf"));
    assert!(!out.contains("SEGREDO"), "{out}");
    assert!(!out.contains("JavaScript"));
    for keep in ["TEXTO_PUBLICO", "IMAGEM_PUBLICO", "CAMPO_PUBLICO", "https://exemplo.com/PUBLICO", "pai_nome", "AcroForm"] {
        assert!(out.contains(keep), "perdeu {keep}: {out}");
    }
    // A camada oculta continua oculta.
    let doc = Document::load(d.join("f_1.pdf")).unwrap();
    let layers = doc.catalog().unwrap().get(b"OCProperties").unwrap().as_dict().unwrap().get(b"D").unwrap();
    assert_eq!(layers.as_dict().unwrap().get(b"OFF").unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn unificar_mantem_paginas_e_descarta_scripts_e_anexos() {
    let d = dir("vaza2");
    let (f, out) = (d.join("f.pdf"), d.join("o.pdf"));
    make_sensitive(&f);
    merge::run(&[f.clone(), f], &out, &[]).unwrap();
    let text = dump(&out);
    for gone in ["JavaScript", "SEGREDO_ANEXO", "SEGREDO_AUTOR", "SEGREDO_SCRIPT", "SEGREDO.exe"] {
        assert!(!text.contains(gone), "{gone}");
    }
    for keep in ["TEXTO_SEGREDO", "IMAGEM_SEGREDO", "CAMPO_SEGREDO", "GoTo"] {
        assert_eq!(text.matches(keep).count(), 2, "{keep}");
    }
}

#[test]
fn foto_perde_exif_e_mantem_a_imagem() {
    let d = dir("exif");
    let (j, out) = (d.join("a.jpg"), d.join("o.pdf"));
    let img = image::RgbImage::from_fn(64, 48, |x, y| image::Rgb([x as u8 * 3, y as u8 * 5, 90]));
    img.save(&j).unwrap();
    let mut b = std::fs::read(&j).unwrap();
    let before = image::load_from_memory(&b).unwrap();
    b.splice(2..2, [b"\xff\xe1\x00\x10".as_slice(), b"Exif\0\0GPSLUGAR"].concat());
    b.extend(b"depois do fim: GPSLUGAR");
    std::fs::write(&j, b).unwrap();
    convert::run(&[j], &out, PageSize::Image).unwrap();
    assert!(!String::from_utf8_lossy(&std::fs::read(&out).unwrap()).contains("GPSLUGAR"));
    let doc = Document::load(&out).unwrap();
    let jpeg = doc.objects.values().filter_map(|o| o.as_stream().ok()).find(|s| s.content.starts_with(b"\xff\xd8")).unwrap();
    assert_eq!(image::load_from_memory(&jpeg.content).unwrap(), before);
}

#[test]
fn senha_aes_256() {
    use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
    let d = dir("aes");
    let (f, out) = (d.join("f.pdf"), d.join("o.pdf"));
    make(&f, "a", 2, 300);
    let mut doc = Document::load(&f).unwrap();
    let filter: std::sync::Arc<dyn CryptFilter> = std::sync::Arc::new(Aes256CryptFilter);
    let version = lopdf::EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: [(b"StdCF".to_vec(), filter)].into(),
        file_encryption_key: &[7u8; 32],
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: "dono",
        user_password: "ação 1",
        permissions: lopdf::Permissions::all(),
    };
    let state = lopdf::EncryptionState::try_from(version).unwrap();
    doc.encrypt(&state).unwrap();
    doc.save(&f).unwrap();
    let right = ["errada".to_string(), "ação 1".to_string()];
    assert_eq!(page_count(&f, &[]), Err(OpenError::Locked { wrong: false }));
    assert_eq!(page_count(&f, &right[..1]), Err(OpenError::Locked { wrong: true }));
    merge::run(&[f.clone(), f], &out, &right).unwrap();
    assert_eq!(labels(&out), ["a-1", "a-2", "a-1", "a-2"]);
}
