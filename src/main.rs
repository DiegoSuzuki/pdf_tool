use anyhow::Result;
use clap::{Parser, Subcommand};
use pdf_tool::{PageSize, convert, merge, split};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "pdf_tool", version, about = "Unifica, separa PDFs e converte imagens em PDF")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Unifica vários PDFs em um só (na ordem informada)
    Merge {
        /// PDFs de entrada
        #[arg(required = true, num_args = 2..)]
        inputs: Vec<PathBuf>,
        /// PDF de saída
        #[arg(short, long, default_value = "unificado.pdf")]
        output: PathBuf,
        /// Senha dos PDFs protegidos (repita a opção se houver mais de uma)
        #[arg(long = "senha", value_name = "SENHA")]
        passwords: Vec<String>,
    },
    /// Separa um PDF: uma página por arquivo, ou por intervalos
    Split {
        /// PDF de entrada
        input: PathBuf,
        /// Pasta de saída
        #[arg(short, long, default_value = "separado")]
        output_dir: PathBuf,
        /// Intervalos, ex: "1-3,5,7-9" (um arquivo por intervalo).
        /// Sem esta opção, gera um arquivo por página.
        #[arg(short, long)]
        ranges: Option<String>,
        /// Senha do PDF, se ele for protegido
        #[arg(long = "senha", value_name = "SENHA")]
        passwords: Vec<String>,
    },
    /// Converte uma ou mais imagens (JPG, PNG, BMP, GIF, WEBP, TIFF) em um PDF
    Img2pdf {
        /// Imagens de entrada (cada uma vira uma página)
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// PDF de saída
        #[arg(short, long, default_value = "imagens.pdf")]
        output: PathBuf,
        /// Tamanho da página
        #[arg(short, long, value_enum, default_value_t = PageSize::A4)]
        page: PageSize,
    },
}

fn main() -> Result<()> {
    pdf_tool::harden();
    match Cli::parse().command {
        Command::Merge { inputs, output, passwords } => merge::run(&inputs, &output, &passwords),
        Command::Split { input, output_dir, ranges, passwords } => {
            split::run(&input, &output_dir, ranges.as_deref(), &passwords)
        }
        Command::Img2pdf { inputs, output, page } => convert::run(&inputs, &output, page),
    }
}
