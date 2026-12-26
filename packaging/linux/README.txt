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

If the window is slow, an old Intel graphics chip may be hidden for not being fully compliant. Try:
     WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=1 RUNE_GPU_LOG=1 ./tronic-printer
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

Se a janela for lenta, uma placa Intel antiga pode estar escondida por não cumprir toda a norma. Tenta:
     WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=1 RUNE_GPU_LOG=1 ./tronic-printer
Sem impressora, TRONIC_FAKE_PRINTER=1 ./tronic-printer faz de conta que há uma.
Assistentes (MCP): ./tronic-mcp --config diz como os ligar.
