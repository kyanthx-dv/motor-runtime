# Ruínas do Eco (jogo vitrine)

Aventura de exploração 2D que usa, num só jogo, o que o motor já tem: mapa de tiles gerado por ruído, IA de inimigos
(lobos perseguem com A*, guardas patrulham, coelhos fogem), diálogos com escolhas, itens e mochila, quests
(por item e por variável), listas/tabelas (placar que fica salvo), ação com nome (Q = poção, `y` no controle),
scripts com `math.noise`, partículas, efeitos de tela e a interface "vidro".

**Como jogar:** WASD/setas andam, E/Espaço falam, Q usa a poção. Fale com o Ancião (laranja-claro), pegue os 5 cristais
(verde-água), entre nas ruínas e leve tudo ao altar. Lobos (vermelhos) e guardas (laranja) tiram vida; coelhos e moedas
dão moedas; o Mercador (roxo) vende poção por 3 moedas. `R` reinicia.

**Missões extras:** a Fazendeira (3 coelhos, paga 8 moedas), a Herbalista (4 cogumelos vermelhos perto das árvores, dá uma poção) e o
baú esquecido (pergunte ao Mercador sobre o tesouro; o baú tem 15 moedas). Cada missão extra vale +150 pontos. Placas e baú se
lêem/abrem com E ou tocando neles. O dia vira noite devagar e o vermelho na tela avisa dano.

**Mundo novo:** `python3 gerar.py 12` (qualquer número) refaz `cena.json` e os scripts com outra semente. O gerador confere
por busca em largura que o começo, a ruína e os objetos são alcançáveis.

**Pontos:** 100 por cristal, 10 por moeda, 50 por vida restante e um bônus de tempo (até 600). O placar guarda todas as
partidas (`estado.dados.placar`, em `persistir_dados`) e a tela final mostra a melhor.

**Props:** árvores, arbustos, flores, barraca, pilares, estátuas e o baú são objetos `Prop` (veja `docs/GUIA-RAPIDO.md`): o jogador passa
por trás das copas (elas ficam transparentes), a mata densa bloqueia pelo tile e as árvores soltas só pelo tronco.
`python3 arte_props.py` refaz `assets/props` (depois `python3 gerar.py`).

**Arte:** `python3 arte.py` refaz as imagens em pixel art (`assets/sprites`, precisa do Pillow). O movimento do jogador é feito pelo
script `jogador.rhai` (um script que escreve `e.vx`/`e.vy` manda na velocidade; por isso ele também anda).
