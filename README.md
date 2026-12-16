# PDF Tool

Programa gratuito para Windows que une PDFs, separa um PDF em vários arquivos e transforma imagens em PDF. Funciona no seu computador: nenhum arquivo é enviado para a internet.

## Baixar

**[Baixar o PDF Tool para Windows](https://github.com/DiegoSuzuki/pdf_tool/releases/latest/download/pdf_tool_gui.exe)**

Não precisa instalar: abra o arquivo baixado. Requer Windows 10 ou 11 de 64 bits.

O programa não tem assinatura digital, então o Windows pode mostrar o aviso "O Windows protegeu o computador". Para abrir mesmo assim, clique em **Mais informações** e depois em **Executar assim mesmo**. A [página da versão](https://github.com/DiegoSuzuki/pdf_tool/releases/latest) traz os códigos SHA-256 para conferir o download.

## O que ele faz

- **Unificar PDFs:** junta vários arquivos na ordem que você escolher.
- **Separar PDF:** gera um arquivo por página ou por intervalos, como `1-3, 5, 7-9`.
- **Imagens → PDF:** cada imagem vira uma página em A4, Carta ou no tamanho da própria imagem. Aceita JPG, PNG, BMP, GIF, WEBP e TIFF.

### Limitações

- PDFs protegidos por senha não são aceitos.
- Os marcadores (índice lateral) são descartados ao unificar.
- A rotação gravada pela câmera (EXIF) é ignorada, e algumas fotos podem sair deitadas.

## Linha de comando

Para scripts, baixe o [`pdf_tool.exe`](https://github.com/DiegoSuzuki/pdf_tool/releases/latest/download/pdf_tool.exe):

```powershell
pdf_tool merge a.pdf b.pdf -o unificado.pdf
pdf_tool split doc.pdf -o saida                  # um arquivo por página
pdf_tool split doc.pdf -o saida -r "1-3,5,7-9"   # um arquivo por intervalo
pdf_tool img2pdf foto1.jpg foto2.png -o imagens.pdf -p a4
```

O `split` da linha de comando substitui, sem perguntar, arquivos de mesmo nome na pasta de saída.

## Compilar

Com o [Rust](https://rustup.rs) e as Build Tools do Visual Studio (C++) instalados:

```powershell
cargo test
cargo build --release
```

Os executáveis ficam em `target\release`. A interface usa [egui](https://github.com/emilk/egui), e a leitura e gravação de PDF usa [lopdf](https://github.com/J-F-Liu/lopdf).
