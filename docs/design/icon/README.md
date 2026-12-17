# Ícone e símbolo do Workbench

Aprovados por você em 19/11/2026. No app desde a fase 6 (`docs/reports/phase-6.md`): `src-tauri\icons` (executável, janela, barra de tarefas e bandeja) e `public\mark.svg` (barra lateral e "Sobre"). Os arquivos do ícone da fase 4 saíram na limpeza de 25/11/2026; estão no histórico do git (até o commit `5778cc5`, em `docs/design/icon/archive/phase4/`).

| Arquivo | Uso |
|---|---|
| `workbench-icon.svg` | Ícone do app: executável, barra de tarefas, janela e tamanhos de 48 px para cima. |
| `workbench-icon-small.svg` | O mesmo ícone para 16 a 32 px (bandeja): o quadrado ocupa a tela toda e o W é 16% maior, para continuar legível. |
| `workbench-mark.svg` | Símbolo dentro do app, nos temas claro e escuro: o W com o gradiente do ícone e as faces sombreadas por um véu branco, sem o quadrado. |
| `gen_icon.py` | Gera os três a partir da geometria medida no logo final. |

## Origem

- **Ícone:** redesenho em vetor de `Geometric W Cube on Gradient.png`, o logo final feito no GPT.
  - O SVG que veio com ele não conferia com o PNG: os cantos, a margem e a parte de baixo do W eram diferentes.
  - O redesenho coincide com o PNG em 97,3% dos pixels. A diferença é a borda mais suave do PNG.
- **Símbolo:** a ideia da versão `Futuristic W Cube App Icon.png` (o W sem o quadrado, com gradiente). O gradiente foi trocado pelo do ícone, mais forte, porque a primeira versão ficava estranha no tema escuro e sumia no claro.

## Medidas

- **Quadrado:** 960 de 1024 px, com cantos de raio 211 (22%), a mesma margem do ícone da fase 4.
- **Inclinação das faces:** as de cima a ~28°, as de baixo do W a ~34°.
- **Gradiente do fundo** (diagonal): `#0080FF` → `#0869FC` (15%) → `#3B32FC` (50%) → `#7E17FB` (85%) → `#8A0FFC`.
- **Faces do ícone:** `#FFFFFF` (topo e pilar esquerdo), `#DEE0E8` (pilar direito), `#E5E6EE` e `#D2D5DD` (partes de baixo do W).
- **Gradiente do símbolo:** `#0A8BFF` → `#3B3BFC` (45%) → `#8A12FC`. O véu branco vale 55% no topo, 32% no pilar esquerdo, 18% e 6% nas partes de baixo, e 0 no pilar direito.

## Gerar de novo

```powershell
python -I docs\design\icon\gen_icon.py docs\design\icon
```

Depois, os arquivos do app (fase 6):

```powershell
npx tauri icon docs\design\icon\workbench-icon-small.svg -o $env:TEMP\icon-small
npx tauri icon docs\design\icon\workbench-icon.svg -o $env:TEMP\icon-normal
.\scripts\phase6\merge-ico.ps1 -Small $env:TEMP\icon-small\icon.ico -Normal $env:TEMP\icon-normal\icon.ico -Out src-tauri\icons\icon.ico
# 32x32.png da versão pequena; 64x64.png, 128x128.png, 128x128@2x.png e icon.png da normal
Copy-Item docs\design\icon\workbench-mark.svg public\mark.svg
cargo clean --release -p workbench-app
```

- O `.ico` tem 16, 24 e 32 px da versão pequena e 48, 64 e 256 px da normal. Sem o `-Out`, o script só mostra as camadas.
- A bandeja carrega a camada do tamanho de ícone pequeno do Windows (16 px a 100%), que é a da versão pequena.
