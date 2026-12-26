TRONIC PRINTER USB FOR LINUX (EXPERIMENTAL)

EN
1. Open a terminal in this folder.
2. Once only, let your user reach the printer (asks for your password):
     sudo cp 70-tronic-printer.rules /etc/udev/rules.d/
     sudo udevadm control --reload
   Then unplug the printer and plug it in again.
3. Open the app:
     ./tronic-printer
4. Plug in the USB cable and hold the printer's button until its light starts blinking (about 3 s).

To have it in the menu, with its icon: ./add-to-menu.sh (no password; run it again if you move this
folder; ./add-to-menu.sh --remove takes it out).
Moving effects are off to save the battery: App settings, FX.
If the window looks wrong on an old Intel graphics chip, draw without it (slower):
     WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=0 RUNE_GPU_LOG=1 ./tronic-printer
Without a printer, TRONIC_FAKE_PRINTER=1 ./tronic-printer pretends there is one.
Assistants (MCP): ./tronic-mcp --config says how to connect them.

PT
1. Abre um terminal nesta pasta.
2. Uma vez só, dá ao teu utilizador acesso à impressora (pede a tua palavra-passe):
     sudo cp 70-tronic-printer.rules /etc/udev/rules.d/
     sudo udevadm control --reload
   Depois tira o cabo da impressora e volta a ligá-lo.
3. Abre a app:
     ./tronic-printer
4. Liga o cabo USB e carrega no botão da impressora até a luz começar a piscar (cerca de 3 s).

Para a ter no menu, com o ícone: ./add-to-menu.sh (sem palavra-passe; volta a correr se mudares esta
pasta de sítio; ./add-to-menu.sh --remove tira-a).
Os efeitos em movimento vêm desligados para poupar bateria: App settings, FX.
Se a janela aparecer mal numa placa Intel antiga, desenha sem ela (mais lento):
     WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=0 RUNE_GPU_LOG=1 ./tronic-printer
Sem impressora, TRONIC_FAKE_PRINTER=1 ./tronic-printer faz de conta que há uma.
Assistentes (MCP): ./tronic-mcp --config diz como os ligar.
