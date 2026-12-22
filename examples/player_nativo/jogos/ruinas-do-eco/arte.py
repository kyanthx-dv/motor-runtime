#!/usr/bin/env python3
"""Gera a arte em pixel art de "Ruínas do Eco" (assets/sprites/*.png). Precisa do Pillow. Uso: python3 arte.py"""
import os, random
from PIL import Image

os.makedirs("assets/sprites", exist_ok=True)
rng = random.Random(3)


def jitter(c, n):
    d = rng.randint(-n, n)
    return tuple(max(0, min(255, v + d)) for v in c[:3]) + (255,)


def fundo(im, ox, oy, base, n=7, pontos=()):
    for y in range(16):
        for x in range(16):
            im.putpixel((ox + x, oy + y), jitter(base, n))
    for (x, y, c) in pontos:
        im.putpixel((ox + x, oy + y), c + (255,))


def tufos(im, ox, oy, claro, escuro, n=6):
    for _ in range(n):
        x, y = rng.randint(1, 14), rng.randint(2, 14)
        im.putpixel((ox + x, oy + y), claro + (255,))
        im.putpixel((ox + x, oy + y - 1), claro + (255,))
        im.putpixel((ox + x + 1, oy + y), escuro + (255,))


def disco(im, ox, oy, cx, cy, r, cor, borda):
    for y in range(16):
        for x in range(16):
            d = (x - cx) ** 2 + (y - cy) ** 2
            if d <= r * r:
                im.putpixel((ox + x, oy + y), (borda if d > (r - 1.3) ** 2 else cor) + (255,))


# ---------- tileset 8 x 2 de 16 px ----------
T = Image.new("RGBA", (128, 32))
G1, G2, G3 = (36, 76, 46), (54, 100, 58), (78, 128, 70)
for i, g in enumerate((G1, G2, G3)):
    fundo(T, i * 16, 0, g, 6)
    tufos(T, i * 16, 0, tuple(min(255, v + 28) for v in g), tuple(max(0, v - 18) for v in g), 5)
fundo(T, 48, 0, (206, 188, 128), 8)  # areia
for _ in range(10):
    T.putpixel((48 + rng.randint(0, 15), rng.randint(0, 15)), (170, 150, 98, 255))
for f in range(2):  # água, 2 quadros
    fundo(T, 64 + f * 16, 0, (38, 92, 156), 5)
    for k in range(4):
        y = (3 + k * 4 + f * 2) % 16
        x = (k * 5 + f * 3) % 12
        for dx in range(4):
            T.putpixel((64 + f * 16 + x + dx, y), (110, 170, 220, 255))
fundo(T, 96, 0, (92, 86, 102), 5)  # piso de pedra
for i in range(16):
    for p in (0, 8):
        T.putpixel((96 + i, p), (64, 60, 74, 255))
        T.putpixel((96 + p, i), (64, 60, 74, 255))
fundo(T, 112, 0, (66, 60, 80), 4)  # parede de tijolos
for y in (0, 5, 10, 15):
    for x in range(16):
        T.putpixel((112 + x, y), (36, 32, 46, 255))
for y0, off in ((0, 0), (5, 4), (10, 0)):
    for y in range(y0 + 1, y0 + 5):
        T.putpixel((112 + off, y), (36, 32, 46, 255))
        T.putpixel((112 + off + 8, y), (36, 32, 46, 255))
for x in range(16):
    T.putpixel((112 + x, 1), (96, 90, 112, 255))
# árvore (copa redonda sobre grama escura) e pedra
fundo(T, 0, 16, G1, 5)
disco(T, 0, 16, 8, 7, 7, (30, 104, 52), (14, 50, 30))
for (x, y) in ((5, 4), (6, 4), (6, 5), (10, 6), (7, 9)):
    T.putpixel((x, 16 + y), (70, 150, 80, 255))
for y in range(13, 16):
    T.putpixel((7, 16 + y), (84, 56, 34, 255)); T.putpixel((8, 16 + y), (84, 56, 34, 255))
fundo(T, 16, 16, G2, 6)
disco(T, 16, 16, 8, 9, 6, (130, 132, 142), (60, 62, 72))
for (x, y) in ((5, 7), (6, 7), (6, 8)):
    T.putpixel((16 + x, 16 + y), (178, 180, 190, 255))
T.save("assets/sprites/tiles.png")


# ---------- sprites 24 x 24 (pixel art desenhada por mapa de letras) ----------
def desenha(nome, linhas, pal, w=24, h=24):
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    for y, l in enumerate(linhas):
        for x, ch in enumerate(l):
            if ch in pal:
                im.putpixel((x, y), pal[ch] + (255,))
    im.save(f"assets/sprites/{nome}.png")


def pessoa(nome, capuz, corpo, pele, extra=None, barba=False):
    pal = {"o": (20, 18, 30), "c": capuz, "b": corpo, "p": pele, "w": (240, 240, 240), "e": (20, 20, 20),
           "s": tuple(max(0, v - 40) for v in corpo)}
    if extra:
        pal.update(extra)
    L = ["........................"] * 3 + [
        ".........oooooo.........",
        "........occccccco.......",
        ".......occccccccco......",
        ".......occppppppco......",
        ".......ocppeppeppco.....".replace("ppco", "pco")[:24],
        ".......ocppppppppco.....",
        ".......oc" + ("wwwwwwww" if barba else "pppppppp") + "co.....",
        "........o" + ("wwwwwwww" if barba else "oppppppo") + "o.....",
        ".......ooobbbbbbbooo....",
        "......obbbbbbbbbbbbbo...",
        "......obbbbbbbbbbbbbo...",
        "......obpbbbbbbbbbpbo...",
        "......obbbbssssbbbbbo...",
        "......obbbbbbbbbbbbbo...",
        ".......obbbbbbbbbbbo....",
        ".......obbbbbbbbbbbo....",
        ".......ossbbbbbbbsso....",
        "........oooooooooooo....",
        "........................",
        "........................",
        "........................"]
    desenha(nome, [l.ljust(24, ".")[:24] for l in L[:24]], pal)


pessoa("jogador", (40, 130, 190), (70, 190, 240), (240, 200, 160))
pessoa("anciao", (210, 170, 60), (240, 200, 90), (240, 200, 160), barba=True)
pessoa("mercador", (120, 60, 170), (170, 110, 230), (225, 180, 140))
pessoa("guarda", (150, 150, 160), (255, 150, 50), (240, 200, 160), {"c": (150, 150, 160)})

desenha("lobo", [
    "........................",
    "........................",
    "........................",
    "..o.o...................",
    ".ogogo..................",
    ".oggggooooooo...........",
    "ooggrgggggggggoo........",
    "ogggggggggggggggo.......",
    "oggggggggggggggggo......",
    ".oggggggggggggggggo.....",
    "..oggggggggggggggo......",
    "...oggoggggggoggo.......",
    "....oo.oo...oo.oo.......",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................"], {"o": (30, 20, 24), "g": (170, 80, 80), "r": (255, 230, 60)})

desenha("coelho", [
    "........................",
    "........................",
    "........................",
    "........................",
    "..........oo.oo.........",
    ".........owwowwo........",
    ".........owpowpo........",
    ".........owwwwwo........",
    "........owwwwwwwo.......",
    "........owewwwewo.......",
    ".......owwwwwwwwwo......",
    ".......owwwwwwwwwo......",
    "........owwwwwwwo.......",
    ".........oooooooo.......",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................"], {"o": (90, 70, 80), "w": (255, 245, 248), "p": (255, 170, 190), "e": (30, 20, 30)})

desenha("cristal", [
    "........................",
    "........................",
    "............oo..........",
    "...........owwo.........",
    "..........owwcco........",
    ".........owwccccco......",
    "........owwcccccbbo.....",
    ".......owcccccccbbbo....",
    ".......occcccccccbbo....",
    "........occcccccbbo.....",
    ".........occcccbbo......",
    "..........occcbbo.......",
    "...........occbo........",
    "............oo..........",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................"], {"o": (10, 70, 90), "w": (240, 255, 255), "c": (110, 240, 230), "b": (40, 170, 200)})

desenha("moeda", [
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "..........oooo..........",
    ".........ogggyo.........",
    "........ogyyyggo........",
    "........ogygggdo........",
    "........ogygggdo........",
    "........ogggggdo........",
    ".........oggddo.........",
    "..........oooo..........",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................"], {"o": (110, 70, 10), "g": (255, 210, 60), "y": (255, 245, 170), "d": (210, 150, 20)})

altar = [".".ljust(24, ".")] * 24
altar = [
    "........................",
    "........................",
    "..........oooo..........",
    ".........owwwwo.........",
    "........owwyywwo........",
    "........owyyyywo........",
    "........owwyywwo........",
    ".........owwwwo.........",
    "..........oooo..........",
    "....oooooooooooooooo....",
    "...osssssssssssssssso...",
    "...osllllllllllllllso...",
    "....oossssssssssssoo....",
    ".....osssssssssssso.....",
    ".....osslllllllllso.....",
    ".....osssssssssssso.....",
    "....oossssssssssssoo....",
    "...osllllllllllllllso...",
    "...osssssssssssssssso...",
    "...oooooooooooooooooo...",
    "........................",
    "........................",
    "........................",
    "........................"]
desenha("altar", altar, {"o": (40, 36, 52), "s": (120, 114, 134), "l": (170, 164, 184), "w": (255, 255, 230), "y": (255, 220, 120)})

# ---------- retratos (recorte do rosto, ampliado 8x sem suavizar) ----------
os.makedirs("assets/retratos", exist_ok=True)
for nome in ("anciao", "mercador"):
    im = Image.open(f"assets/sprites/{nome}.png").crop((6, 2, 18, 14))
    fundo_r = Image.new("RGBA", im.size, (24, 22, 36, 255))
    fundo_r.alpha_composite(im)
    fundo_r.resize((96, 96), Image.NEAREST).save(f"assets/retratos/{nome}.png")

# ---------- sons sintetizados (ondas simples, 22,05 kHz, 16 bits) ----------
import wave, struct, math
os.makedirs("assets/sons", exist_ok=True)


def tom(nome, notas, vol=0.3, forma="quadrada", ruido=False):
    taxa, dados = 22050, []
    for hz, dur in notas:
        n = int(taxa * dur)
        for i in range(n):
            env = min(1.0, i / 80) * (1 - i / n)
            if ruido:
                v = rng.uniform(-1, 1)
            elif forma == "quadrada":
                v = 1.0 if math.sin(2 * math.pi * hz * i / taxa) >= 0 else -1.0
            else:
                v = math.sin(2 * math.pi * hz * i / taxa)
            dados.append(int(32767 * vol * env * v))
    with wave.open(f"assets/sons/{nome}.wav", "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(taxa)
        w.writeframes(b"".join(struct.pack("<h", d) for d in dados))


tom("voz", [(520, 0.035)], 0.12)
tom("moeda", [(880, 0.06), (1320, 0.1)], 0.25)
tom("cristal", [(660, 0.07), (880, 0.07), (1320, 0.16)], 0.25, "seno")
tom("dano", [(150, 0.18)], 0.35, ruido=True)
tom("chamado", [(440, 0.08), (660, 0.12)], 0.25, "seno")
tom("vitoria", [(523, 0.12), (659, 0.12), (784, 0.12), (1047, 0.3)], 0.3, "seno")
tom("golpe", [(300, 0.04), (180, 0.07)], 0.25, ruido=True)
tom("acerto", [(220, 0.05), (120, 0.08)], 0.3, "seno")
tom("tiro", [(900, 0.03), (500, 0.05), (260, 0.06)], 0.25)
tom("tiro_forte", [(300, 0.04), (160, 0.1), (90, 0.12)], 0.35, ruido=True)
tom("vazio", [(200, 0.03), (160, 0.03)], 0.2)
tom("morte", [(330, 0.06), (220, 0.08), (140, 0.16)], 0.3, "seno")
print("arte ok")
