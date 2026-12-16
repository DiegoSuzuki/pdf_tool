pub mod convert;
mod document;
pub mod merge;
pub mod split;

use clap::ValueEnum;
pub use document::OpenError;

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
pub fn page_count(path: &std::path::Path, passwords: &[String]) -> Result<u32, OpenError> {
    match document::open(path, passwords)?.page_iter().count() {
        0 => Err(OpenError::Bad("Este PDF não tem páginas legíveis.".into())),
        n => Ok(n as u32),
    }
}

/// Faz o Windows procurar DLLs só nas pastas do sistema, e não na do programa, onde
/// (em Downloads, por exemplo) alguém pode ter deixado uma falsa. As DLLs carregadas
/// antes deste ponto são cobertas por /DEPENDENTLOADFLAG, no build.rs.
pub fn harden() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetDefaultDllDirectories(flags: u32) -> i32;
        }
        const SYSTEM32: u32 = 0x800;
        const USER_DIRS: u32 = 0x400;
        // SAFETY: só recebe opções; não usa ponteiros.
        unsafe { SetDefaultDllDirectories(SYSTEM32 | USER_DIRS) };
    }
}
