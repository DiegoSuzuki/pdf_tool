pub mod convert;
pub mod merge;
pub mod split;

use clap::ValueEnum;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PageSize {
    /// Página do tamanho da imagem
    Image,
    /// A4 (imagem ajustada e centralizada)
    A4,
    /// Carta / Letter (imagem ajustada e centralizada)
    Letter,
}

/// Lê um PDF e devolve a quantidade de páginas, ou o motivo de não poder usá-lo.
pub fn page_count(path: &std::path::Path) -> Result<u32, String> {
    let doc = lopdf::Document::load(path).map_err(|e| match e {
        lopdf::Error::IO(e) => format!("Não foi possível abrir o arquivo: {e}"),
        e if e.to_string().to_lowercase().contains("password") => PROTECTED.into(),
        _ => "Não foi possível ler: arquivo danificado ou não é um PDF.".into(),
    })?;
    if doc.is_encrypted() {
        return Err(PROTECTED.into());
    }
    match doc.get_pages().len() {
        0 => Err("Este PDF não tem páginas legíveis.".into()),
        n => Ok(n as u32),
    }
}

const PROTECTED: &str = "PDF protegido por senha. Remova a senha para usá-lo aqui.";
