use crate::document::{Builder, open};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// Unifica os PDFs na ordem dada. `passwords` são tentadas nos arquivos protegidos.
pub fn run(inputs: &[PathBuf], output: &Path, passwords: &[String]) -> Result<()> {
    let mut out = Builder::default();
    for path in inputs {
        let doc = open(path, passwords).with_context(|| format!("falha ao abrir {}", path.display()))?;
        let pages: Vec<_> = doc.page_iter().collect();
        out.add(&doc, &pages)?;
    }
    let total = out.page_count();
    out.save(output)?;
    println!("{total} páginas unificadas em {}", output.display());
    Ok(())
}
