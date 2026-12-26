# Tutorial

**[English](#english) | [Português](#português)**

---

## English

This version of the app is still being finished, so a name on the screen may differ from this page.

### 1. Connect the printer

1. Put the paper in and close the lid.
2. Connect the USB cable **straight to a port on the PC**, without a hub.
   The light shows red, steady or blinking, while it charges, and turns green once it is charged.
3. The cable alone is **not** enough for Windows to see the printer: it has to be switched on.
   Hold its button until the light **starts blinking**, about 3 seconds. Two presses with the printer
   off were not enough.

The light starts blinking when the printer switches on, and stays steady after a print. Steady green can
also mean that it is off and charged, so go by the app: **Tronic detected** means it is on and ready.

### 2. Open the app

Install it, or extract the portable version ([where to download](../README.md#download)), and open
**Tronic Printer USB** (`tronic-printer.exe`).

- **Waiting for the printer**, in grey: the PC does not see it yet. Go back to step 1.
- **The printer went away**, in grey: it was there, but it fell asleep or was unplugged. Hold its button
  for about 3 seconds. Ours switched itself off after 20 minutes, even with the cable in.
- **Tronic detected**, in green, like the light of the printer on the cable: ready.

<!-- CAPTURA: app a mostrar "Waiting for the printer" em cinzento -->
<!-- CAPTURA: app a mostrar "Tronic detected" em verde -->

### 3. Your first label

1. On the left, choose **Text**, and the **Plain** ticket.
2. Click the paper in the middle and type, for example, `Hello`. You write in the list of lines on the
   right; **Enter** starts a new line.
3. On the right, in **Theme settings**, choose the font, the size and the alignment.

The paper on the screen shows what will be printed.

- **A different font on each line:** click a line and choose its font, size, bold, alignment or black
  background.
- **Several lines at once:** hold **Shift** or **Ctrl** and click more lines, or press **All lines**.
- **A pictogram in the text:** put the cursor where you want it and click the pictogram. It behaves like a
  letter: it takes the size, the alignment and the black background of its line, and Backspace deletes it.
- **A QR code on the same label:** turn on the **QR code** card and type a text, a link or a Wi-Fi network.
  For a code on its own, choose **Codes** on the left.

<!-- CAPTURA: etiqueta "Hello" com a pré-visualização -->

### 4. Print

1. In **Print settings**, on the right, choose the darkness (**Light**, **Medium** or **Dark**), the
   number of copies and the blank paper left at the end (**Space after**).
2. Press **Print**, or **Ctrl+P**.

Start with a short label. Labels up to 51 mm have been proven on paper; longer ones have not.

<!-- CAPTURA: Print settings e o botão Print -->

### 5. Print from an AI assistant (MCP)

With the app open, an assistant can print through the server `tronic-printer-usb`:

- by address: `http://127.0.0.1:7392/mcp`
- by program (stdio): `tronic-mcp.exe`, in the same folder as the app

For Claude Code:

```powershell
claude mcp add --transport http tronic-printer-usb http://127.0.0.1:7392/mcp
```

The app's **Terminal** tab has buttons that copy the address and the commands. Then ask, for example:
*"check the printer, then print a QR code for https://example.com"*.

The assistant has four tools: `print_text` (text), `print_code` (QR and barcodes), `print_image` (a
picture on this PC) and `printer_status` (is the printer ready?). The first three use real paper.

<!-- CAPTURA: separador Terminal com o endereço do MCP -->

### Troubleshooting

| What you see | What to do |
|---|---|
| The app stays on "Waiting for the printer" | Switch the printer on (step 1). Try another USB port on the PC, without a hub, and another cable: some only charge. |
| Steady green light, but the app does not see it | It may be off and only charged. Switch it on. |
| Flashing red light | With the cable in, it is charging. Without it, the battery is low. |
| Steady red light | Charging, lid open or too hot. Close the lid and let it cool down. |
| You do not know whether the printer itself works | With it on, press the button twice: it prints a test page with a QR code, without the PC. |
| It prints, but the paper comes out blank | Thermal paper prints on one side only. Turn the roll over. |
| The assistant cannot reach the server | Is the app open? In the **Terminal** tab, see whether it is listening and on which port. |

---

## Português

Esta versão da app ainda está a ser acabada, por isso algum nome no ecrã pode ser diferente do que está
aqui. A app está em inglês; os nomes a **negrito** são os que vês no ecrã.

### 1. Ligar a impressora

1. Põe o papel e fecha a tampa.
2. Liga o cabo USB **diretamente a uma porta do PC**, sem hub.
   A luz fica vermelha, fixa ou a piscar, enquanto carrega, e só passa a verde quando está carregada.
3. O cabo sozinho **não** chega para o Windows ver a impressora: é preciso acendê-la.
   Mantém o botão premido até a luz **começar a piscar**, cerca de 3 segundos. Dois toques com ela
   desligada não chegaram.

A luz começa a piscar quando a impressora se liga, e fica fixa depois de imprimir. Verde fixo também pode
querer dizer que está desligada e carregada, por isso guia-te pela app: **Tronic detected** quer dizer ligada e pronta.

### 2. Abrir a app

Instala-a, ou extrai a versão portátil ([onde descarregar](../README.md#descarregar)), e abre
**Tronic Printer USB** (`tronic-printer.exe`).

- **Waiting for the printer** ("à espera da impressora"), a cinzento: o PC ainda não a vê. Volta ao passo 1.
- **The printer went away** ("a impressora foi-se embora"), a cinzento: estava lá, mas adormeceu ou foi
  desligada do cabo. Mantém o botão dela premido cerca de 3 segundos. A nossa desligava-se sozinha ao fim
  de 20 minutos, mesmo com o cabo ligado.
- **Tronic detected** ("Tronic detetada"), a verde, como a luz da impressora no cabo: está pronta.

<!-- CAPTURA: app a mostrar "Waiting for the printer" em cinzento -->
<!-- CAPTURA: app a mostrar "Tronic detected" em verde -->

### 3. A primeira etiqueta

1. À esquerda, escolhe **Text** (texto) e o modelo **Plain** (simples).
2. Clica no papel, ao centro, e escreve, por exemplo, `Olá`. Escreves na lista de linhas à direita;
   **Enter** começa outra linha.
3. À direita, em **Theme settings**, escolhe a fonte (**Font**), o tamanho (**Size**) e o alinhamento
   (**Align**).

O papel no ecrã mostra o que vai ser impresso.

- **Uma fonte diferente em cada linha:** clica numa linha e escolhe a fonte, o tamanho, o negrito, o
  alinhamento ou o fundo preto dela.
- **Várias linhas de uma vez:** mantém **Shift** ou **Ctrl** premido e clica em mais linhas, ou carrega em
  **All lines** (todas as linhas).
- **Um pictograma no meio do texto:** põe o cursor no sítio e clica no pictograma. Comporta-se como uma
  letra: segue o tamanho, o alinhamento e o fundo preto da linha, e apaga-se com a tecla de apagar.
- **Um código QR na mesma etiqueta:** liga o cartão **QR code** e escreve um texto, uma ligação ou uma rede
  Wi-Fi. Para um código sozinho, escolhe **Codes** à esquerda.

<!-- CAPTURA: etiqueta "Olá" com a pré-visualização -->

### 4. Imprimir

1. Em **Print settings**, à direita, escolhe a intensidade (**Light**, **Medium** ou **Dark**: clara,
   média ou escura), o número de cópias e o papel em branco no fim (**Space after**).
2. Carrega em **Print**, ou em **Ctrl+P**.

Começa por uma etiqueta curta. Já foram provadas no papel etiquetas até 51 mm; mais compridas ainda não.

<!-- CAPTURA: Print settings e o botão Print -->

### 5. Imprimir a partir de um assistente de IA (MCP)

Com a app aberta, um assistente pode imprimir pelo servidor `tronic-printer-usb`:

- por endereço: `http://127.0.0.1:7392/mcp`
- por programa (stdio): `tronic-mcp.exe`, na mesma pasta da app

No Claude Code:

```powershell
claude mcp add --transport http tronic-printer-usb http://127.0.0.1:7392/mcp
```

O separador **Terminal** da app tem botões que copiam o endereço e os comandos. Depois pede, por exemplo:
*"vê se a impressora está pronta e imprime um código QR para https://example.com"*.

O assistente tem quatro ferramentas: `print_text` (texto), `print_code` (QR e códigos de barras),
`print_image` (uma imagem deste PC) e `printer_status` (a impressora está pronta?). As três primeiras
gastam papel a sério.

<!-- CAPTURA: separador Terminal com o endereço do MCP -->

### Resolver problemas

| O que vês | O que fazer |
|---|---|
| A app fica em "Waiting for the printer" | Acende a impressora (passo 1). Experimenta outra porta USB do PC, sem hub, e outro cabo: alguns só carregam. |
| Luz verde fixa, mas a app não a vê | Pode estar desligada e só carregada. Acende-a. |
| Luz vermelha a piscar | Com o cabo ligado, está a carregar. Sem cabo, a bateria está fraca. |
| Luz vermelha fixa | A carregar, tampa aberta ou demasiado quente. Fecha a tampa e deixa-a arrefecer. |
| Não sabes se a impressora em si funciona | Com ela ligada, dá dois toques no botão: imprime uma página de teste com um QR, sem o PC. |
| Imprime, mas o papel sai em branco | O papel térmico só imprime de um lado. Vira o rolo. |
| O assistente não chega ao servidor | A app está aberta? No separador **Terminal**, vê se está à escuta e em que porta. |
