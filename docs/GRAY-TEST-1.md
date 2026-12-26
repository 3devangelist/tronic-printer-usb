# Gray photos on the Tronic 5890: first test

**[English](#english) | [Português](#português)**

---

## English

Night of 25 to 26 December 2026. The Tronic only prints black dots. We tried to get grays by printing,
pulling the paper back and printing again on top.

**It can improve photos, but it needs more time to define the thresholds of black, gray and white.**
Until then, photos in the app stay as they are: one pass. None of this is in the app.

### The scans

**Three layers, and a normal print.** The layers show more detail and leave no lines.

<img src="gray-test-1/1-layers-and-normal.jpg" width="360" alt="Scan: the same portrait in three layers and printed normally">

**1 to 3: textures.** Grain, comic and engraving. The dots were too big, so every later test used the
finest dots.

<img src="gray-test-1/2-textures.jpg" width="300" alt="Scan: portraits 1, 2 and 3">

**1B to 7: fine dots.** Seven ways to spread the dots, all at 16 lines per millimetre.

<img src="gray-test-1/3-fine-1B-7.jpg" width="600" alt="Scan: portraits 1B to 7">

**Test strip, 8, and its three passes alone (8.1, 8.2, 8.3).**

<img src="gray-test-1/4-strip-and-8.jpg" width="420" alt="Scan: test strip, portrait 8 and its separate passes">

<!-- last-scans-en -->

### Measured on paper

Percentage of black read from the scanned strip, at the lightest density:

| Dots asked for | 1 pass | 2 passes | 3 passes |
|---|---|---|---|
| 100% (solid) | 79 | 80 | 80 |
| 50% | 36 | 58 | 71 |
| 25% | 9 | 20 | 32 |
| 11% | 6 | 11 | 13 |
| 6% | 3 | 6 | 8 |

- Solid black is already complete after one pass. Only separate dots get darker with more passes.
- Dots grow on the paper. By our estimate, 70% of dots already looks almost fully black, so grays need
  fewer dots than expected.

### What worked

- Pulling the paper back (`1F 11 11 n`) and printing again. On our printer, pulling back 435 dots put the
  second pass about half a dot lower, which doubles the lines; 436 next put the third on top of the first.
- Choosing the tones live, with one marker each for black, gray and white, on a small, dense preview.
- Keeping black at 10% of the bar or more, and white at 90% or less.

### What did not

- **`1F 70 01 00` (heat):** it changed the stored density to the darkest. We only tried the value 0.
  Do not use it to print lighter.
- **`10 FF C0 04` and `08` (speed):** no reply, and the same print time.

These are results from one printer, one roll and one photo. Pulling the paper back is not a documented
feature: try it at your own risk, at the lightest density, and stop if the printer reports heat.

### Next

1. Correct the preview with new scans.
2. Tune the thresholds with more than one photo.

---

## Português

Noite de 25 para 26 de dezembro de 2026. A Tronic só imprime pontos pretos. Tentámos obter cinzentos
imprimindo, recuando o papel e voltando a imprimir por cima.

**Dá para melhorar as fotos, mas é preciso mais tempo para definir os limites (thresholds) do preto, do
cinza e do branco.** Até lá, as fotos na app ficam como estão: uma passagem. Nada disto está na app.

### As digitalizações

São as mesmas [imagens de cima](#the-scans), por esta ordem:

- **Três camadas e uma impressão normal.** As camadas têm mais detalhe e não deixam riscas.
- **1 a 3: texturas.** Grão, banda desenhada e gravura. Os pontos eram grandes demais, por isso todos os
  testes seguintes usaram os pontos mais finos.
- **1B a 7: pontos finos.** Sete maneiras de distribuir os pontos, todas a 16 linhas por milímetro.
- **Tira de medida, a 8 e as três passagens dela separadas (8.1, 8.2 e 8.3).**
<!-- last-scans-pt -->

### O que medimos no papel

Percentagem de preto lida na digitalização da tira, com a força mais leve:

| Pontos pedidos | 1 passagem | 2 passagens | 3 passagens |
|---|---|---|---|
| 100% (cheio) | 79 | 80 | 80 |
| 50% | 36 | 58 | 71 |
| 25% | 9 | 20 | 32 |
| 11% | 6 | 11 | 13 |
| 6% | 3 | 6 | 8 |

- O preto cheio fica completo logo na primeira passagem. Só os pontos soltos escurecem com mais passagens.
- Os pontos alastram no papel. Pelas nossas contas, com 70% de pontos já parece quase todo preto, por
  isso os cinzas precisam de menos pontos do que se espera.

### O que resultou

- Recuar o papel (`1F 11 11 n`) e voltar a imprimir. Na nossa impressora, recuar 435 pontos pôs a segunda
  passagem cerca de meio ponto abaixo, o que dobra as linhas; 436 a seguir pôs a terceira em cima da primeira.
- Escolher os tons ao vivo, com um marcador para o preto, outro para o cinza e outro para o branco, numa
  imagem pequena e densa.
- Manter o preto a 10% da barra ou mais, e o branco a 90% ou menos.

### O que não resultou

- **`1F 70 01 00` (calor):** passou a força guardada para a mais escura. Só experimentámos o valor 0.
  Não serve para imprimir mais claro.
- **`10 FF C0 04` e `08` (velocidade):** sem resposta, e o tempo de impressão ficou igual.

São resultados de uma impressora, um rolo e uma foto. Recuar o papel não é uma função documentada:
experimenta por tua conta e risco, com a força mais leve, e para se a impressora avisar de calor.

### A seguir

1. Corrigir a pré-visualização com digitalizações novas.
2. Afinar os limites com mais do que uma foto.
