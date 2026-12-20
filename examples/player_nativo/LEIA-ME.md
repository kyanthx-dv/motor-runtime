# player_nativo (spike)

Player nativo em Rust + SDL2, sem Flutter, sobre o `runtime-core` (que não conhece SDL2). Não é o exportador final.

## Pacote de jogo (etapa 1)

```
jogo/
├── cena.json     formato do contrato: { formato, estado, entidades }
└── assets/       vazia por enquanto (.gitkeep)
```

- `cena.json` é lido, validado e convertido **uma vez**, no arranque. O laço por quadro não toca em JSON.
- Visual de cada entidade com `Transform`: componente opcional `Retangulo { w, h, cor: [r, g, b] }` (inteiros; `w` e `h` de 1 a 1000;
  cor de 0 a 255; padrão 6x6 cinza). Entidades sem `Transform` existem na cena mas não são desenhadas.
- A ordem das entidades no JSON é a ordem de desenho (a primeira fica atrás).
- Erros são frases legíveis que citam o arquivo: JSON inválido (linha e coluna), erro do contrato (código estável, ex.
  `save_invalido`, `formato_futuro`), `Retangulo` inválido (qual entidade e o que está errado) ou arquivo ausente.
  No computador o processo termina com código 1 e a mensagem em stderr; no Android a mensagem aparece numa caixa de diálogo.
- Escopo mínimo: retângulos coloridos. Sem sprites, texturas, física de colisão, áudio, scripts, input mapeado, várias cenas ou exportação.

### Computador (Windows)

```
player --jogo caminho\para\jogo
```

### Android

A CI copia `jogos/recolhe-e-desvia/` (o jogo de exemplo) para `assets/jogo/` dentro do APK e o player lê `jogo/cena.json` dali (SDL lê os assets do APK),
sem rede e sem arquivos externos. O HUD mostra `N` (entidades) e `PACOTE`; a cena manual tem 12 entidades.

Toque na metade de baixo (ou Espaço) pausa; Esc ou Voltar fecha. Com pacote, a troca de carga (teclas 1/2/3, toque em cima) fica desligada.

## Sem pacote

`player` sem `--jogo` roda a carga sintética de teste (1.000/5.000/10.000 entidades) usada na prova de desempenho.

## Jogo de exemplo: Recolhe e Desvia

`jogos/recolhe-e-desvia/` é a fatia vertical do Jogo v1: câmera que segue o jogador, entrada (setas/WASD ou direcional de toque na metade
esquerda), moedas (sensores, `gatilho`), perigos que quicam (`colisao`), regras em `estado.regras` e HUD em `estado.hud`.
O artefato `player-nativo-windows-x64` da CI traz `player.exe`, `jogo/` e `JOGAR.bat` (duplo clique). Limite conhecido da v1: as regras ainda
não têm condição (`se`), então a partida não tem tela de fim.
