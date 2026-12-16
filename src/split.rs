use anyhow::{Context, Result, bail};
use lopdf::Document;
use std::fs;
use std::path::Path;

/// Interpreta "1-3,5,7-9" em uma lista de intervalos (inclusivos, base 1).
pub fn parse_ranges(spec: &str, total: u32) -> Result<Vec<(u32, u32)>> {
    let mut out = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) else {
            bail!("\"{part}\" não é um intervalo. Use números, como 1-3 ou 5.");
        };
        if a == 0 || b == 0 {
            bail!("As páginas começam em 1.");
        }
        if a > b {
            bail!("\"{part}\" está invertido. Use {b}-{a}.");
        }
        if b > total {
            bail!("\"{part}\" passa do fim do PDF. Use no máximo {total}.");
        }
        // Repetido geraria o mesmo nome de arquivo duas vezes.
        if out.contains(&(a, b)) {
            bail!("\"{part}\" está repetido. Deixe só um.");
        }
        out.push((a, b));
    }
    if out.is_empty() {
        bail!("Digite pelo menos um intervalo, como 1-3.");
    }
    Ok(out)
}

/// Intervalos a gerar: os informados ou, sem eles, um por página.
pub fn resolve_ranges(ranges: Option<&str>, total: u32) -> Result<Vec<(u32, u32)>> {
    match ranges {
        Some(spec) => parse_ranges(spec, total),
        None => Ok((1..=total).map(|n| (n, n)).collect()),
    }
}

/// Nome do arquivo gerado para um intervalo.
pub fn output_name(input: &Path, (a, b): (u32, u32), total: u32) -> String {
    let stem = input.file_stem().map_or("pagina".into(), |s| s.to_string_lossy());
    let width = total.to_string().len();
    if a == b {
        format!("{stem}_{a:0width$}.pdf")
    } else {
        format!("{stem}_{a:0width$}-{b:0width$}.pdf")
    }
}

pub fn run(input: &Path, out_dir: &Path, ranges: Option<&str>) -> Result<()> {
    let base = Document::load(input)
        .with_context(|| format!("falha ao abrir {}", input.display()))?;
    let total = base.get_pages().len() as u32;
    let ranges = resolve_ranges(ranges, total)?;

    fs::create_dir_all(out_dir)?;

    for (a, b) in &ranges {
        let mut doc = base.clone();
        let remove: Vec<u32> = (1..=total).filter(|p| p < a || p > b).collect();
        doc.delete_pages(&remove);
        doc.prune_objects();
        doc.renumber_objects();
        doc.compress();

        let path = out_dir.join(output_name(input, (*a, *b), total));
        doc.save(&path)?;
        println!("gerado {}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervalos_validos() {
        assert_eq!(parse_ranges("1-3, 5,7 - 9,", 12).unwrap(), [(1, 3), (5, 5), (7, 9)]);
        assert_eq!(resolve_ranges(None, 2).unwrap(), [(1, 1), (2, 2)]);
    }

    #[test]
    fn intervalos_invalidos() {
        for s in ["", ",", "abc", "1-", "-3", "1-2-3", "0", "0-2", "5-2", "1-13", "2,2", "99999999999"] {
            assert!(parse_ranges(s, 12).is_err(), "{s:?} deveria falhar");
        }
    }

    #[test]
    fn nomes_de_saida() {
        let p = Path::new("a b.pdf");
        assert_eq!(output_name(p, (5, 5), 12), "a b_05.pdf");
        assert_eq!(output_name(p, (7, 12), 120), "a b_007-012.pdf");
    }
}
