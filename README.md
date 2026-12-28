# Tronic Printer USB

**[English](#english) | [Português](#português)**

---

## English

Print labels, text, pictures and QR codes from Windows on the **Lidl Tronic "Mini Pocket Printer"
(model 5890)** through its **USB cable**. No Bluetooth.

This is a fork of [atostivint/tronic-printer-app](https://github.com/atostivint/tronic-printer-app).
It is not affiliated with Lidl or Tronic.

### Why this fork exists

- The original app is good and complete, but it prints over Bluetooth.
- In our case the printer connected over Bluetooth, but when it came to printing it pulled the paper
  and switched itself off, and the label did not come out. We have not found the cause, and we are
  not saying it is a fault in the app.
- Over the USB cable, with a small test program of our own, the labels came out well on paper.
- We did not find (December 2026) any program that prints on this printer over USB from a PC, so we
  adapted this one.
- We also want fonts, sizes and a QR code on any label.

### Status

| | |
|---|---|
| Sending to the printer over USB | **Proven on paper**, with our separate test program |
| This app printing over USB | **Proven on paper** (25 December 2026) |
| Labels longer than 51 mm | Not proven on paper yet |
| Fonts and sizes per paragraph with a QR code | **Proven on paper** over MCP; the screens for it are being finished |
| Linux | Experimental: it builds and prints through `/dev/usb/lp*`, not proven on paper yet |

### What it does

- **You write on the paper itself.** Each line has its own font, size, alignment and ink, and "+" divides
  it into parts: an item and its price, a pictogram and a name.
- **Inside the text**: pictograms, QR codes, barcodes (Code 128, Code 39, EAN-13) and dividers go where
  the cursor is, like letters.
- **Pictures** have a part of the label for themselves. Pull a corner to change the size, or choose
  "Largest"; the proportions always stay.
- **Decorations** round one line or several: a shape you make yourself, from a rectangle to a hexagon, a
  star or a seal (sides, corner radius, depth), 11 plain drawings and 33 ornate frames. The line is solid,
  dashed, dash-dot or none, and "White ink" turns the inside black. Pull a corner to change the size.
- **Right button on a part**: cut it, copy it or paste it whole, with its look and its decoration.
- **Measures**: beside the paper you see the width and height of the part you are on. Press one to fix it,
  and the letters fill the height. A width that leaves room makes an empty part beside it. The text goes
  at the top, the middle or the bottom.
- **Rotate 90°**: prints along the paper, for long labels, as long as the text or a length you choose. The
  longest label is 150 mm.
- **Templates** to fill in: a receipt, a gift tag, a spice jar, your own saved labels, and the ready-made
  tickets of the original app.
- It fits small screens (from 800 × 560).
- **Terminal**: prints the output of a command (`dir | tronic-print`).
- **MCP server**: an AI assistant can print too. See [below](#ai-assistants-mcp).

You can also write [your own themes](themes/README.md).

### Download

There is no release yet. Every build on GitHub leaves its files with the run (you need to be signed
in to GitHub, and they are deleted after some weeks):

1. Open [Actions › CI](https://github.com/3devangelist/tronic-printer-usb/actions/workflows/ci.yml?query=branch%3Ausb)
   and pick the latest run of the `usb` branch.
2. Under **Artifacts**, take one of these:
   - `TronicPrinterUSB-Setup-<version>.exe`: the **installer**. It installs for your user only, unless
     you choose otherwise, and next to the original app, not over it.
   - `TronicPrinterUSB-<version>-portable.zip`: the **portable** version. Extract the folder and open
     `tronic-printer.exe`. Keep the three programs together.

The files are not digitally signed, so Windows may warn about an unknown publisher.

**Where the settings live:** the portable version needs no installation, but it is not fully
self-contained. Like the installed one, it keeps settings, presets and your own themes in your
Windows profile (a folder under `%APPDATA%`), not next to the program. They do not travel with a USB
stick, and deleting the program does not delete them.

First time? Follow the [tutorial](docs/TUTORIAL.md#english).

### AI assistants (MCP)

The app has an [MCP](https://modelcontextprotocol.io) server named `tronic-printer-usb`, so an
assistant such as Claude can print. Keep the app open and the printer detected. There are two ways in:

- **HTTP**: `http://127.0.0.1:7392/mcp`, while the app is open. Only this computer can reach it.
- **stdio**: `tronic-mcp.exe`, for assistants that start a program. It passes the work to the open app.

In Claude Code, use one of them:

```powershell
claude mcp add --transport http tronic-printer-usb http://127.0.0.1:7392/mcp
claude mcp add tronic-printer-usb -- "C:\path\to\tronic-mcp.exe"
```

For assistants configured with JSON:

```json
{
  "mcpServers": {
    "tronic-printer-usb": { "command": "C:\\path\\to\\tronic-mcp.exe", "args": [] }
  }
}
```

| Tool | What it does |
|---|---|
| `print_text` | Prints text, with font, size and alignment, or with a theme |
| `print_code` | Prints a QR code or a barcode (Code 128, Code 39, EAN-13) |
| `print_image` | Prints a picture file from this PC |
| `printer_status` | Says whether the app is running and the printer connected, and whether it is busy |

The three `print_` tools use real paper. A ticket longer than 100 cm is refused unless `force` is given.
`tronic-mcp.exe --config` shows these instructions with the paths of your PC.

### Build it yourself

You need Git, [Rust](https://rustup.rs) (stable) and the *Build Tools for Visual Studio* with the C++
workload. In PowerShell:

```powershell
git clone -b usb https://github.com/3devangelist/tronic-printer-usb
cd tronic-printer-usb
cargo test
cargo build --release
```

The three programs are left in `target\release`. `installer\package.ps1` then makes the portable zip
and the installer (the installer needs [Inno Setup 6](https://jrsoftware.org/isinfo.php)). Without
Rust on your PC, fork the repository and let GitHub Actions build it.

### Limits

- Made for Windows. Linux is experimental.
- Only the Tronic 5890. Other printers, even similar ones, are untested.
- The roll is 58 mm wide and the print 48 mm (384 dots), black and white only.
  We are testing grays: [first test](docs/GRAY-TEST-1.md#english).
- The app is in English.

### What changed from the original

| | Original | This fork |
|---|---|---|
| Connection | Bluetooth LE | USB cable only |
| Systems | Windows, with Linux and macOS builds | Windows; Linux experimental |
| Name, installer | Tronic Printer | Tronic Printer USB, installed separately |
| MCP | port 7391 | port 7392, named `tronic-printer-usb` |
| Update notice | its own releases | this fork's releases only |

If Bluetooth works for you, use the [original](https://github.com/atostivint/tronic-printer-app).

### Credits and licence

- [atostivint/tronic-printer-app](https://github.com/atostivint/tronic-printer-app) (MIT): the app this
  is built on. The interface, the choice of fonts, the SVG labels and the themes are its author's work.
- [dimer47/PocketPrinter5890](https://github.com/dimer47/PocketPrinter5890) (MIT): the notes on the
  printer's protocol.
- [Rune](https://github.com/anomalyco/rune): the interface framework.
- [Bootstrap Icons](https://icons.getbootstrap.com) (MIT): the basic pictograms.
- [Noto Emoji](https://github.com/google/fonts/tree/main/ofl/notoemoji) (SIL OFL 1.1): the emoji, with
  names and search words from [emojibase](https://github.com/milesj/emojibase) (MIT).
- Spices: Icons by [Food Icon Pack](https://foodiconpack.com) (CC BY 4.0), and the coffee beans from
  [Boxicons](https://github.com/box-icons/boxicons-core) (MIT).
- Shapes: Material Design, Beer CSS, Phosphor, Material Design Icons, and public domain works from
  Openclipart and Wikimedia Commons. The full list is in [CREDITS.md](assets/pictures/CREDITS.md).

MIT licence, the same as the original: see [LICENSE](LICENSE).

---

## Português

Imprime etiquetas, texto, imagens e códigos QR a partir do Windows na **"Mini Pocket Printer" Tronic
do Lidl (modelo 5890)**, pelo **cabo USB**. Sem Bluetooth.

É um fork de [atostivint/tronic-printer-app](https://github.com/atostivint/tronic-printer-app).
Não está afiliado com o Lidl nem com a Tronic.

### Porque existe este fork

- A app original é boa e completa, mas imprime por Bluetooth.
- No nosso caso, a impressora ligava-se por Bluetooth mas, ao imprimir, puxava o papel e
  desligava-se, e a etiqueta não saía. Não sabemos a causa, e não estamos a dizer que é defeito da app.
- Pelo cabo USB, com um pequeno programa de teste nosso, as etiquetas saíram bem no papel.
- Não encontrámos (dezembro de 2026) nenhum programa que imprimisse nesta impressora por USB a partir
  do PC, por isso adaptámos esta app.
- Também queremos fontes, tamanhos e um código QR em qualquer etiqueta.

### Estado

| | |
|---|---|
| Envio para a impressora por USB | **Provado no papel**, com o nosso programa de teste, à parte |
| Esta app a imprimir por USB | **Provado no papel** (25 de dezembro de 2026) |
| Etiquetas com mais de 51 mm | Ainda não provadas no papel |
| Fontes e tamanhos por parágrafo com código QR | **Provado no papel** por MCP; os ecrãs estão a ser acabados |
| Linux | Experimental: compila e imprime por `/dev/usb/lp*`, ainda não provado no papel |

### O que faz

- **Escreves no próprio papel.** Cada linha tem a sua fonte, tamanho, alinhamento e tinta, e o "+"
  divide-a em partes: um artigo e o preço, um pictograma e um nome.
- **Dentro do texto**: pictogramas, códigos QR, códigos de barras (Code 128, Code 39, EAN-13) e
  divisórias entram onde está o cursor, como letras.
- **Imagens**: cada uma tem uma célula só para ela. Puxas um canto para mudar o tamanho, ou escolhes
  "Largest"; as proporções nunca mudam.
- **Decorações** à volta de uma ou várias linhas: uma forma que fazes tu, de um retângulo a um hexágono, uma
  estrela ou um selo (lados, raio dos cantos, profundidade), 11 desenhos simples e 33 molduras trabalhadas.
  A linha é cheia, tracejada, traço e ponto ou nenhuma, e "White ink" põe o interior preto. Puxas um canto
  para mudar o tamanho.
- **Botão direito numa célula**: cortar, copiar ou colar a célula inteira, com o aspeto e a decoração.
- **Medidas**: ao lado do papel vês a largura e a altura da célula onde estás. Carregas numa para a fixar,
  e as letras enchem a altura. Uma largura que deixe espaço cria uma célula vazia ao lado. O texto fica em
  cima, ao meio ou em baixo.
- **Rotate 90°**: imprime ao comprido, para etiquetas longas, do tamanho do texto ou do que escolheres. A
  etiqueta mais comprida tem 150 mm.
- **Templates** (modelos) para preencher: recibo, etiqueta de prenda, frasco de especiarias, as tuas
  etiquetas guardadas e os bilhetes prontos da app original.
- Cabe em ecrãs pequenos (a partir de 800 × 560).
- **Terminal**: imprime o resultado de um comando (`dir | tronic-print`).
- **Servidor MCP**: um assistente de IA também pode imprimir. Ver [abaixo](#assistentes-de-ia-mcp).

Também podes escrever [os teus próprios temas](themes/README.md) (guia em inglês).

### Descarregar

Ainda não há uma versão publicada. Cada compilação no GitHub deixa lá os seus ficheiros (é preciso ter
sessão iniciada no GitHub, e são apagados ao fim de algumas semanas):

1. Abre [Actions › CI](https://github.com/3devangelist/tronic-printer-usb/actions/workflows/ci.yml?query=branch%3Ausb)
   e escolhe a execução mais recente do ramo `usb`.
2. Em **Artifacts**, descarrega um destes:
   - `TronicPrinterUSB-Setup-<versão>.exe`: o **instalador**. Instala só para o teu utilizador, a não
     ser que escolhas outra coisa, e ao lado da app original, não por cima.
   - `TronicPrinterUSB-<versão>-portable.zip`: a versão **portátil**. Extrai a pasta e abre
     `tronic-printer.exe`. Mantém os três programas juntos.

Os ficheiros não têm assinatura digital, por isso o Windows pode avisar que o editor é desconhecido.

**Onde ficam as definições:** a versão portátil não precisa de instalação, mas não guarda tudo consigo.
Tal como a instalada, guarda as definições, as predefinições e os teus temas no teu perfil do Windows
(uma pasta dentro de `%APPDATA%`), e não ao lado do programa. Não viajam numa pen USB, e apagar o
programa não as apaga.

É a primeira vez? Segue o [tutorial](docs/TUTORIAL.md#português).

### Assistentes de IA (MCP)

A app tem um servidor [MCP](https://modelcontextprotocol.io) com o nome `tronic-printer-usb`, para que
um assistente como o Claude possa imprimir. Mantém a app aberta e a impressora detetada. Há duas formas
de ligar:

- **HTTP**: `http://127.0.0.1:7392/mcp`, com a app aberta. Só este computador lhe chega.
- **stdio**: `tronic-mcp.exe`, para assistentes que arrancam um programa. Passa o trabalho à app aberta.

No Claude Code, usa um destes comandos:

```powershell
claude mcp add --transport http tronic-printer-usb http://127.0.0.1:7392/mcp
claude mcp add tronic-printer-usb -- "C:\caminho\para\tronic-mcp.exe"
```

Para assistentes configurados com JSON:

```json
{
  "mcpServers": {
    "tronic-printer-usb": { "command": "C:\\caminho\\para\\tronic-mcp.exe", "args": [] }
  }
}
```

| Ferramenta | O que faz |
|---|---|
| `print_text` | Imprime texto, com fonte, tamanho e alinhamento, ou com um tema |
| `print_code` | Imprime um código QR ou de barras (Code 128, Code 39, EAN-13) |
| `print_image` | Imprime um ficheiro de imagem deste PC |
| `printer_status` | Diz se a app está aberta e a impressora ligada, e se está ocupada |

As três ferramentas `print_` gastam papel a sério. Um talão com mais de 100 cm é recusado, a não ser que
se indique `force`. `tronic-mcp.exe --config` mostra estas instruções com os caminhos do teu PC.

### Compilar

Precisas do Git, do [Rust](https://rustup.rs) (stable) e das *Build Tools for Visual Studio* com a
componente de C++. No PowerShell:

```powershell
git clone -b usb https://github.com/3devangelist/tronic-printer-usb
cd tronic-printer-usb
cargo test
cargo build --release
```

Os três programas ficam em `target\release`. Depois, `installer\package.ps1` faz o zip portátil e o
instalador (o instalador precisa do [Inno Setup 6](https://jrsoftware.org/isinfo.php)). Se não tens o
Rust no PC, faz um fork do repositório e deixa o GitHub Actions compilar.

### Limitações

- Feita para Windows. O Linux é experimental.
- Só a Tronic 5890. Outras impressoras, mesmo parecidas, não foram testadas.
- O rolo tem 58 mm de largura e a impressão 48 mm (384 pontos), só a preto e branco.
  Estamos a testar cinzentos: [primeiro teste](docs/GRAY-TEST-1.md#português).
- A app está em inglês.

### O que muda em relação ao original

| | Original | Este fork |
|---|---|---|
| Ligação | Bluetooth LE | Só cabo USB |
| Sistemas | Windows, com compilações para Linux e macOS | Windows; Linux experimental |
| Nome e instalador | Tronic Printer | Tronic Printer USB, instalado à parte |
| MCP | porta 7391 | porta 7392, com o nome `tronic-printer-usb` |
| Aviso de atualização | as versões dele | só as versões deste fork |

Se o Bluetooth funciona contigo, usa o [original](https://github.com/atostivint/tronic-printer-app).

### Créditos e licença

- [atostivint/tronic-printer-app](https://github.com/atostivint/tronic-printer-app) (MIT): a app em que
  esta se baseia. A interface, a escolha de fontes, as etiquetas SVG e os temas são trabalho do autor.
- [dimer47/PocketPrinter5890](https://github.com/dimer47/PocketPrinter5890) (MIT): as notas sobre o
  protocolo da impressora.
- [Rune](https://github.com/anomalyco/rune): a base da interface.
- [Bootstrap Icons](https://icons.getbootstrap.com) (MIT): os pictogramas básicos.
- [Noto Emoji](https://github.com/google/fonts/tree/main/ofl/notoemoji) (SIL OFL 1.1): os emojis, com
  nomes e palavras de procura do [emojibase](https://github.com/milesj/emojibase) (MIT).
- Especiarias: Icons by [Food Icon Pack](https://foodiconpack.com) (CC BY 4.0), e os grãos de café do
  [Boxicons](https://github.com/box-icons/boxicons-core) (MIT).
- Formas: Material Design, Beer CSS, Phosphor, Material Design Icons, e obras em domínio público do
  Openclipart e do Wikimedia Commons. A lista completa está em [CREDITS.md](assets/pictures/CREDITS.md).

Licença MIT, a mesma do original: ver [LICENSE](LICENSE).
