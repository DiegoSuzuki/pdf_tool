//! Abertura de PDFs (com ou sem senha) e montagem de documentos novos.
//!
//! O documento de saída é montado do zero: entram só as páginas escolhidas e o que
//! elas usam. Anexos, scripts, metadados, marcadores e restos de outras páginas não
//! passam, nem escondidos.

use anyhow::Result;
use lopdf::{Dictionary, Document, Error, Object, ObjectId, Stream, StringFormat};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum OpenError {
    /// Protegido por senha; `wrong` indica que as senhas informadas não serviram.
    Locked { wrong: bool },
    Bad(String),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Locked { wrong: false } => f.write_str("PDF protegido por senha."),
            Self::Locked { wrong: true } => f.write_str("Senha incorreta."),
            Self::Bad(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for OpenError {}

/// Abre um PDF. Se ele tiver senha, tenta cada uma das informadas.
pub fn open(path: &Path, passwords: &[String]) -> Result<Document, OpenError> {
    let locked = |d: &Document| d.is_encrypted() && !d.was_encrypted();
    match Document::load(path) {
        Ok(doc) if !locked(&doc) => return Ok(doc),
        Ok(_) | Err(Error::InvalidPassword | Error::Decryption(_)) => {}
        Err(Error::IO(e)) => return Err(OpenError::Bad(format!("Não foi possível abrir o arquivo: {e}"))),
        Err(Error::UnsupportedSecurityHandler(_)) => {
            return Err(OpenError::Bad("Este PDF usa um tipo de proteção que o programa não abre.".into()));
        }
        Err(_) => return Err(OpenError::Bad("Não foi possível ler: arquivo danificado ou não é um PDF.".into())),
    }
    for p in passwords {
        if let Ok(doc) = Document::load_with_password(path, p)
            && !locked(&doc)
        {
            return Ok(doc);
        }
    }
    Err(OpenError::Locked { wrong: !passwords.is_empty() })
}

/// O que vale copiar de uma página; o resto não afeta a aparência.
const PAGE_KEYS: [&[u8]; 9] =
    [b"MediaBox", b"CropBox", b"BleedBox", b"TrimBox", b"ArtBox", b"Rotate", b"UserUnit", b"Contents", b"Group"];
/// Atributos que uma página pode herdar dos nós /Pages acima dela.
const INHERITED_PAGE: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];
/// Atributos que um campo de formulário pode herdar do campo pai.
const INHERITED_FIELD: [&[u8]; 9] = [b"FT", b"V", b"DV", b"Ff", b"DA", b"Q", b"Opt", b"MaxLen", b"TU"];
/// Nunca copiados: metadados, scripts e ligações com o resto do documento.
const DROP: [&[u8]; 8] =
    [b"Metadata", b"PieceInfo", b"StructParent", b"StructParents", b"AA", b"Parent", b"JS", b"EmbeddedFiles"];
const DROP_ANNOT: [&[u8]; 6] = [b"P", b"Popup", b"IRT", b"Kids", b"A", b"Dest"];
/// Anotações que carregam arquivos, mídia ou só fazem sentido com a original.
const BAD_ANNOTS: [&[u8]; 8] =
    [b"FileAttachment", b"RichMedia", b"Screen", b"Movie", b"Sound", b"3D", b"Popup", b"PrinterMark"];
/// Estruturas do documento de origem que nenhuma página pode arrastar junto.
const FOREIGN: [&[u8]; 8] =
    [b"Page", b"Pages", b"Catalog", b"StructTreeRoot", b"StructElem", b"Outlines", b"Filespec", b"EmbeddedFile"];

/// Limite de níveis ao subir por /Parent, contra ciclos em arquivos malformados.
const MAX_LEVELS: usize = 64;

pub struct Builder {
    out: Document,
    root: ObjectId,
    pages: Vec<Object>,
    fields: Vec<Object>,
    fonts: Dictionary,
    /// Camadas usadas e as que começam ocultas.
    layers: Vec<Object>,
    hidden: Vec<Object>,
}

impl Default for Builder {
    fn default() -> Self {
        let mut out = Document::with_version("1.5");
        let root = out.new_object_id();
        Self { out, root, pages: vec![], fields: vec![], fonts: Dictionary::new(), layers: vec![], hidden: vec![] }
    }
}

/// Cópia em andamento a partir de um documento de origem.
struct Copy<'a> {
    src: &'a Document,
    map: HashMap<ObjectId, ObjectId>,
    queue: VecDeque<ObjectId>,
    /// Todas as páginas da origem, mesmo as que não declaram /Type.
    src_pages: HashSet<ObjectId>,
}

impl Builder {
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Acrescenta ao fim as páginas indicadas do documento.
    pub fn add(&mut self, src: &Document, pages: &[ObjectId]) -> Result<()> {
        if src.version > self.out.version {
            self.out.version = src.version.clone();
        }
        let mut copy = Copy { src, map: HashMap::new(), queue: VecDeque::new(), src_pages: src.page_iter().collect() };
        // Os destinos vêm antes, para os links entre as páginas escolhidas funcionarem.
        for id in pages {
            let new = self.out.new_object_id();
            copy.map.insert(*id, new);
        }
        for id in pages {
            self.add_page(&mut copy, *id)?;
        }
        while let Some(id) = copy.queue.pop_front() {
            let new = copy.map[&id];
            let object = self.translate(&mut copy, &src.objects[&id]);
            self.out.objects.insert(new, object);
        }
        self.add_layers(&copy);
        Ok(())
    }

    fn add_page(&mut self, copy: &mut Copy, id: ObjectId) -> Result<()> {
        let src = copy.src;
        let new = copy.map[&id];
        let mut page = src.get_dictionary(id)?.clone();
        inherit(src, &mut page, &INHERITED_PAGE);

        let mut out = Dictionary::new();
        out.set("Type", "Page");
        out.set("Parent", self.root);
        for key in PAGE_KEYS {
            if let Ok(v) = page.get(key) {
                let v = self.translate(copy, v);
                out.set(key, v);
            }
        }
        let content: Option<Vec<u8>> = src
            .get_page_contents(id)
            .into_iter()
            .map(|c| src.get_object(c).and_then(Object::as_stream).and_then(Stream::get_plain_content).ok())
            .collect::<Option<Vec<_>>>()
            .map(|parts| parts.join(&b'\n'));
        let resources = resolve_dict(src, page.get(b"Resources").ok());
        let resources = resources.map(|r| used_resources(src, r, content.as_deref())).unwrap_or_default();
        let resources = self.translate_dict(copy, &resources);
        out.set("Resources", resources);

        let annots = page.get(b"Annots").ok().and_then(|a| resolve(src, a).as_array().ok()).cloned().unwrap_or_default();
        let annots: Vec<Object> = annots.iter().filter_map(|a| self.annotation(copy, a, new)).collect();
        if !annots.is_empty() {
            out.set("Annots", annots);
        }
        self.out.objects.insert(new, Object::Dictionary(out));
        self.pages.push(Object::Reference(new));
        Ok(())
    }

    fn annotation(&mut self, copy: &mut Copy, annot: &Object, page: ObjectId) -> Option<Object> {
        let src = copy.src;
        let mut dict = resolve(src, annot).as_dict().ok()?.clone();
        let subtype = dict.get(b"Subtype").and_then(Object::as_name).ok()?.to_vec();
        if BAD_ANNOTS.contains(&subtype.as_slice()) {
            return None;
        }
        let widget = subtype == b"Widget";
        if widget {
            // Cada campo passa a valer sozinho, sem o pai que pode citar outras páginas.
            let name = field_name(src, &dict);
            inherit(src, &mut dict, &INHERITED_FIELD);
            dict.set("T", Object::String(name, StringFormat::Literal));
            // Uma assinatura deixa de valer quando o arquivo muda.
            if dict.get(b"FT").and_then(Object::as_name).is_ok_and(|t| t == b"Sig") {
                dict.remove(b"V");
            }
        }
        let action = self.link_action(copy, &dict);
        for key in DROP_ANNOT {
            dict.remove(key);
        }
        let mut out = self.translate_dict(copy, &dict);
        out.set("P", page);
        if let Some(a) = action {
            out.set("A", a);
        }
        let id = self.out.add_object(out);
        if widget {
            self.fields.push(id.into());
            self.add_fonts(copy);
        }
        Some(id.into())
    }

    /// Só sobrevivem links para a web e para páginas que também foram copiadas.
    fn link_action(&mut self, copy: &mut Copy, annot: &Dictionary) -> Option<Dictionary> {
        let src = copy.src;
        let action = resolve_dict(src, annot.get(b"A").ok());
        let kind = action.and_then(|a| a.get(b"S").and_then(Object::as_name).ok());
        let mut out = Dictionary::new();
        if kind == Some(b"URI") {
            let uri = resolve(src, action?.get(b"URI").ok()?).as_str().ok()?;
            let lower = uri.to_ascii_lowercase();
            if !["http://", "https://", "mailto:"].iter().any(|s| lower.starts_with(s.as_bytes())) {
                return None;
            }
            out.set("S", "URI");
            out.set("URI", Object::String(uri.to_vec(), StringFormat::Literal));
            return Some(out);
        }
        let dest = if kind == Some(b"GoTo") { action?.get(b"D").ok()? } else { annot.get(b"Dest").ok()? };
        let dest = resolve(src, dest).as_array().ok()?;
        let target = dest.first()?.as_reference().ok()?;
        if !copy.src_pages.contains(&target) || !copy.map.contains_key(&target) {
            return None;
        }
        out.set("S", "GoTo");
        let dest: Vec<Object> = dest.iter().map(|o| self.translate(copy, o)).collect();
        out.set("D", dest);
        Some(out)
    }

    /// Fontes padrão do formulário, usadas ao preencher os campos.
    fn add_fonts(&mut self, copy: &mut Copy) {
        let src = copy.src;
        let form = src.catalog().ok().and_then(|c| resolve_dict(src, c.get(b"AcroForm").ok()));
        let dr = form.and_then(|f| resolve_dict(src, f.get(b"DR").ok()));
        let Some(fonts) = dr.and_then(|d| resolve_dict(src, d.get(b"Font").ok())) else { return };
        for (name, font) in fonts.iter() {
            if !self.fonts.has(name) {
                let font = self.translate(copy, font);
                self.fonts.set(name.clone(), font);
            }
        }
    }

    /// Mantém ocultas as camadas que estavam ocultas.
    fn add_layers(&mut self, copy: &Copy) {
        let src = copy.src;
        let props = src.catalog().ok().and_then(|c| resolve_dict(src, c.get(b"OCProperties").ok()));
        let config = props.and_then(|p| resolve_dict(src, p.get(b"D").ok()));
        let refs = |key: &[u8]| -> HashSet<ObjectId> {
            let list = config.and_then(|c| c.get(key).ok()).and_then(|l| resolve(src, l).as_array().ok());
            list.into_iter().flatten().filter_map(|o| o.as_reference().ok()).collect()
        };
        let (on, off) = (refs(b"ON"), refs(b"OFF"));
        let base_off = config.and_then(|c| c.get(b"BaseState").and_then(Object::as_name).ok()) == Some(b"OFF");
        let mut found: Vec<_> = copy.map.iter().filter(|(id, _)| src.get_dictionary(**id).is_ok_and(|d| d.has_type(b"OCG"))).collect();
        found.sort();
        for (id, new) in found {
            self.layers.push((*new).into());
            if off.contains(id) || (base_off && !on.contains(id)) {
                self.hidden.push((*new).into());
            }
        }
    }

    fn translate(&mut self, copy: &mut Copy, object: &Object) -> Object {
        match object {
            Object::Reference(id) => self.reference(copy, *id),
            Object::Array(list) => Object::Array(list.iter().map(|o| self.translate(copy, o)).collect()),
            Object::Dictionary(d) => Object::Dictionary(self.translate_dict(copy, d)),
            Object::Stream(s) => {
                let mut dict = s.dict.clone();
                dict.remove(b"Length");
                // Formulários gráficos e padrões têm os próprios recursos.
                if let Some(r) = resolve_dict(copy.src, s.dict.get(b"Resources").ok()) {
                    dict.set("Resources", used_resources(copy.src, r, s.get_plain_content().ok().as_deref()));
                }
                let dict = self.translate_dict(copy, &dict);
                Object::Stream(Stream::new(dict, s.content.clone()))
            }
            other => other.clone(),
        }
    }

    fn translate_dict(&mut self, copy: &mut Copy, dict: &Dictionary) -> Dictionary {
        let mut out = Dictionary::new();
        for (key, value) in dict.iter().filter(|(k, _)| !DROP.contains(&k.as_slice())) {
            let value = self.translate(copy, value);
            out.set(key.clone(), value);
        }
        out
    }

    fn reference(&mut self, copy: &mut Copy, id: ObjectId) -> Object {
        if let Some(new) = copy.map.get(&id) {
            return Object::Reference(*new);
        }
        let Some(target) = copy.src.objects.get(&id) else { return Object::Null };
        let dict = match target {
            Object::Dictionary(d) => Some(d),
            Object::Stream(s) => Some(&s.dict),
            _ => None,
        };
        if copy.src_pages.contains(&id) || dict.is_some_and(|d| FOREIGN.iter().any(|t| d.has_type(t))) {
            return Object::Null;
        }
        let new = self.out.new_object_id();
        copy.map.insert(id, new);
        copy.queue.push_back(id);
        Object::Reference(new)
    }

    pub fn save(mut self, path: &Path) -> Result<()> {
        let mut pages = Dictionary::new();
        pages.set("Type", "Pages");
        pages.set("Count", self.pages.len() as i64);
        pages.set("Kids", self.pages);
        self.out.objects.insert(self.root, Object::Dictionary(pages));

        let mut catalog = Dictionary::new();
        catalog.set("Type", "Catalog");
        catalog.set("Pages", self.root);
        if !self.fields.is_empty() {
            let (mut form, mut dr) = (Dictionary::new(), Dictionary::new());
            form.set("Fields", self.fields);
            dr.set("Font", self.fonts);
            form.set("DR", dr);
            catalog.set("AcroForm", form);
        }
        if !self.layers.is_empty() {
            let (mut props, mut config) = (Dictionary::new(), Dictionary::new());
            config.set("Order", self.layers.clone());
            config.set("OFF", self.hidden);
            props.set("OCGs", self.layers);
            props.set("D", config);
            catalog.set("OCProperties", props);
        }
        let catalog = self.out.add_object(catalog);
        self.out.trailer.set("Root", catalog);
        self.out.compress();
        self.out.save(path)?;
        Ok(())
    }
}

fn resolve<'a>(doc: &'a Document, object: &'a Object) -> &'a Object {
    doc.dereference(object).map_or(object, |(_, o)| o)
}

fn resolve_dict<'a>(doc: &'a Document, object: Option<&'a Object>) -> Option<&'a Dictionary> {
    resolve(doc, object?).as_dict().ok()
}

/// Os dicionários acima deste, seguindo /Parent.
fn ancestors<'a>(doc: &'a Document, dict: &Dictionary) -> Vec<&'a Dictionary> {
    let up = |d: &Dictionary| d.get(b"Parent").and_then(Object::as_reference).and_then(|id| doc.get_dictionary(id)).ok();
    std::iter::successors(up(dict), |d| up(d)).take(MAX_LEVELS).collect()
}

fn inherit(doc: &Document, dict: &mut Dictionary, keys: &[&[u8]]) {
    for node in ancestors(doc, dict) {
        for key in keys {
            if !dict.has(key)
                && let Ok(v) = node.get(key)
            {
                dict.set(key.to_vec(), v.clone());
            }
        }
    }
}

/// Nome completo do campo, com os nomes dos pais.
fn field_name(doc: &Document, dict: &Dictionary) -> Vec<u8> {
    let own = |d: &Dictionary| d.get(b"T").ok().and_then(|t| resolve(doc, t).as_str().ok()).map(<[u8]>::to_vec);
    let mut parts: Vec<_> = own(dict).into_iter().chain(ancestors(doc, dict).into_iter().filter_map(own)).collect();
    // Nomes em UTF-16 não podem ser emendados byte a byte; vale o mais próximo.
    if parts.iter().any(|p| p.starts_with(&[0xfe, 0xff])) {
        parts.truncate(1);
    }
    parts.reverse();
    parts.join(&b'_')
}

/// Nomes (/Nome) citados em um conteúdo. Pode sobrar algum a mais, nunca faltar.
fn names_in(content: &[u8], names: &mut HashSet<Vec<u8>>) {
    let mut i = 0;
    while i < content.len() {
        i += 1;
        if content[i - 1] != b'/' {
            continue;
        }
        let mut name = vec![];
        while let Some(&c) = content.get(i) {
            if c.is_ascii_whitespace() || c == 0 || b"()<>[]{}/%".contains(&c) {
                break;
            }
            let hex = content.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
            match hex {
                Some(byte) if c == b'#' => {
                    name.push(byte);
                    i += 3;
                }
                _ => {
                    name.push(c);
                    i += 1;
                }
            }
        }
        names.insert(name);
    }
}

/// Só os recursos que o conteúdo usa: é comum todas as páginas dividirem uma lista
/// única, e sem isto as imagens das páginas removidas iriam junto.
fn used_resources(doc: &Document, resources: &Dictionary, content: Option<&[u8]>) -> Dictionary {
    // Conteúdo ilegível: melhor manter tudo do que estragar a página.
    let Some(content) = content else { return resources.clone() };
    let mut names = HashSet::new();
    names_in(content, &mut names);

    // Formulários gráficos e fontes Type 3 sem recursos próprios usam os da página.
    let mut seen: HashSet<Vec<u8>> = HashSet::new();
    loop {
        let before = names.len();
        for category in [&b"XObject"[..], b"Pattern", b"Font"] {
            let Some(entries) = resolve_dict(doc, resources.get(category).ok()) else { continue };
            for (name, value) in entries.iter().filter(|(n, _)| names.contains(*n)).collect::<Vec<_>>() {
                if !seen.insert([category, name].concat()) {
                    continue;
                }
                match resolve(doc, value) {
                    Object::Stream(s) if !s.dict.has(b"Resources") && !s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|t| t == b"Image") => {
                        match s.get_plain_content() {
                            Ok(c) => names_in(&c, &mut names),
                            Err(_) => return resources.clone(),
                        }
                    }
                    Object::Dictionary(font) if !font.has(b"Resources") => {
                        for (_, glyph) in resolve_dict(doc, font.get(b"CharProcs").ok()).into_iter().flat_map(|d| d.iter()) {
                            if let Ok(Ok(c)) = resolve(doc, glyph).as_stream().map(Stream::get_plain_content) {
                                names_in(&c, &mut names);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if names.len() == before {
            break;
        }
    }

    let mut out = Dictionary::new();
    for (category, value) in resources.iter() {
        let Ok(entries) = resolve(doc, value).as_dict() else {
            out.set(category.clone(), value.clone());
            continue;
        };
        let mut kept = Dictionary::new();
        for (name, v) in entries.iter() {
            // Os espaços de cor padrão valem sem serem citados.
            if names.contains(name) || name.starts_with(b"Default") {
                kept.set(name.clone(), v.clone());
            }
        }
        out.set(category.clone(), kept);
    }
    out
}
