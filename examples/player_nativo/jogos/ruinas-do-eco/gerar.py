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
alcance = {(SC, SL)}
fila = collections.deque([(SC, SL)])
while fila:
    c, l = fila.popleft()
    for a, b in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        p = (c + a, l + b)
        if p not in alcance and livre(*p):
            alcance.add(p)
            fila.append(p)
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
        cands.pop(i)
        return c, l
    raise SystemExit("sem espaço no mapa; tente outra semente")


def px(c, l):
    return c * T + T // 2, l * T + T // 2


# ---------- entidades ----------
SPRITES = {"jogador": "jogador", "anciao": "anciao", "mercador": "mercador", "guarda": "guarda",
           "lobo": "lobo", "coelho": "coelho", "cristal": "cristal", "moeda": "moeda", "altar": "altar"}
ents, nid = [], [0]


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
]
nova_t = {"id": 1, "nome": "chao", "Transform": {"x": 0, "y": 0},
          "Tiles": {"tamanho": T, "colunas": C, "linhas": L, "dados": [k for r in mapa for k in r], "tileset": {"arquivo": "sprites/tiles.png", "w": 16, "h": 16}, "paleta": paleta}}
ents.append(nova_t)
nid[0] = 1

jog = nova("jogador", SC, SL, [85, 221, 255], 20, 20, ["jogador"],
           {"w": 20, "h": 20, "massa": 1}, {"Velocity": {"vx": 0, "vy": 0},
                                           "Script": {"arquivo": "scripts/jogador.rhai"}})
anc_c, anc_l = SC + 3, SL - 2
mer_c, mer_l = SC + 3, SL + 2
nova("anciao", anc_c, anc_l, [255, 200, 80], 20, 24, ["anciao"], {"w": 56, "h": 56, "massa": 0, "sensor": True})
nova("mercador", mer_c, mer_l, [190, 120, 255], 20, 24, ["mercador"], {"w": 56, "h": 56, "massa": 0, "sensor": True})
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
for i in range(14):
    c, l = pega(5, usados, 3)
    usados.append((c, l))
    nova(f"moeda{i + 1}", c, l, [255, 214, 64], 12, 12, ["moeda"], {"w": 16, "h": 16, "massa": 0, "sensor": True})
for i in range(8):
    c, l = pega(8)
    nova(f"coelho{i + 1}", c, l, [255, 225, 235], 12, 12, ["coelho"], {"w": 16, "h": 16, "massa": 0, "sensor": True},
         {"Velocity": {"vx": 0, "vy": 0}, "IA": {"modo": "fugir", "velocidade": 55, "ver": 110}})
for i in range(6):
    c, l = pega(16)
    nova(f"lobo{i + 1}", c, l, [230, 70, 70], 20, 16, ["inimigo", "lobo"], {"w": 20, "h": 16, "massa": 1},
         {"Velocity": {"vx": 0, "vy": 0},
          "IA": {"modo": "perseguir", "velocidade": 78, "ver": 200, "mapa": "chao", "raio": 10}})
guardas = 0
for c, l in list(cands):
    if guardas == 4:
        break
    if math.hypot(c - SC, l - SL) < 12 or (RX0 - 3 <= c <= RX1 + 3 and RY0 - 3 <= l <= RY1 + 3):
        continue
    for tam in (6, 5, 4):
        if all(folga(c + k, l) for k in range(tam)):
            p0, p1 = px(c, l), px(c + tam - 1, l)
            nova(f"guarda{guardas + 1}", c, l, [255, 150, 50], 22, 22, ["inimigo", "guarda"], {"w": 22, "h": 22, "massa": 1},
                 {"Velocity": {"vx": 0, "vy": 0},
                  "IA": {"modo": "patrulhar", "velocidade": 62, "esperar": 0.6, "pontos": [list(p0), list(p1)],
                         "ver": 130, "mapa": "chao", "raio": 10}})
            for k in range(-1, tam + 1):
                if (c + k, l) in cands:
                    cands.remove((c + k, l))
            guardas += 1
            break

# ---------- estado ----------
tr = "fontes/LiberationSans-Bold.ttf"
V = {"vida": 5, "imune": 0, "imune_t": 0, "tempo": 0, "fim": 0, "registrado": 0, "pontuacao": 0, "melhor": 0,
     "ruina": 0, "altar_ativo": 0, "dica": 1, "dica_t": 0, "aviso": 0, "aviso_t": 0, "anc_cd": 0, "mer_cd": 0,
     "curar_prev": 0, "botao_curar": False, "botao_falar": False, "perto": 0}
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
    painel("obj0", "topo", 0, 10, 560, 34, [txt("Objetivo: fale com o Ancião (o velho de barba, perto de você)", 0, 0, 14, [255, 240, 170], ancora="centro")],
           cond("quest_cristais", "==", 0) + cond("fim", "==", 0) + cond("dialogo_aberto", "==", False)),
    painel("obj1", "topo", 0, 10, 560, 34, [txt("Objetivo: pegue os cristais azuis  {item_cristal}/5", 0, 0, 14, [255, 240, 170], ancora="centro")],
           cond("quest_cristais", "==", 1) + cond("fim", "==", 0) + cond("dialogo_aberto", "==", False)),
    painel("obj2", "topo", 0, 10, 560, 34, [txt("Objetivo: leve os cristais ao altar, no centro das ruínas!", 0, 0, 14, [255, 240, 170], ancora="centro")],
           cond("altar_ativo", "==", 1) + cond("fim", "==", 0) + cond("dialogo_aberto", "==", False)),
    painel("dica", "topo", 0, 52, 430, 30, [txt("WASD/setas andar  -  E/Espaço falar  -  Q poção", 0, 0, 13, ancora="centro")],
           cond("dica", "==", 1) + cond("dialogo_aberto", "==", False)),
    painel("falar_dica", "base", 0, -70, 150, 34, [txt("[E] Falar", 0, 0, 15, [255, 240, 170], ancora="centro")],
           cond("perto", "==", 1) + cond("dialogo_aberto", "==", False)),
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
    "brilho": {"cor": [255, 240, 170], "cor_fim": [255, 150, 40], "tamanho": [3, 6], "tamanho_fim": 0,
               "vida": [0.3, 0.7], "velocidade": [40, 160], "angulo": [0, 360], "quantidade": 16, "opacidade_fim": 0},
    "poeira": {"cor": [255, 255, 255], "tamanho": [2, 4], "tamanho_fim": 0, "vida": [0.2, 0.4],
               "velocidade": [20, 70], "angulo": [0, 360], "quantidade": 8, "opacidade_fim": 0},
}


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
    reg(toca("moeda"), [{"dar_item": {"item": "moeda"}}, {"emitir": {"nome": "moeda"}}, {"particulas": {"emissor": "brilho", "em": "b"}}, {"destruir": {"alvo": "b"}}]),
    reg(toca("cristal"), [{"dar_item": {"item": "cristal"}}, {"emitir": {"nome": "cristal"}}, {"particulas": {"emissor": "brilho", "em": "b"}},
                          {"efeito": {"tipo": "flash", "cor": [120, 255, 240], "alfa": 0.3, "duracao": 0.25}}, {"destruir": {"alvo": "b"}}]),
    reg(toca("coelho"), [{"dar_item": {"item": "moeda"}}, {"emitir": {"nome": "moeda"}}, {"particulas": {"emissor": "poeira", "em": "b"}}, {"destruir": {"alvo": "b"}}]),
    reg({"evento": "colisao", "a": {"etiqueta": "jogador"}, "b": {"etiqueta": "inimigo"}},
        [{"somar": {"variavel": "vida", "valor": -1}}, {"emitir": {"nome": "dano"}}, {"definir": {"variavel": "imune", "valor": 1}},
         {"efeito": {"tipo": "tremer", "forca": 6, "duracao": 0.25}},
         {"efeito": {"tipo": "flash", "cor": [255, 40, 40], "alfa": 0.35, "duracao": 0.25}}],
        cond("imune", "==", 0) + cond("fim", "==", 0)),
    reg(toca("anciao"), [{"definir": {"variavel": "anc_cd", "valor": 1}}, dlg("anciao")],
        cond("botao_falar", "==", True) + cond("anc_cd", "==", 0) + cond("quest_cristais", "==", 0)),
    reg(toca("anciao"), [{"definir": {"variavel": "anc_cd", "valor": 1}}, dlg("anciao_dica")],
        cond("botao_falar", "==", True) + cond("anc_cd", "==", 0) + cond("quest_cristais", "==", 1)),
    reg(toca("anciao"), [{"definir": {"variavel": "anc_cd", "valor": 1}}, dlg("anciao_ok")],
        cond("botao_falar", "==", True) + cond("anc_cd", "==", 0) + cond("quest_cristais", "==", 2)),
    reg({"evento": "componente", "nome": "dialogo.aceitou"}, [{"quest": {"iniciar": "cristais"}}, {"quest": {"iniciar": "ruinas"}}]),
    reg(toca("mercador"), [{"definir": {"variavel": "mer_cd", "valor": 1}}, dlg("mercador")], cond("botao_falar", "==", True) + cond("mer_cd", "==", 0)),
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
            {"texto": "Comprar poção (3 moedas)", "ir": "fim", "emitir": "comprar"}, {"texto": "Sair", "ir": "fim"}]}],
}

principal = {
    "formato": 1,
    "estado": {
        "tipo": "rpg", "vars": V,
        "camera": {"x": 400, "y": 400, "zoom": 1, "seguir": "jogador", "suavizar": 6, "modo": "restrito",
                   "limites": {"x0": 0, "y0": 0, "x1": C * T, "y1": L * T}},
        "acoes": {"curar": {"teclas": ["Q"], "gamepad": ["y"]}, "falar": {"teclas": ["E", "Space"], "gamepad": ["a"]}},
        "itens": {"moeda": {"nome": "Moedas", "max": 99}, "cristal": {"nome": "Cristais", "max": 5},
                  "pocao": {"nome": "Pocao", "max": 3}},
        "quests": {
            "cristais": {"nome": "Cristais do Eco", "objetivos": [{"texto": "Cristais", "item": "cristal", "alvo": 5}]},
            "ruinas": {"nome": "Achar as ruinas", "objetivos": [{"texto": "Ruinas", "variavel": "ruina", "alvo": 1}]}},
        "dialogos": {"fonte": tr, "congela": False, "som_letra": "voz", "falas": falas},
        "dados": {"placar": []}, "persistir_dados": ["placar"],
        "sons": {n: f"sons/{n}.wav" for n in ("voz", "moeda", "cristal", "dano", "chamado", "vitoria")},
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

    // falar: só com a tecla (E/Espaço) e perto do NPC; o diálogo reabre quando a tecla é solta
    let da = math.dist(e.x, e.y, {px(anc_c, anc_l)[0]}.0, {px(anc_c, anc_l)[1]}.0);
    let dm = math.dist(e.x, e.y, {px(mer_c, mer_l)[0]}.0, {px(mer_c, mer_l)[1]}.0);
    let aberto = e.get("dialogo_aberto");
    if da < 70.0 || dm < 70.0 {{ if !aberto {{ e.set("perto", 1); }} else {{ e.set("perto", 0); }} }} else {{ e.set("perto", 0); }}
    if !e.get("botao_falar") && !aberto {{ e.set("anc_cd", 0); e.set("mer_cd", 0); }}
    if aberto {{ e.vx = 0.0; e.vy = 0.0; }}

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
        let pontos = (e.get("item_cristal").to_float() * 100.0 + e.get("item_moeda").to_float() * 10.0
                      + e.get("vida").to_float() * 50.0 + bonus * 2.0).to_int();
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
