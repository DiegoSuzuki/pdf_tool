use anyhow::{Context, Result, bail};
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Atributos que uma página pode herdar dos nós /Pages acima dela.
const INHERITABLE: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Copia a página já com os atributos herdados, pois a árvore original é descartada.
fn flatten_page(doc: &Document, id: ObjectId) -> Result<Dictionary> {
    let mut page = doc.get_dictionary(id)?.clone();
    let mut parent = page.get(b"Parent").and_then(Object::as_reference).ok();
    // O limite evita laço infinito em arquivos malformados.
    for _ in 0..64 {
        let Some(node) = parent.and_then(|p| doc.get_dictionary(p).ok()) else { break };
        for key in INHERITABLE {
            if !page.has(key)
                && let Ok(value) = node.get(key)
            {
                page.set(key, value.clone());
            }
        }
        parent = node.get(b"Parent").and_then(Object::as_reference).ok();
    }
    Ok(page)
}

pub fn run(inputs: &[PathBuf], output: &PathBuf) -> Result<()> {
    let mut max_id = 1;
    let mut pages: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut out = Document::with_version("1.5");

    for path in inputs {
        let mut doc = Document::load(path)
            .with_context(|| format!("falha ao abrir {}", path.display()))?;
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        for (_, id) in doc.get_pages() {
            pages.insert(id, Object::Dictionary(flatten_page(&doc, id)?));
        }
        objects.extend(doc.objects);
    }

    let mut catalog: Option<(ObjectId, Object)> = None;
    let mut pages_root: Option<ObjectId> = None;

    for (id, obj) in &objects {
        match obj.type_name().unwrap_or_default() {
            b"Catalog" => {
                catalog = Some((catalog.as_ref().map_or(*id, |(i, _)| *i), obj.clone()));
            }
            b"Pages" => {
                pages_root.get_or_insert(*id);
            }
            b"Page" | b"Outlines" | b"Outline" => {}
            _ => {
                out.objects.insert(*id, obj.clone());
            }
        }
    }

    let Some(pages_id) = pages_root else { bail!("nenhum nó /Pages encontrado") };
    let Some((catalog_id, catalog_obj)) = catalog else { bail!("nenhum /Catalog encontrado") };

    for (id, obj) in &pages {
        if let Ok(d) = obj.as_dict() {
            let mut d = d.clone();
            d.set("Parent", pages_id);
            out.objects.insert(*id, Object::Dictionary(d));
        }
    }

    let mut root = Dictionary::new();
    root.set("Type", "Pages");
    root.set("Count", pages.len() as u32);
    root.set("Kids", pages.keys().map(|id| Object::Reference(*id)).collect::<Vec<_>>());
    out.objects.insert(pages_id, Object::Dictionary(root));

    if let Ok(d) = catalog_obj.as_dict() {
        let mut d: Dictionary = d.clone();
        d.set("Pages", pages_id);
        d.remove(b"Outlines");
        out.objects.insert(catalog_id, Object::Dictionary(d));
    }

    out.trailer.set("Root", catalog_id);
    out.max_id = out.objects.len() as u32;
    out.renumber_objects();
    out.adjust_zero_pages();
    out.compress();
    out.save(output)?;

    println!("{} páginas unificadas em {}", pages.len(), output.display());
    Ok(())
}
