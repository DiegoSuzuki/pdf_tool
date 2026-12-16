use crate::PageSize;
use anyhow::{Context, Result};
use flate2::{Compression, write::ZlibEncoder};
use image::{ColorType, DynamicImage, ImageFormat, ImageReader};
use lopdf::{Dictionary, Document, Object, Stream, dictionary};
use std::io::Write;
use std::path::{Path, PathBuf};

struct Prepared {
    width: u32,
    height: u32,
    color_space: &'static str,
    filter: &'static str,
    data: Vec<u8>,
    /// Canal alfa (cinza 8 bits, já comprimido com Flate), se houver
    smask: Option<Vec<u8>>,
}

fn deflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
    e.write_all(data)?;
    Ok(e.finish()?)
}

/// Lê e decodifica uma imagem, devolvendo também os bytes originais.
pub fn decode(path: &Path) -> Result<(Vec<u8>, Option<ImageFormat>, DynamicImage)> {
    let bytes = std::fs::read(path).with_context(|| format!("falha ao ler {}", path.display()))?;
    let reader = ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format()?;
    let format = reader.format();
    let img = reader.decode().with_context(|| format!("imagem inválida: {}", path.display()))?;
    Ok((bytes, format, img))
}

/// Tira do JPEG tudo que não é imagem: EXIF (localização, data, câmera), miniaturas e
/// comentários. None se a estrutura não for a esperada; aí a imagem é recomprimida.
fn strip_jpeg(b: &[u8]) -> Option<Vec<u8>> {
    if !b.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut out = vec![0xff, 0xd8];
    let mut i = 2;
    loop {
        if *b.get(i)? != 0xff {
            return None;
        }
        let marker = *b.get(i + 1)?;
        match marker {
            0xff => {
                i += 1;
                continue;
            }
            // Fim da imagem: o que vier depois (vídeo, outras fotos) não entra.
            0xd9 => {
                out.extend([0xff, 0xd9]);
                return Some(out);
            }
            _ => {}
        }
        let len = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
        let mut end = i + 2 + len;
        if len < 2 || end > b.len() {
            return None;
        }
        if marker == 0xda {
            // Dados da imagem: vão até o próximo marcador de verdade.
            while !(*b.get(end)? == 0xff && !matches!(*b.get(end + 1)?, 0x00 | 0xd0..=0xd7 | 0xff)) {
                end += 1;
            }
        }
        // APP0 (JFIF) e APP14 (Adobe) dizem como ler as cores; os demais são metadados.
        if !matches!(marker, 0xe1..=0xed | 0xef | 0xfe) {
            out.extend(&b[i..end]);
        }
        i = end;
    }
}

fn prepare(path: &Path) -> Result<Prepared> {
    let (bytes, format, img) = decode(path)?;
    let (width, height) = (img.width(), img.height());

    // JPEG em RGB/cinza pode ser embutido sem recompressão.
    if format == Some(ImageFormat::Jpeg)
        && matches!(img.color(), ColorType::Rgb8 | ColorType::L8)
        && let Some(bytes) = strip_jpeg(&bytes)
    {
        let cs = if img.color() == ColorType::L8 { "DeviceGray" } else { "DeviceRGB" };
        return Ok(Prepared { width, height, color_space: cs, filter: "DCTDecode", data: bytes, smask: None });
    }

    let (color_space, raw, smask) = match &img {
        DynamicImage::ImageLuma8(_) | DynamicImage::ImageLuma16(_) => {
            ("DeviceGray", img.to_luma8().into_raw(), None)
        }
        _ if img.color().has_alpha() => {
            let rgba = img.to_rgba8();
            let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
            let mut alpha = Vec::with_capacity(rgba.len() / 4);
            for p in rgba.pixels() {
                rgb.extend_from_slice(&p.0[..3]);
                alpha.push(p.0[3]);
            }
            ("DeviceRGB", rgb, Some(deflate(&alpha)?))
        }
        _ => ("DeviceRGB", img.to_rgb8().into_raw(), None),
    };
    Ok(Prepared { width, height, color_space, filter: "FlateDecode", data: deflate(&raw)?, smask })
}

pub fn run(inputs: &[PathBuf], output: &Path, page: PageSize) -> Result<()> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();

    for path in inputs {
        let img = prepare(path)?;

        // Imagem a 96 dpi => pontos (1 pt = 1/72 pol)
        let (iw, ih) = (img.width as f32 * 0.75, img.height as f32 * 0.75);
        let (pw, ph) = match page {
            PageSize::Image => (iw, ih),
            PageSize::A4 => (595.28, 841.89),
            PageSize::Letter => (612.0, 792.0),
        };
        // Ajusta à página (com margem de 20pt), sem ampliar além do tamanho original
        let margin = if matches!(page, PageSize::Image) { 0.0 } else { 20.0 };
        let scale = ((pw - 2.0 * margin) / iw).min((ph - 2.0 * margin) / ih).min(if margin > 0.0 { f32::MAX } else { 1.0 });
        let (dw, dh) = (iw * scale, ih * scale);
        let (x, y) = ((pw - dw) / 2.0, (ph - dh) / 2.0);

        let mut dict: Dictionary = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => img.width as i64,
            "Height" => img.height as i64,
            "ColorSpace" => img.color_space,
            "BitsPerComponent" => 8,
            "Filter" => img.filter,
        };
        if let Some(alpha) = img.smask {
            let smask_id = doc.add_object(Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Image",
                    "Width" => img.width as i64,
                    "Height" => img.height as i64,
                    "ColorSpace" => "DeviceGray",
                    "BitsPerComponent" => 8,
                    "Filter" => "FlateDecode",
                },
                alpha,
            ));
            dict.set("SMask", smask_id);
        }
        let image_id = doc.add_object(Stream::new(dict, img.data));

        let content = format!("q {dw:.3} 0 0 {dh:.3} {x:.3} {y:.3} cm /Im0 Do Q");
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), pw.into(), ph.into()],
            "Resources" => dictionary! { "XObject" => dictionary! { "Im0" => image_id } },
            "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
        println!("adicionada {}", path.display());
    }

    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids.clone(),
            "Count" => kids.len() as i64,
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    doc.save(output)?;
    println!("{} imagem(ns) convertida(s) em {}", inputs.len(), output.display());
    Ok(())
}
