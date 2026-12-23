#!/usr/bin/env python3
"""Gera o mundo de "Ruínas do Eco" (cena.json + scripts) a partir de uma semente.

Uso: python3 gerar.py [semente]   (padrão 7).  O mapa é ruído fractal (água, areia, grama, árvores),
com uma ruína no centro e uma trilha garantida do começo até a porta, para o jogo sempre ter solução.
Tudo é conferido por busca em largura: nada importante nasce preso. Veja o README no fim do arquivo.
"""
import json, math, random, sys, os, collections

SEMENTE = int(sys.argv[1]) if len(sys.argv) > 1 else 7
rng = random.Random(SEMENTE)
C, L, T = 64, 40, 32  # colunas, linhas, tamanho do tile


# ---------- ruído de valor suavizado, em oitavas ----------
def _grade(s):
    r = random.Random(s)
    return [[r.random() for _ in range(C // 2 + 4)] for _ in range(L // 2 + 4)]


def _suave(t):
    return t * t * (3 - 2 * t)


def ruido(g, x, y):
    x0, y0 = int(x), int(y)
    fx, fy = _suave(x - x0), _suave(y - y0)
    a = g[y0][x0] + (g[y0][x0 + 1] - g[y0][x0]) * fx
    b = g[y0 + 1][x0] + (g[y0 + 1][x0 + 1] - g[y0 + 1][x0]) * fx
    return a + (b - a) * fy


G1, G2, G3 = _grade(SEMENTE), _grade(SEMENTE + 1), _grade(SEMENTE + 2)


def altura(c, l):
    return 0.65 * ruido(G1, c / 4, l / 4) + 0.35 * ruido(G1, c / 2, l / 2)


# códigos: 1 grama escura, 2 grama, 3 grama clara, 4 areia, 5 água*, 6 árvore*, 7 pedra*, 8 piso, 9 parede* (* = sólido)
SOLIDOS = {5, 6, 7, 9}
mapa = [[2] * C for _ in range(L)]
for l in range(L):
    for c in range(C):
        h = altura(c, l)
        v = ruido(G2, c / 3, l / 3)
        if h < 0.36:
            k = 5
        elif h < 0.41:
            k = 4
        else:
            k = 1 if v < 0.38 else (3 if v > 0.62 else 2)
            if ruido(G3, c / 2.2, l / 2.2) > 0.66 and h > 0.45:
                k = 6
            elif rng.random() < 0.018:
                k = 7
        if c in (0, C - 1) or l in (0, L - 1):
            k = 6  # borda do mundo
        mapa[l][c] = k

# ruína no centro: salão com paredes, piso e duas portas (esquerda e direita)
RX0, RX1, RY0, RY1 = 26, 37, 15, 24
for l in range(RY0 - 3, RY1 + 4):
    for c in range(RX0 - 3, RX1 + 4):
        mapa[l][c] = 2
for l in range(RY0, RY1 + 1):
    for c in range(RX0, RX1 + 1):
        borda = l in (RY0, RY1) or c in (RX0, RX1)
        mapa[l][c] = 9 if borda else 8
for l in (19, 20):
    mapa[l][RX0] = 8
    mapa[l][RX1] = 8
# desgaste: alguns pedaços de parede viram piso
for _ in range(7):
    c, l = rng.randint(RX0 + 1, RX1 - 1), rng.choice((RY0, RY1))
    mapa[l][c] = 8

# começo: clareira e trilha de areia até a porta da ruína (garante o caminho)
SC, SL = 5, 19
for l in range(SL - 4, SL + 5):
    for c in range(SC - 4, SC + 5):
        mapa[l][c] = 2
for c in range(SC - 4, RX0):
    for l in (19, 20):
        if mapa[l][c] in SOLIDOS:
            mapa[l][c] = 4
        elif mapa[l][c] != 8:
            mapa[l][c] = 4 if (c + l) % 3 else 2


def livre(c, l):
    return 0 <= c < C and 0 <= l < L and mapa[l][c] not in SOLIDOS


def folga(c, l):  # espaço para um corpo de 20 px: o tile e os 8 vizinhos livres
    return all(livre(c + a, l + b) for a in (-1, 0, 1) for b in (-1, 0, 1))


# alcançáveis a partir do começo
def calcular_alcance():
    alc = {(SC, SL)}
    fila = collections.deque([(SC, SL)])
    while fila:
        c, l = fila.popleft()
        for a, b in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            p = (c + a, l + b)
            if p not in alc and livre(*p):
                alc.add(p)
                fila.append(p)
    return alc


alcance = calcular_alcance()
cands = sorted(p for p in alcance if folga(*p))
rng.shuffle(cands)


def pega(minimo_do_comeco, longe_de=(), dist=0):
    for i, (c, l) in enumerate(cands):
        if math.hypot(c - SC, l - SL) < minimo_do_comeco:
            continue
        if RX0 - 1 <= c <= RX1 + 1 and RY0 - 1 <= l <= RY1 + 1:
            continue  # nada dentro da ruína além do altar
        if any(math.hypot(c - a, l - b) < dist for a, b in longe_de):
            continue
        if any(math.hypot(c - a, l - b) < 5 for a, b in RESERVA):
            continue
        cands.pop(i)
        return c, l
    raise SystemExit("sem espaço no mapa; tente outra semente")


def px(c, l):
    return c * T + T // 2, l * T + T // 2


ents, nid = [], [0]


# clareiras dos NPCs novos e do baú: escolhidas ANTES de espalhar moedas e inimigos. O terreno em volta vira grama
# (água, árvore e pedra somem), então sempre cabe um acampamento, e o centro já é alcançável a partir do começo.
def escolhe_centro(minimo, longe_de, dist, vizinho_arvore=False):
    for c, l in cands:
        if math.hypot(c - SC, l - SL) < minimo or not (4 <= c < C - 4 and 3 <= l < L - 3):
            continue
        if RX0 - 5 <= c <= RX1 + 5 and RY0 - 5 <= l <= RY1 + 5:
            continue
        if any(math.hypot(c - a, l - b) < dist for a, b in longe_de):
            continue
        if vizinho_arvore and not any(mapa[l + b][c + a] == 6 for a in range(-5, 6) for b in range(-4, 5)
                                      if 0 < l + b < L - 1 and 0 < c + a < C - 1):
            continue
        return c, l
    raise SystemExit("sem espaço para uma clareira; tente outra semente")


def carvar(c, l, rc=3, rl=2):
    for a in range(-rc, rc + 1):
        for b in range(-rl, rl + 1):
            if 0 < c + a < C - 1 and 0 < l + b < L - 1 and mapa[l + b][c + a] in SOLIDOS:
                mapa[l + b][c + a] = 2


RESERVA = []
for (mn, dist, arv, rc, rl) in ((16, 0, False, 3, 2), (18, 12, True, 3, 2), (22, 10, False, 2, 2)):
    c0, l0 = escolhe_centro(mn, [(SC, SL)] + RESERVA, dist, arv)
    carvar(c0, l0, rc + 1, rl + 1)
    RESERVA.append((c0, l0))
(fc, fl), (hc, hl), (bc, bl) = RESERVA
alcance = calcular_alcance()
cands = sorted(p for p in alcance if folga(*p) and p not in RESERVA)
rng.shuffle(cands)


# ---------- entidades ----------
SPRITES = {"jogador": "jogador", "anciao": "anciao", "mercador": "mercador", "guarda": "guarda",
           "lobo": "lobo", "coelho": "coelho", "cristal": "cristal", "moeda": "moeda", "altar": "altar",
           "fazendeira": "fazendeira", "herbalista": "herbalista"}
PESSOAS = ("jogador", "guarda", "anciao", "mercador", "fazendeira", "herbalista")


def nova(nome, c, l, cor, w, h, etiquetas, corpo=None, extra=None):
    nid[0] += 1
    x, y = px(c, l) if isinstance(c, int) else c
    e = {"id": nid[0], "nome": nome, "Transform": {"x": x, "y": y},
         "Retangulo": {"w": w, "h": h, "cor": cor}, "Etiquetas": etiquetas}
    if corpo:
        e["Body"] = corpo
    if extra:
        e.update(extra)
    base = nome.rstrip("0123456789")
    if base in SPRITES:
        e["Sprite"] = {"arquivo": f"sprites/{SPRITES[base]}.png"}
        if base in ("cristal", "moeda", "coelho"):
            e["Transform"]["escala"] = 1.5
        if base in PESSOAS:
            e["Sprite"]["origem"] = {"x": 0.5, "y": 0.86}  # a posição é o PÉ: hitbox embaixo e ordem por Y certa
        if base in ("jogador", "guarda", "coelho"):
            e["Sprite"]["espelhar"] = "auto"
        if base == "lobo":
            e["Sprite"].update({"espelhar": "auto", "olha": "esquerda"})
    ents.append(e)
    return e


paleta = [
    {"quadro": [0, 0]}, {"quadro": [1, 0]}, {"quadro": [2, 0]}, {"quadro": [3, 0]},
    {"solido": True, "quadros": [[4, 0], [5, 0]], "fps": 2},
    {"solido": True, "quadro": [0, 1]}, {"solido": True, "quadro": [1, 1]},
    {"quadro": [6, 0]}, {"solido": True, "quadro": [7, 0]},
    {"solido": True, "quadro": [0, 0]},  # 10: grama escura sólida (miolo de mata e pedras, com prop por cima)
]
nova_t = {"id": 1, "nome": "chao", "Transform": {"x": 0, "y": 0},
          "Tiles": {"tamanho": T, "colunas": C, "linhas": L, "dados": [k for r in mapa for k in r], "tileset": {"arquivo": "sprites/tiles.png", "w": 16, "h": 16}, "paleta": paleta}}
ents.append(nova_t)
nid[0] = 1

jog = nova("jogador", SC, SL, [85, 221, 255], 20, 20, ["jogador"],
           {"w": 14, "h": 10, "massa": 1}, {"Velocity": {"vx": 0, "vy": 0},
                                           "Script": {"arquivo": "scripts/jogador.rhai"},
                                           "basico": {"equipe": "herois"},
                                           # Mira livre: o joystick da direita escreve mira_x/mira_y/mirando; arrastar = apontar e atirar.
                                           "Armas": {"tem": ["espada", "pistola", "espingarda"], "atual": "espada",
                                                     "mira": {"variaveis": {"x": "mira_x", "y": "mira_y", "ativo": "mirando"}},
                                                     "disparo": "mira"}})
anc_c, anc_l = SC + 3, SL - 2
mer_c, mer_l = SC + 3, SL + 2
FALAR_TODOS = ["tecla", "toque", "botao"]
nova("anciao", anc_c, anc_l, [255, 200, 80], 20, 24, ["anciao"], {"w": 24, "h": 24, "massa": 0, "sensor": True},
     {"Falar": {"chamar": FALAR_TODOS, "distancia": 70, "texto": "Falar",
                "dialogo": [{"dialogo": "anciao", "se": [{"variavel": "quest_cristais", "op": "==", "valor": 0}]},
                            {"dialogo": "anciao_dica", "se": [{"variavel": "quest_cristais", "op": "==", "valor": 1}]},
                            {"dialogo": "anciao_ok", "se": [{"variavel": "quest_cristais", "op": "==", "valor": 2}]}]}})
nova("mercador", mer_c, mer_l, [190, 120, 255], 20, 24, ["mercador"], {"w": 24, "h": 24, "massa": 0, "sensor": True},
     {"Falar": {"chamar": FALAR_TODOS, "distancia": 70, "texto": "Comprar", "dialogo": "mercador"}})
ax, ay = ((RX0 + RX1 + 1) * T) // 2, ((RY0 + RY1 + 1) * T) // 2
nova("altar", (ax, ay), 0, [255, 240, 170], 36, 36, ["altar"], {"w": 52, "h": 52, "massa": 0, "sensor": True})
nova("zona_ruina", ((RX0 + RX1 + 1) * T // 2, (RY0 + RY1 + 1) * T // 2), 0, [0, 0, 0], 1, 1, ["ruina"],
     {"w": (RX1 - RX0 - 1) * T, "h": (RY1 - RY0 - 1) * T, "massa": 0, "sensor": True})

usados = [(SC, SL)]
for i in range(5):
    c, l = pega(10, usados, 9)
    usados.append((c, l))
    nova(f"cristal{i + 1}", c, l, [120, 255, 240], 14, 14, ["cristal"], {"w": 18, "h": 18, "massa": 0, "sensor": True},
         {"Script": {"arquivo": "scripts/brilho.rhai"}})
# Arte da bala (aponta para a direita; o motor gira para onde ela vai) e do machado.
from PIL import Image as _Im
_b = _Im.new("RGBA", (14, 6), (0, 0, 0, 0))
for _x in range(2, 12):
    for _y in (2, 3):
        _b.putpixel((_x, _y), (255, 214, 90, 255))
for _y in (1, 2, 3, 4):
    _b.putpixel((12, _y), (255, 255, 230, 255))
_b.putpixel((13, 2), (255, 255, 255, 255))
_b.putpixel((13, 3), (255, 255, 255, 255))
for _x in range(0, 3):
    _b.putpixel((_x, 2), (255, 150, 60, 200))
_b.save("assets/sprites/bala.png")
_m = _Im.new("RGBA", (16, 16), (0, 0, 0, 0))
for _y in range(3, 15):
    _m.putpixel((7, _y), (140, 90, 50, 255))
    _m.putpixel((8, _y), (110, 70, 40, 255))
for _y in range(2, 8):
    for _x in range(8, 14 - abs(_y - 5)):
        _m.putpixel((_x, _y), (200, 205, 215, 255))
_m.save("assets/sprites/machado.png")
# Modelo da bala da pistola (fica fora da mapa): qualquer objeto serve de bala, com sprite, corpo e script próprios.
nova("bala_modelo", (-500.0, -500.0), None, [255, 214, 90], 14, 6, ["projetil"],
     {"raio": 3, "massa": 1, "sensor": True, "semGravidade": True, "amortecimento": 0},
     {"Velocity": {"vx": 0, "vy": 0}, "Sprite": {"arquivo": "sprites/bala.png"}})
# Arma como objeto do mapa: o machado no chão define a arma (componente Arma) e o coletável a entrega a quem pegar.
nova("machado", SC + 2, SL + 1, [200, 205, 215], 16, 16, ["item"], {"w": 16, "h": 16, "massa": 0, "sensor": True},
     {"Sprite": {"arquivo": "sprites/machado.png"},
      "Arma": {"nome": "Machado", "tipo": "corpo", "dano": 3, "knockback": 420, "cadencia": 0.7, "alcance": 40, "arco": 200,
               "som_disparo": "golpe", "som_acerto": "acerto", "feedback": {"tremer": 4, "hit_stop": 0.06}},
      "Coletavel": {"modo": ["tocar", "tecla"], "distancia": 22,
                    "chamar": [{"comando": "armas.dar", "args": {"arma": "machado"}}],
                    "som": "cristal", "particulas": "brilho"}})
for i in range(14):
    c, l = pega(5, usados, 3)
    usados.append((c, l))
    nova(f"moeda{i + 1}", c, l, [255, 214, 64], 12, 12, ["moeda"], {"w": 16, "h": 16, "massa": 0, "sensor": True},
         # Coletável pronto: o ímã puxa a moeda quando o jogador chega perto; sem regra nenhuma.
         {"Coletavel": {"modo": ["tocar", "ima"], "distancia": 14, "ima": {"raio": 70, "velocidade": 260},
                        "dar": {"item": "moeda"}, "som": "moeda", "particulas": "brilho"}})
for i in range(8):
    c, l = pega(8)
    nova(f"coelho{i + 1}", c, l, [255, 225, 235], 12, 12, ["coelho"], {"w": 16, "h": 16, "massa": 0, "sensor": True},
         {"Velocity": {"vx": 0, "vy": 0}, "IA": {"modo": "fugir", "velocidade": 55, "ver": 110}})
for i in range(6):
    c, l = pega(16)
    nova(f"lobo{i + 1}", c, l, [230, 70, 70], 20, 16, ["inimigo", "lobo"], {"w": 18, "h": 11, "massa": 1},
         {"Velocity": {"vx": 0, "vy": 0},
          "basico": {"equipe": "monstros"}, "vida": {"max": 3, "atual": 3},
          "IA": {"modo": "perseguir", "velocidade": 78, "ver": 200, "mapa": "chao", "raio": 10}})
guardas = 0
for c, l in list(cands):
    if guardas == 4:
        break
    if math.hypot(c - SC, l - SL) < 12 or (RX0 - 3 <= c <= RX1 + 3 and RY0 - 3 <= l <= RY1 + 3):
        continue
    if any(math.hypot(c - a, l - b) < 6 for a, b in RESERVA):
        continue
    for tam in (6, 5, 4):
        if all(folga(c + k, l) for k in range(tam)):
            p0, p1 = px(c, l), px(c + tam - 1, l)
            nova(f"guarda{guardas + 1}", c, l, [255, 150, 50], 22, 22, ["inimigo", "guarda"], {"w": 16, "h": 10, "massa": 1},
                 {"Velocity": {"vx": 0, "vy": 0},
                  "basico": {"equipe": "monstros"}, "vida": {"max": 5, "atual": 5},
                  "IA": {"modo": "patrulhar", "velocidade": 62, "esperar": 0.6, "pontos": [list(p0), list(p1)],
                         "ver": 130, "mapa": "chao", "raio": 9}})
            for k in range(-1, tam + 1):
                if (c + k, l) in cands:
                    cands.remove((c + k, l))
            guardas += 1
            break


# ---------- props, decoração e missões extras ----------
contagem = collections.Counter()


def cond(v, op, val):
    return [{"variavel": v, "op": op, "valor": val}]



def prop(base, arq, x, y, tronco=None, esm=None, escala=2, etq=None, extra=None, quadro=None):
    nid[0] += 1
    contagem[base] += 1
    p = {"arquivo": f"props/{arq}.png"}
    if escala != 1:
        p["escala"] = escala
    if tronco:
        p["tronco"] = tronco
    if esm:
        p["esmaecer"] = esm
    if quadro:
        p["quadro"] = quadro
    e = {"id": nid[0], "nome": f"{base}{contagem[base]}", "Transform": {"x": round(x), "y": round(y)}, "Prop": p}
    if etq:
        e["Etiquetas"] = etq
    if extra:
        e.update(extra)
    ents.append(e)
    return e


def pe(c, l, dx=0.0, dy=0.0):
    """Posição (pé) de um objeto no tile (c, l): perto da borda de baixo, para a hitbox ficar embaixo."""
    return c * T + T / 2 + dx, l * T + T - 4 + dy


vis = [row[:] for row in mapa]      # o que o jogador vê: árvores e pedras viram props sobre grama


for l in range(1, L - 1):
    for c in range(1, C - 1):
        if mapa[l][c] in (6, 7):
            vis[l][c] = 10   # mata densa e pedra: tile sólido (poucos colisores e a IA enxerga), com props por cima
ARVORES = [("arvore1", 0.5), ("arvore2", 0.25), ("arvore3", 0.08), ("pinheiro", 0.17)]
for l in range(1, L - 1):
    for c in range(1, C - 1):
        if mapa[l][c] == 6:
            k, nome = rng.random(), "arvore1"
            acum = 0.0
            for n, p in ARVORES:
                acum += p
                if k <= acum:
                    nome = n
                    break
            x, y = pe(c, l, rng.uniform(-5, 5), rng.uniform(-3, 2))
            prop("arvore", nome, x, y, None, 0.45)  # a mata densa bloqueia pelo tile; só a copa esmaece
        elif mapa[l][c] == 7:
            x, y = pe(c, l, rng.uniform(-3, 3), -2)
            prop("pedra", "pedra", x, y, escala=1.5)  # o colisor é o tile sólido


def ocupado(c, l, folga_t=1):
    """Tem alguma entidade importante (NPC, item, inimigo) por perto do tile?"""
    for e in ents[1:]:
        if "Prop" in e or "Transform" not in e:
            continue
        ex, ey = e["Transform"]["x"], e["Transform"]["y"]
        if abs(ex // T - c) <= folga_t and abs(ey // T - l) <= folga_t:
            return True
    return False


def gente(nome, c, l, dialogo, texto="Falar"):
    return nova(nome, c, l, [255, 255, 255], 20, 24, [nome], {"w": 24, "h": 24, "massa": 0, "sensor": True},
                {"Falar": {"chamar": FALAR_TODOS, "distancia": 70, "texto": texto, "dialogo": dialogo}})


def estados(nome, quest):
    return [{"dialogo": nome, "se": cond(f"quest_{quest}", "==", 0)},
            {"dialogo": f"{nome}_dica", "se": cond(f"quest_{quest}", "==", 1)},
            {"dialogo": f"{nome}_ok", "se": cond(f"quest_{quest}", "==", 2)}]


# acampamento do começo: barraca, fogueira, barris, caixote e uma placa na trilha
prop("barraca", "barraca", *pe(SC - 2, SL - 3, 0, 2), {"w": 56, "h": 12}, 0.55, escala=1.5)
prop("fogueira", "fogueira", *pe(SC + 1, SL + 3, 6, 0), {"raio": 8}, escala=1.5)
prop("barril", "barril", *pe(SC - 3, SL - 1, 2, 0), {"w": 18, "h": 10})
prop("barril", "barril", *pe(SC - 3, SL - 1, 22, 2), {"w": 18, "h": 10})
prop("caixote", "caixote", *pe(SC - 4, SL + 2, 8, 0), {"w": 20, "h": 10}, escala=1.8)
prop("placa", "placa", *pe(SC + 1, SL - 1, 0, 0), {"w": 10, "h": 6}, escala=1.6,
     etq=["placa"], extra={"Falar": {"chamar": ["tecla", "toque", "botao"], "distancia": 60, "texto": "Ler", "dialogo": "placa_inicio"}})

# Fazendeira (coelhos), Herbalista (cogumelos), baú do tesouro
gente("fazendeira", fc, fl, estados("fazendeira", "coelhos"))
for dc in (-2, -1, 1, 2):
    prop("cerca", "cerca", *pe(fc + dc * 0.9, fl - 2, 0, 0), {"w": 26, "h": 6}, escala=1.8)
prop("barril", "barril", *pe(fc - 2, fl + 1, 6, 0), {"w": 18, "h": 10})
prop("caixote", "caixote", *pe(fc + 2, fl + 1, -4, 0), {"w": 20, "h": 10}, escala=1.8)
gente("herbalista", hc, hl, estados("herbalista", "cogumelos"))
prop("arbusto", "arbusto", *pe(hc - 2, hl - 1, 0, 0), escala=1.8)
prop("arbusto", "arbusto", *pe(hc + 2, hl - 1, 0, 0), escala=1.8)
prop("tronco", "tronco", *pe(hc + 1, hl + 2, 0, 0), {"w": 46, "h": 10}, escala=1.5)
prop("cogumelo", "cogumelo_marrom", *pe(hc - 1, hl + 1, 4, 0), escala=2)
prop("cogumelo", "cogumelo", *pe(hc - 2, hl + 1, 10, 0), escala=2)
for i in range(4):  # os cogumelos a coletar ficam perto de árvores
    for k, (c, l) in enumerate(cands):
        if not any(mapa[l + b][c + a] == 6 for a in range(-2, 3) for b in range(-2, 3) if 0 <= l + b < L and 0 <= c + a < C):
            continue
        if math.hypot(c - SC, l - SL) < 9 or any(math.hypot(c - a, l - b) < 6 for a, b in usados) \
                or any(math.hypot(c - a, l - b) < 5 for a, b in RESERVA):
            continue
        cands.pop(k)
        usados.append((c, l))
        prop("cogumelo_item", "cogumelo", *pe(c, l, 0, -6), {"w": 18, "h": 18, "sensor": True}, escala=2, etq=["cogumelo"])
        break
    else:
        raise SystemExit("sem espaço para os cogumelos; tente outra semente")
bx, by = pe(bc, bl, 0, 0)
prop("bau", "bau", bx, by, {"w": 26, "h": 10}, escala=1.6, etq=["bau"], quadro={"w": 20, "h": 18},
     extra={"Animacao": {"atual": "fechado", "animacoes": {"fechado": {"linha": 0, "quadros": 1, "fps": 1},
                                                           "aberto": {"linha": 1, "quadros": 1, "fps": 1}}},
            "Falar": {"chamar": ["tecla", "toque", "botao"], "distancia": 60, "texto": "Abrir",
                      "dialogo": [{"dialogo": "bau_abrir", "se": cond("quest_tesouro", "==", 1)},
                                  {"dialogo": "bau_vazio", "se": cond("quest_tesouro", "==", 2)}, "bau_trancado"]}})
ents[-1]["nome"] = "bau"
for dc, dl in ((-2, -1), (2, -1), (-2, 1), (2, 1)):
    prop("lapide", "lapide", *pe(bc + dc, bl + dl, rng.uniform(-4, 4), 0), escala=1.8)
prop("pilar", "pilar_quebrado", *pe(bc - 1, bl - 2, 0, 0), {"w": 18, "h": 10}, 0.5)
prop("placa", "placa", *pe(bc + 1, bl + 2, 0, 0), {"w": 10, "h": 6}, escala=1.6, etq=["placa"],
     extra={"Falar": {"chamar": ["tecla", "toque", "botao"], "distancia": 60, "texto": "Ler", "dialogo": "placa_bau"}})


def direcao(dx, dy):
    ns = -1 if dy < -4 else (1 if dy > 4 else 0)
    lo = 1 if dx > 4 else (-1 if dx < -4 else 0)
    return {(-1, 1): "nordeste", (-1, -1): "noroeste", (1, 1): "sudeste", (1, -1): "sudoeste",
            (-1, 0): "norte", (1, 0): "sul", (0, 1): "leste", (0, -1): "oeste", (0, 0): "perto da trilha"}[(ns, lo)]


DIR_BAU = direcao(bc - SC, bl - SL)

# ruínas: pilares nas portas e nos cantos, estátuas, tochas, lápides em volta
for (c, l) in ((RX0 - 2, 18), (RX0 - 2, 21), (RX1 + 2, 18), (RX1 + 2, 21)):
    prop("pilar", "pilar", *pe(c, l, 0, 0), {"w": 20, "h": 10}, 0.5)
for (c, l) in ((RX0 + 2, RY0 + 2), (RX1 - 2, RY0 + 2), (RX0 + 2, RY1 - 2), (RX1 - 2, RY1 - 2)):
    prop("pilar", "pilar" if rng.random() < 0.6 else "pilar_quebrado", *pe(c, l, 0, 0), {"w": 20, "h": 10}, 0.5)
for c in (31, 34):
    prop("estatua", "estatua", *pe(c, RY0 + 1, 0, 0), {"w": 22, "h": 10}, 0.5, escala=1.8)
for (c, l) in ((RX0 + 1, 18), (RX0 + 1, 21), (RX1 - 1, 18), (RX1 - 1, 21)):
    prop("tocha", "tocha", *pe(c, l, 0, 0), escala=2)
for _ in range(7):
    for _t in range(40):
        c, l = rng.randint(RX0 - 4, RX1 + 4), rng.randint(RY0 - 4, RY1 + 4)
        fora = not (RX0 - 1 <= c <= RX1 + 1 and RY0 - 1 <= l <= RY1 + 1)
        if fora and livre(c, l) and mapa[l][c] != 4 and l not in (19, 20) and not ocupado(c, l):
            prop("lapide", "lapide", *pe(c, l, rng.uniform(-6, 6), 0), escala=1.8)
            break

# decoração espalhada: flores em canteiros, mato, pedrinhas, cogumelos, arbustos e troncos
grama = [(c, l) for l in range(1, L - 1) for c in range(1, C - 1)
         if vis[l][c] in (1, 2, 3) and livre(c, l) and not (RX0 - 1 <= c <= RX1 + 1 and RY0 - 1 <= l <= RY1 + 1)]
for _ in range(34):  # canteiros de flores de uma cor
    c, l = rng.choice(grama)
    cor = rng.choice(("flor_vermelha", "flor_amarela", "flor_azul", "flor_branca"))
    for _k in range(rng.randint(4, 8)):
        x, y = pe(c, l, rng.uniform(-30, 30), rng.uniform(-26, 6))
        prop(cor, cor, x, y)
for _ in range(150):
    c, l = rng.choice(grama)
    x, y = pe(c, l, rng.uniform(-14, 14), rng.uniform(-12, 2))
    prop("mato", "mato", x, y)
for _ in range(50):
    c, l = rng.choice(grama)
    x, y = pe(c, l, rng.uniform(-14, 14), rng.uniform(-12, 2))
    prop("pedrinha", "pedrinha", x, y)
for _ in range(14):
    c, l = rng.choice(grama)
    x, y = pe(c, l, rng.uniform(-10, 10), -4)
    prop("cogumelo", rng.choice(("cogumelo_marrom", "cogumelo")), x, y)
solidos_deco = 0
for _ in range(900):
    if solidos_deco >= 46:
        break
    c, l = rng.choice(grama)
    if not (folga(c - 1, l) and folga(c, l) and folga(c + 1, l)) or ocupado(c, l, 1):
        continue
    if l in (18, 19, 20, 21) and c < RX0:
        continue  # trilha principal livre
    if any(math.hypot(c - a, l - b) < 3 for a, b in RESERVA):
        continue
    if solidos_deco < 36:  # árvores soltas: hitbox só no tronco, copa esmaece
        nome = rng.choice(("arvore1", "arvore1", "arvore2", "arvore3", "pinheiro"))
        prop("arvore", nome, *pe(c, l, rng.uniform(-6, 6), rng.uniform(-2, 2)),
             {"w": 10 if nome != "pinheiro" else 8, "h": 8}, 0.45)
    elif rng.random() < 0.5:
        prop("tronco", "tronco", *pe(c, l, 0, 0), {"w": 46, "h": 10}, escala=1.5)
    else:
        prop("arbusto", "arbusto", *pe(c, l, rng.uniform(-4, 4), 0), escala=1.8)
    solidos_deco += 1

# o chão desenhado troca árvore e pedra por grama
ents[0]["Tiles"]["dados"] = [k for row in vis for k in row]

# ---------- estado ----------
tr = "fontes/LiberationSans-Bold.ttf"
V = {"vida": 5, "imune": 0, "imune_t": 0, "tempo": 0, "fim": 0, "registrado": 0, "pontuacao": 0, "melhor": 0,
     "ruina": 0, "altar_ativo": 0, "dica": 1, "dica_t": 0, "aviso": 0, "aviso_t": 0,
     "curar_prev": 0, "botao_curar": False, "noite": 0, "dano_tom": 0, "bau_aberto": 0, "lobos_abatidos": 0, "guardas_abatidos": 0,
     "mira_x": 0, "mira_y": 0, "mirando": False}
vidro = {"cor": [0, 0, 0], "alfa": 0.6, "raio": 10, "borda": {"largura": 1, "cor": [255, 255, 255]}}


def painel(id, ancora, x, y, w, h, filhos, se=None):
    d = {"id": id, "tipo": "painel", "ancora": ancora, "x": x, "y": y, "w": w, "h": h, "estilo": vidro, "filhos": filhos}
    if se:
        d["se"] = se
    return d


def txt(t, x, y, tam=14, cor=None, **k):
    d = {"tipo": "texto", "texto": t, "x": x, "y": y, "tamanho": tam, "fonte": tr}
    if cor:
        d["cor"] = cor
    d.update(k)
    return d


def cond(v, op, val):
    return [{"variavel": v, "op": op, "valor": val}]


interface = [
    painel("hud_vida", "base_esq", 10, -10, 190, 46, [
        txt("Vida {vida}/5", 12, 4, 13),
        {"tipo": "barra", "valor": "vida", "max": 5, "ancora": "base", "y": -9, "w": 166, "h": 10,
         "estilo": {"cor": [20, 20, 20], "raio": 5},
         "preenchimento": {"cor": [255, 110, 110], "cor2": [210, 40, 70], "gradiente": "vertical"}}],
           cond("dialogo_aberto", "==", False)),
    painel("hud_pocao", "base_esq", 210, -10, 120, 46, [txt("Poção [Q]", 12, 4, 13),
                                                     txt("{item_pocao}", 12, 22, 15, [255, 214, 64])],
           cond("dialogo_aberto", "==", False)),
    painel("hud_arma", "base_esq", 340, -10, 150, 46, [txt("{arma_nome} [J]", 12, 4, 13),
                                                      txt("{arma_municao}/{arma_max}", 12, 22, 15, [255, 214, 64]),
                                                      txt("recarregando...", 62, 24, 12, [255, 160, 120], se=cond("arma_recarregando", "==", True))],
           cond("dialogo_aberto", "==", False) + cond("arma_infinita", "==", False)),
    painel("hud_arma_corpo", "base_esq", 340, -10, 150, 46, [txt("{arma_nome} [J]", 12, 4, 13),
                                                           txt("Tab troca de arma", 12, 24, 12, [200, 200, 200])],
           cond("dialogo_aberto", "==", False) + cond("arma_infinita", "==", True)),
    {"id": "stick", "tipo": "joystick", "ancora": "base_esq", "x": 30, "y": -66, "w": 170, "h": 170, "some_com_teclado": True},
    {"id": "stick_mira", "tipo": "joystick", "ancora": "base_dir", "x": -16, "y": -126, "w": 130, "h": 130, "some_com_teclado": True,
     "vars": {"x": "mira_x", "y": "mira_y", "ativo": "mirando"}, "cor_botao": [255, 200, 120]},
    {"id": "bt_atacar", "tipo": "botao", "forma": "circulo", "ancora": "base_dir", "x": -24, "y": -24, "w": 84, "h": 84,
     "texto": "ATACAR", "fonte": tr, "tamanho": 15, "entrada": "atacar", "some_com_teclado": True, "estilo": vidro},
    {"id": "bt_trocar", "tipo": "botao", "forma": "circulo", "ancora": "base_dir", "x": -118, "y": -30, "w": 56, "h": 56,
     "texto": "TROCA", "fonte": tr, "tamanho": 12, "entrada": "trocar_arma", "some_com_teclado": True, "estilo": vidro},
    painel("obj0", "topo_esq", 10, 52, 520, 34, [txt("Objetivo: fale com o Ancião (o velho de barba, perto de você)", 0, 0, 14, [255, 240, 170], ancora="centro")],
           cond("quest_cristais", "==", 0) + cond("fim", "==", 0) + cond("dialogo_aberto", "==", False)),
    painel("obj1", "topo_esq", 10, 52, 520, 34, [txt("Objetivo: pegue os cristais azuis  {item_cristal}/5", 0, 0, 14, [255, 240, 170], ancora="centro")],
           cond("quest_cristais", "==", 1) + cond("fim", "==", 0) + cond("dialogo_aberto", "==", False)),
    painel("obj2", "topo_esq", 10, 52, 520, 34, [txt("Objetivo: leve os cristais ao altar, no centro das ruínas!", 0, 0, 14, [255, 240, 170], ancora="centro")],
           cond("altar_ativo", "==", 1) + cond("fim", "==", 0) + cond("dialogo_aberto", "==", False)),
    painel("dica", "topo_esq", 10, 90, 520, 30, [txt("WASD andar  -  E falar  -  J atacar  -  Tab trocar arma  -  Q poção", 0, 0, 13, ancora="centro")],
           cond("dica", "==", 1) + cond("dialogo_aberto", "==", False)),
    painel("aviso", "centro", 0, -60, 260, 34, [txt("Moedas insuficientes!", 0, 0, 14, ancora="centro")],
           cond("aviso", "==", 1)),
    painel("fim_ok", "centro", 0, 0, 380, 170, [
        txt("VITORIA!", 0, 18, 26, [255, 240, 170], ancora="topo"),
        txt("Pontos: {pontuacao}", 0, 64, 18, ancora="topo"),
        txt("Melhor: {melhor}", 0, 92, 16, ancora="topo"),
        txt("Aperte R para jogar de novo", 0, 128, 13, ancora="topo")], cond("fim", "==", 1)),
    painel("fim_ruim", "centro", 0, 0, 380, 120, [
        txt("OS LOBOS VENCERAM", 0, 22, 22, [255, 110, 110], ancora="topo"),
        txt("Aperte R para tentar de novo", 0, 70, 14, ancora="topo")], cond("fim", "==", 2)),
]

particulas = {
    "brilho": {"forma": "estrela", "cor": [255, 240, 170], "cor_fim": [255, 150, 40], "tamanho": [5, 10],
               "tamanho_fim": 0, "vida": [0.3, 0.7], "velocidade": [40, 160], "angulo": [0, 360], "quantidade": 12,
               "opacidade_fim": 0, "rotacao": [0, 360], "giro": [-240, 240]},
    "sangue": {"forma": "circulo", "cor": [200, 30, 40], "cor_fim": [90, 10, 20], "tamanho": [3, 6],
               "tamanho_fim": 1, "vida": [0.3, 0.6], "velocidade": [50, 150], "angulo": [0, 360],
               "gravidade": 300, "quantidade": 9, "opacidade_fim": 0},
    "poeira": {"cor": [255, 255, 255], "tamanho": [2, 4], "tamanho_fim": 0, "vida": [0.2, 0.4],
               "velocidade": [20, 70], "angulo": [0, 360], "quantidade": 8, "opacidade_fim": 0},
}


# Inimigo que apanha: fica vermelho por um instante e esguicha. (O dano do jogador está na regra de colisão.)
def dano_visual(etiqueta):
    # `interpolar` é o motor universal de propriedades: aqui o inimigo "estufa" e volta ao tamanho com um quique.
    fazer = [{"tingir": {"alvo": "a", "cor": [255, 60, 60], "duracao": 0.3}},
             {"interpolar": {"alvo": "a", "prop": "Sprite.escala", "de": 1.3, "para": 1, "duracao": 0.35, "curva": "quica"}},
             {"particulas": {"emissor": "sangue", "em": "a"}}]
    return {"quando": {"evento": "componente", "nome": "vida.machucou", "a": {"etiqueta": etiqueta}}, "fazer": fazer}


def reg(quando, fazer, se=None):
    r = {"quando": quando, "fazer": fazer}
    if se:
        r["se"] = se
    return r


def toca(b):
    return {"evento": "gatilho", "a": {"etiqueta": "jogador"}, "b": {"etiqueta": b}}


def dlg(nome):
    return {"dialogo": {"nome": nome}}


regras = [
    dano_visual("lobo"), dano_visual("guarda"),
    reg(toca("cristal"), [{"dar_item": {"item": "cristal"}}, {"emitir": {"nome": "cristal"}}, {"particulas": {"emissor": "brilho", "em": "b"}},
                          {"efeito": {"tipo": "flash", "cor": [120, 255, 240], "alfa": 0.3, "duracao": 0.25}}, {"destruir": {"alvo": "b"}}]),
    reg(toca("cogumelo"), [{"dar_item": {"item": "cogumelo"}}, {"emitir": {"nome": "moeda"}}, {"particulas": {"emissor": "brilho", "em": "b"}}, {"destruir": {"alvo": "b"}}]),
    reg({"evento": "componente", "nome": "dialogo.aceitou_coelhos"}, [{"quest": {"iniciar": "coelhos"}}]),
    reg({"evento": "componente", "nome": "dialogo.aceitou_cogumelos"}, [{"quest": {"iniciar": "cogumelos"}}]),
    reg({"evento": "componente", "nome": "dialogo.aceitou_tesouro"}, [{"quest": {"iniciar": "tesouro"}}]),
    reg({"evento": "componente", "nome": "dialogo.aceitou_lobos"}, [{"quest": {"iniciar": "lobos"}}]),
    reg({"evento": "componente", "nome": "vida.morreu", "a": {"etiqueta": "lobo"}},
        [{"somar": {"variavel": "lobos_abatidos", "valor": 1}}, {"emitir": {"nome": "morte"}}, {"particulas": {"emissor": "poeira", "em": "a"}},
         {"destruir": {"alvo": "a"}}]),
    reg({"evento": "componente", "nome": "vida.morreu", "a": {"etiqueta": "guarda"}},
        [{"somar": {"variavel": "guardas_abatidos", "valor": 1}}, {"emitir": {"nome": "morte"}}, {"particulas": {"emissor": "poeira", "em": "a"}},
         {"dar_item": {"item": "moeda", "quantidade": 3}}, {"destruir": {"alvo": "a"}}]),
    reg({"evento": "componente", "nome": "quest.lobos.completa"},
        [{"dar_item": {"item": "moeda", "quantidade": 10}}, {"emitir": {"nome": "moeda"}},
         {"efeito": {"tipo": "flash", "cor": [255, 214, 64], "alfa": 0.25, "duracao": 0.2}}]),
    reg({"evento": "componente", "nome": "dialogo.bau"},
        [{"definir": {"variavel": "bau_aberto", "valor": 1}}, {"animar": {"alvo": "bau", "nome": "aberto"}}, {"emitir": {"nome": "cristal"}},
         {"efeito": {"tipo": "flash", "cor": [255, 226, 120], "alfa": 0.35, "duracao": 0.3}}]),
    reg({"evento": "componente", "nome": "quest.coelhos.completa"},
        [{"dar_item": {"item": "moeda", "quantidade": 8}}, {"emitir": {"nome": "moeda"}},
         {"efeito": {"tipo": "flash", "cor": [255, 214, 64], "alfa": 0.25, "duracao": 0.2}}]),
    reg({"evento": "componente", "nome": "quest.cogumelos.completa"},
        [{"dar_item": {"item": "pocao"}}, {"emitir": {"nome": "moeda"}},
         {"efeito": {"tipo": "flash", "cor": [140, 255, 160], "alfa": 0.25, "duracao": 0.2}}]),
    reg({"evento": "componente", "nome": "quest.tesouro.completa"},
        [{"dar_item": {"item": "moeda", "quantidade": 15}}, {"emitir": {"nome": "vitoria"}},
         {"efeito": {"tipo": "flash", "cor": [255, 226, 120], "alfa": 0.3, "duracao": 0.3}}]),
    reg(toca("coelho"), [{"dar_item": {"item": "coelho"}}, {"dar_item": {"item": "moeda"}}, {"emitir": {"nome": "moeda"}}, {"particulas": {"emissor": "poeira", "em": "b"}}, {"destruir": {"alvo": "b"}}]),
    reg({"evento": "colisao", "a": {"etiqueta": "jogador"}, "b": {"etiqueta": "inimigo"}},
        [{"somar": {"variavel": "vida", "valor": -1}}, {"emitir": {"nome": "dano"}}, {"definir": {"variavel": "imune", "valor": 1}},
         {"efeito": {"tipo": "tremer", "forca": 6, "duracao": 0.25}},
         {"efeito": {"tipo": "vinheta", "cor": [210, 0, 0], "alfa": 0.9, "duracao": 0.7}},
         {"tingir": {"alvo": "a", "cor": [255, 60, 60], "duracao": 0.3}},
         {"piscar": {"alvo": "a", "duracao": 1.2, "intervalo": 0.07}},
         {"particulas": {"emissor": "sangue", "em": "a"}}],
        cond("imune", "==", 0) + cond("fim", "==", 0)),
    reg({"evento": "componente", "nome": "dialogo.aceitou"}, [{"quest": {"iniciar": "cristais"}}, {"quest": {"iniciar": "ruinas"}}]),
    reg({"evento": "componente", "nome": "dialogo.comprar"},
        [{"tirar_item": {"item": "moeda", "quantidade": 3}}, {"dar_item": {"item": "pocao"}}, {"emitir": {"nome": "moeda"}},
         {"efeito": {"tipo": "flash", "cor": [255, 214, 64], "alfa": 0.25, "duracao": 0.2}}], cond("item_moeda", ">=", 3)),
    reg({"evento": "componente", "nome": "dialogo.comprar"}, [{"definir": {"variavel": "aviso", "valor": 1}}],
        cond("item_moeda", "<", 3)),
    reg(toca("ruina"), [{"definir": {"variavel": "ruina", "valor": 1}}]),
    reg({"evento": "componente", "nome": "quest.cristais.completa"},
        [{"definir": {"variavel": "altar_ativo", "valor": 1}},
         {"efeito": {"tipo": "flash", "cor": [255, 240, 170], "alfa": 0.4, "duracao": 0.4}}]),
    reg(toca("altar"), [{"definir": {"variavel": "fim", "valor": 1}}, {"emitir": {"nome": "vitoria"}}, {"particulas": {"emissor": "brilho", "em": "b"}},
                        {"efeito": {"tipo": "flash", "cor": [255, 255, 255], "alfa": 0.7, "duracao": 0.6}}],
        cond("altar_ativo", "==", 1) + cond("fim", "==", 0)),
]

falas = {
    "anciao": [
        {"quem": "Ancião", "retrato": "retratos/anciao.png", "som": "chamado", "texto": "Viajante... as Ruínas do Eco acordaram. Lobos rondam o vale."},
        {"quem": "Ancião", "retrato": "retratos/anciao.png", "texto": "Cinco cristais do eco estão espalhados pelo mapa. Traga todos e leve ao altar."},
        {"quem": "Ancião", "retrato": "retratos/anciao.png", "texto": "Você me ajuda?", "escolhas": [
            {"texto": "Claro, eu ajudo", "ir": "sim", "emitir": "aceitou"}, {"texto": "Agora não", "ir": "fim"}]},
        {"id": "sim", "quem": "Ancião", "retrato": "retratos/anciao.png", "texto": "Obrigado! Fuja dos lobos e cuidado com os guardas laranja.", "ir": "fim"}],
    "anciao_dica": [{"quem": "Ancião", "retrato": "retratos/anciao.png", "texto": "Procure os cristais brilhantes. O altar fica no centro das ruínas."}],
    "anciao_ok": [{"quem": "Ancião", "retrato": "retratos/anciao.png", "texto": "Você tem todos os cristais! Corra para o altar, no meio das ruínas."}],
    "mercador": [
        {"quem": "Mercador", "retrato": "retratos/mercador.png", "som": "chamado", "texto": "Poção de cura por 3 moedas. Use com a tecla Q.", "escolhas": [
            {"texto": "Comprar poção (3 moedas)", "ir": "fim", "emitir": "comprar"},
            {"texto": "Sabe de algum tesouro?", "ir": "tesouro", "emitir": "aceitou_tesouro"},
            {"texto": "Pago por lobos mortos?", "ir": "lobos", "emitir": "aceitou_lobos"},
            {"texto": "Sair", "ir": "fim"}]},
        {"id": "lobos", "quem": "Mercador", "retrato": "retratos/mercador.png",
         "texto": "Mate 3 lobos e eu pago 10 moedas! A espada é boa de perto; a pistola e a espingarda (tecla Tab) acertam de longe.", "ir": "fim"},
        {"id": "tesouro", "quem": "Mercador", "retrato": "retratos/mercador.png",
         "texto": f"Ouvi falar de um baú esquecido a {DIR_BAU} daqui, perto de umas lápides. Boa sorte!", "ir": "fim"}],
    "fazendeira": [
        {"quem": "Fazendeira", "retrato": "retratos/fazendeira.png", "som": "chamado", "texto": "Esses coelhos estão comendo toda a minha horta!"},
        {"quem": "Fazendeira", "retrato": "retratos/fazendeira.png", "texto": "Pegue 3 coelhos para mim e eu pago 8 moedas. Eles fogem, então chegue de surpresa.", "escolhas": [
            {"texto": "Pode deixar", "ir": "sim", "emitir": "aceitou_coelhos"}, {"texto": "Agora não", "ir": "fim"}]},
        {"id": "sim", "quem": "Fazendeira", "retrato": "retratos/fazendeira.png", "texto": "Obrigada! Eles andam pelo campo todo.", "ir": "fim"}],
    "fazendeira_dica": [{"quem": "Fazendeira", "retrato": "retratos/fazendeira.png", "texto": "Já pegou os 3 coelhos? Corra para o lado deles, eles têm medo."}],
    "fazendeira_ok": [{"quem": "Fazendeira", "retrato": "retratos/fazendeira.png", "texto": "A horta está salva! Obrigada, viajante."}],
    "herbalista": [
        {"quem": "Herbalista", "retrato": "retratos/herbalista.png", "som": "chamado", "texto": "Preciso de cogumelos vermelhos para as minhas poções."},
        {"quem": "Herbalista", "retrato": "retratos/herbalista.png", "texto": "Traga 4 cogumelos e eu te dou uma poção. Eles nascem perto das árvores.", "escolhas": [
            {"texto": "Eu trago", "ir": "sim", "emitir": "aceitou_cogumelos"}, {"texto": "Agora não", "ir": "fim"}]},
        {"id": "sim", "quem": "Herbalista", "retrato": "retratos/herbalista.png", "texto": "Procure os vermelhos com pintinhas brancas. Cuidado com os lobos!", "ir": "fim"}],
    "herbalista_dica": [{"quem": "Herbalista", "retrato": "retratos/herbalista.png", "texto": "Faltam cogumelos. Olhe junto às árvores, na beira da mata."}],
    "herbalista_ok": [{"quem": "Herbalista", "retrato": "retratos/herbalista.png", "texto": "Perfeito! Esta poção é por minha conta."}],
    "placa_inicio": [{"quem": "Placa", "texto": "RUÍNAS DO ECO. Siga a trilha de areia para o leste. Cuidado com os lobos."}],
    "placa_bau": [{"quem": "Placa", "texto": "Aqui descansam os que procuraram demais. Cuidado com o baú."}],
    "bau_trancado": [{"quem": "Baú", "texto": "Um baú antigo, trancado por um feitiço. Talvez o Mercador saiba a história dele."}],
    "bau_abrir": [{"quem": "Baú", "texto": "O feitiço se desfaz... Dentro do baú há 15 moedas de ouro!", "emitir": "bau"}],
    "bau_vazio": [{"quem": "Baú", "texto": "Vazio. Você já levou tudo."}],
}

principal = {
    "formato": 1,
    "estado": {
        "tipo": "rpg", "vars": V, "tela": {"modo": "expandir"},
        "camera": {"x": 400, "y": 400, "zoom": 1, "seguir": "jogador", "suavizar": 6, "modo": "restrito",
                   "limites": {"x0": 0, "y0": 0, "x1": C * T, "y1": L * T}},
        "acoes": {"curar": {"teclas": ["Q"], "gamepad": ["y"]},
                  "atacar": {"teclas": ["J", "Z"], "gamepad": ["x"]},
                  "trocar_arma": {"teclas": ["Tab", "K"], "gamepad": ["b"]}},
        "armas": {
            "espada": {"nome": "Espada", "tipo": "corpo", "dano": 1, "knockback": 320, "cadencia": 0.38, "alcance": 34, "arco": 150,
                       "som_disparo": "golpe", "som_acerto": "acerto", "feedback": {"tremer": 2, "hit_stop": 0.04}},
            "pistola": {"nome": "Pistola", "tipo": "distancia", "dano": 1, "knockback": 180, "cadencia": 0.28, "municao": 8, "recarga": 1.1,
                        "projetil": {"velocidade": 420, "alcance": 300, "tamanho": 6, "cor": [255, 236, 130], "modelo": "bala_modelo"},
                        "som_disparo": "tiro", "som_acerto": "acerto", "som_vazio": "vazio", "feedback": {"tremer": 1}},
            "espingarda": {"nome": "Espingarda", "tipo": "distancia", "dano": 1, "knockback": 260, "cadencia": 0.85, "municao": 4, "recarga": 1.8,
                           "projetil": {"quantidade": 5, "espalhamento": 34, "velocidade": 360, "alcance": 170, "tamanho": 5, "cor": [255, 190, 90]},
                           "som_disparo": "tiro_forte", "som_acerto": "acerto", "som_vazio": "vazio", "feedback": {"tremer": 4, "hit_stop": 0.03}}},
        "itens": {"moeda": {"nome": "Moedas", "max": 99}, "cristal": {"nome": "Cristais", "max": 5},
                  "pocao": {"nome": "Pocao", "max": 3},
                  "coelho": {"nome": "Coelhos", "max": 9}, "cogumelo": {"nome": "Cogumelos", "max": 9}},
        "quests": {
            "cristais": {"nome": "Cristais do Eco", "objetivos": [{"texto": "Cristais", "item": "cristal", "alvo": 5}]},
            "ruinas": {"nome": "Achar as ruinas", "objetivos": [{"texto": "Ruinas", "variavel": "ruina", "alvo": 1}]},
            "coelhos": {"nome": "Coelhos da horta", "objetivos": [{"texto": "Coelhos", "item": "coelho", "alvo": 3}]},
            "cogumelos": {"nome": "Ervas da Herbalista", "objetivos": [{"texto": "Cogumelos", "item": "cogumelo", "alvo": 4}]},
            "lobos": {"nome": "Cacada aos lobos", "objetivos": [{"texto": "Lobos abatidos", "variavel": "lobos_abatidos", "alvo": 3}]},
            "tesouro": {"nome": "O bau esquecido", "objetivos": [{"texto": "Abrir o bau", "variavel": "bau_aberto", "alvo": 1}]}},
        "dialogos": {"fonte": tr, "congela": False, "som_letra": "voz", "falas": falas},
        "dados": {"placar": []}, "persistir_dados": ["placar"],
        "sons": {n: f"sons/{n}.wav" for n in ("voz", "moeda", "cristal", "dano", "chamado", "vitoria", "golpe", "acerto", "tiro", "tiro_forte", "vazio", "morte")},
        "filtros": [{"tipo": "vinheta", "forca": 0.35}, {"tipo": "noite", "forca": "noite"},
                    {"tipo": "tom", "cor": [255, 30, 30], "alfa": "dano_tom"}],
        "particulas": particulas, "interface": interface, "regras": regras},
    "entidades": ents,
}
os.makedirs("assets/scripts", exist_ok=True)
json.dump(principal, open("cena.json", "w"), ensure_ascii=False, indent=1)

jogador_rhai = f"""// Regras de vida do jogador: invencibilidade curta, cura, relógio, dicas e pontuação final.
fn a_cada_passo(e, dt) {{
    // movimento: o script manda na velocidade do jogador (escritas do script valem por cima do movimento nativo)
    let ix = e.input_x; let iy = e.input_y;
    let n = math.sqrt(ix * ix + iy * iy);
    if n > 1.0 {{ ix = ix / n; iy = iy / n; }}
    e.vx = ix * 150.0; e.vy = iy * 150.0;

    // ciclo de dia e noite (filtro "noite") e vermelho de dor (filtro "tom"), conduzidos por variáveis
    let ciclo = math.sin(e.get("tempo").to_float() * 0.03) * 1.3;
    e.set("noite", math.clamp(ciclo, 0.0, 0.85));
    if e.get("imune").to_float() == 1.0 {{ e.set("dano_tom", 0.4 * (1.0 - e.get("imune_t").to_float() / 1.2)); }} else {{ e.set("dano_tom", 0.0); }}

    // enquanto conversa, o jogador fica parado (o mundo continua)
    if e.get("dialogo_aberto") {{ e.vx = 0.0; e.vy = 0.0; }}

    let fim = e.get("fim").to_float();
    if fim == 0.0 {{ e.add("tempo", dt); }}

    if e.get("imune").to_float() == 1.0 {{
        e.add("imune_t", dt);
        if e.get("imune_t").to_float() > 1.2 {{ e.set("imune", 0); e.set("imune_t", 0); }}
    }}
    if e.get("dica").to_float() == 1.0 {{
        e.add("dica_t", dt);
        if e.get("dica_t").to_float() > 9.0 {{ e.set("dica", 0); }}
    }}
    if e.get("aviso").to_float() == 1.0 {{
        e.add("aviso_t", dt);
        if e.get("aviso_t").to_float() > 2.5 {{ e.set("aviso", 0); e.set("aviso_t", 0); }}
    }}

    // poção: uma cura por aperto (Q)
    if e.get("botao_curar") {{
        if e.get("curar_prev").to_float() == 0.0 {{
            e.set("curar_prev", 1);
            if e.get("item_pocao").to_float() > 0.0 && e.get("vida").to_float() < 5.0 && fim == 0.0 {{
                e.add("item_pocao", -1);
                e.add("vida", 1);
            }}
        }}
    }} else {{
        e.set("curar_prev", 0);
    }}

    if e.get("vida").to_float() <= 0.0 && fim == 0.0 {{ e.set("fim", 2); }}

    // vitória: calcula a pontuação uma única vez e guarda no placar (lista persistente)
    if fim == 1.0 && e.get("registrado").to_float() == 0.0 {{
        let bonus = 300.0 - e.get("tempo").to_float();
        if bonus < 0.0 {{ bonus = 0.0; }}
        let extras = 0.0;  // 150 pontos por missão extra concluída
        if e.get("quest_coelhos").to_float() == 2.0 {{ extras += 150.0; }}
        if e.get("quest_cogumelos").to_float() == 2.0 {{ extras += 150.0; }}
        if e.get("quest_tesouro").to_float() == 2.0 {{ extras += 150.0; }}
        if e.get("quest_lobos").to_float() == 2.0 {{ extras += 150.0; }}
        extras += e.get("guardas_abatidos").to_float() * 50.0;
        let pontos = (e.get("item_cristal").to_float() * 100.0 + e.get("item_moeda").to_float() * 10.0
                      + e.get("vida").to_float() * 50.0 + bonus * 2.0 + extras).to_int();
        e.set("pontuacao", pontos);
        e.set("registrado", 1);
        e.dados_empurrar("placar", pontos);
    }}

    // melhor pontuação: maior valor da lista
    let melhor = 0;
    for p in dados.placar {{ if p > melhor {{ melhor = p; }} }}
    e.set("melhor", melhor);
}}
"""
open("assets/scripts/jogador.rhai", "w").write(jogador_rhai)

open("assets/scripts/brilho.rhai", "w").write("""// Cristal que flutua: o ruído suave (math.noise) desloca o cristal em volta do ponto original.
fn ao_iniciar(e) { e.save("bx", e.x); e.save("by", e.y); }
fn a_cada_passo(e, dt) {
    let t = e.time * 0.7;
    e.x = e.load("bx") + (math.noise(t, e.id * 3.7) - 0.5) * 14.0;
    e.y = e.load("by") + (math.noise(t + 40.0, e.id * 3.7) - 0.5) * 14.0;
}
""")
print(f"semente {SEMENTE}: {len(ents)} objetos, {guardas} guardas")
