#!/usr/bin/env python3
"""Arte dos props e da decoração de "Ruínas do Eco" (assets/props/*.png), em pixel art, sem aliasing.
Cada imagem é desenhada pequena e mostrada com `escala: 2` (mesma densidade dos tiles). Precisa do Pillow.
Uso: python3 arte_props.py   (depois, python3 gerar.py)"""
import os, random
from PIL import Image, ImageDraw

os.makedirs("assets/props", exist_ok=True)
rng = random.Random(11)
CONTORNO = (22, 24, 30, 255)


def nova(w, h):
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    return im, ImageDraw.Draw(im)


def salvar(im, nome):
    im.save(f"assets/props/{nome}.png")


def sombra(d, cx, cy, rx, ry):
    d.ellipse((cx - rx, cy - ry, cx + rx, cy + ry), fill=(0, 0, 0, 70))


def clarear(c, n):
    return tuple(max(0, min(255, v + n)) for v in c[:3]) + (255,)


def moita(d, discos, base):
    """Massa de folhas: contorno, miolo, luz em cima à esquerda e sombra embaixo à direita."""
    for (x, y, r) in discos:
        d.ellipse((x - r - 1, y - r - 1, x + r + 1, y + r + 1), fill=CONTORNO)
    for (x, y, r) in discos:
        d.ellipse((x - r, y - r, x + r, y + r), fill=clarear(base, 0))
    for (x, y, r) in discos:
        d.ellipse((x - r + 2, y - r + 3, x + r, y + r), fill=clarear(base, -26))
    for (x, y, r) in discos:
        d.ellipse((x - r + 1, y - r + 1, x + r - 3, y + r - 4), fill=clarear(base, 0))
    for (x, y, r) in discos:
        if r >= 4:
            d.ellipse((x - r + 2, y - r + 2, x - r + 5, y - r + 4), fill=clarear(base, 36))
    for _ in range(14):  # pontinhos de folha clara
        x, y, r = discos[rng.randrange(len(discos))]
        d.point((x + rng.randint(-r + 2, r - 3), y + rng.randint(-r + 2, r - 4)), fill=clarear(base, 30))


def arvore(nome, base, tronco=(96, 62, 38)):
    im, d = nova(28, 38)
    sombra(d, 14, 34, 9, 2)
    d.rectangle((11, 22, 16, 34), fill=CONTORNO)
    d.rectangle((12, 22, 15, 33), fill=tronco + (255,))
    d.rectangle((15, 22, 15, 33), fill=clarear(tronco, -30))
    d.rectangle((10, 33, 17, 34), fill=clarear(tronco, -10))
    moita(d, [(14, 11, 10), (8, 15, 7), (20, 15, 7), (14, 18, 7)], base)
    salvar(im, nome)


def pinheiro(nome, base):
    im, d = nova(24, 42)
    sombra(d, 12, 38, 8, 2)
    d.rectangle((10, 30, 13, 38), fill=CONTORNO)
    d.rectangle((11, 30, 12, 37), fill=(92, 60, 36, 255))
    for (topo, base_y, meia) in ((2, 15, 7), (9, 24, 9), (17, 33, 11)):
        pts = [(12, topo), (12 - meia, base_y), (12 + meia, base_y)]
        d.polygon([(x + (1 if x > 12 else -1 if x < 12 else 0), y + (1 if y == base_y else 0)) for x, y in pts], fill=CONTORNO)
        d.polygon(pts, fill=base + (255,))
        d.polygon([(12, topo + 1), (12 - meia + 2, base_y - 1), (12, base_y - 1)], fill=clarear(base, 18))
        d.line([(12 + 1, topo + 3), (12 + meia - 2, base_y - 1)], fill=clarear(base, -24), width=1)
    salvar(im, nome)


arvore("arvore1", (44, 128, 58))
arvore("arvore2", (66, 150, 66))
arvore("arvore3", (196, 120, 40), (92, 58, 34))
pinheiro("pinheiro", (28, 96, 62))

# arbusto
im, d = nova(20, 14)
sombra(d, 10, 12, 8, 2)
moita(d, [(6, 8, 5), (12, 8, 5), (9, 6, 5)], (52, 140, 64))
for (x, y) in ((6, 6), (12, 9), (9, 4)):
    d.point((x, y), fill=(230, 70, 90, 255))
salvar(im, "arbusto")

# mato e flores (decoração: sem hitbox)
for nome, cor in (("flor_vermelha", (232, 70, 80)), ("flor_amarela", (250, 214, 80)), ("flor_azul", (110, 150, 250)),
                  ("flor_branca", (240, 240, 246))):
    im, d = nova(14, 10)
    for k in range(3):
        x = 2 + k * 4 + rng.randint(0, 1)
        y = 4 + rng.randint(0, 2)
        d.line([(x, y), (x, 9)], fill=(40, 110, 56, 255))
        d.point((x - 1, y), fill=cor + (255,))
        d.point((x + 1, y), fill=cor + (255,))
        d.point((x, y - 1), fill=cor + (255,))
        d.point((x, y + 1 if k else y), fill=clarear(cor, 30))
    salvar(im, nome)
im, d = nova(12, 9)
for x in (2, 4, 6, 8):
    h = rng.randint(4, 7)
    d.line([(x, 8), (x + rng.randint(-1, 1), 8 - h)], fill=(70, 150, 76, 255))
    d.line([(x + 1, 8), (x + 1, 8 - h + 2)], fill=(40, 100, 56, 255))
salvar(im, "mato")

# cogumelos: de enfeite e de coletar (a missão da Herbalista)
for nome, chapeu in (("cogumelo", (214, 64, 70)), ("cogumelo_marrom", (150, 104, 70))):
    im, d = nova(12, 12)
    sombra(d, 6, 10, 4, 1)
    d.rectangle((5, 6, 6, 10), fill=(232, 224, 200, 255))
    d.ellipse((1, 1, 10, 7), fill=CONTORNO)
    d.ellipse((2, 2, 9, 6), fill=chapeu + (255,))
    d.rectangle((2, 5, 9, 6), fill=clarear(chapeu, -30))
    for (x, y) in ((4, 3), (7, 4)):
        d.point((x, y), fill=(250, 246, 236, 255))
    salvar(im, nome)

# pedras
im, d = nova(24, 18)
sombra(d, 12, 15, 10, 2)
d.polygon([(2, 14), (4, 5), (10, 2), (18, 3), (22, 9), (21, 14)], fill=CONTORNO)
d.polygon([(3, 13), (5, 6), (10, 3), (17, 4), (21, 9), (20, 13)], fill=(124, 128, 140, 255))
d.polygon([(10, 3), (17, 4), (21, 9), (14, 8)], fill=(168, 172, 184, 255))
d.polygon([(8, 13), (20, 13), (21, 9), (14, 8)], fill=(92, 96, 108, 255))
salvar(im, "pedra")
im, d = nova(10, 8)
d.ellipse((1, 2, 8, 7), fill=CONTORNO)
d.ellipse((2, 3, 7, 6), fill=(134, 138, 150, 255))
d.point((3, 3), fill=(190, 194, 204, 255))
salvar(im, "pedrinha")

# tronco caído
im, d = nova(32, 14)
sombra(d, 16, 12, 13, 2)
d.rounded_rectangle((2, 3, 29, 11), radius=3, fill=CONTORNO)
d.rounded_rectangle((3, 4, 28, 10), radius=3, fill=(110, 72, 44, 255))
d.rectangle((5, 8, 27, 10), fill=(84, 54, 34, 255))
for x in (9, 15, 21):
    d.line([(x, 5), (x + 1, 7)], fill=(70, 44, 28, 255))
d.ellipse((1, 3, 6, 11), fill=(186, 140, 90, 255), outline=CONTORNO)
d.point((3, 7), fill=(130, 90, 56, 255))
d.ellipse((17, 1, 21, 4), fill=(60, 140, 70, 255))
salvar(im, "tronco")

# cerca
im, d = nova(16, 16)
for x in (1, 12):
    d.rectangle((x, 3, x + 2, 14), fill=CONTORNO)
    d.rectangle((x + 1, 4, x + 1, 13), fill=(150, 108, 68, 255))
for y in (5, 9):
    d.rectangle((0, y, 15, y + 2), fill=CONTORNO)
    d.rectangle((0, y + 1, 15, y + 1), fill=(176, 130, 84, 255))
salvar(im, "cerca")

# barril, caixote, placa, lápide
im, d = nova(14, 16)
sombra(d, 7, 14, 6, 1)
d.rounded_rectangle((1, 2, 12, 14), radius=3, fill=CONTORNO)
d.rounded_rectangle((2, 3, 11, 13), radius=2, fill=(140, 96, 58, 255))
for y in (5, 11):
    d.rectangle((2, y, 11, y), fill=(70, 70, 84, 255))
d.line([(4, 4), (4, 12)], fill=(176, 128, 82, 255))
salvar(im, "barril")
im, d = nova(14, 14)
sombra(d, 7, 12, 6, 1)
d.rectangle((1, 2, 12, 12), fill=CONTORNO)
d.rectangle((2, 3, 11, 11), fill=(168, 122, 76, 255))
d.rectangle((2, 3, 11, 4), fill=(196, 150, 98, 255))
d.line([(2, 3), (11, 11)], fill=(120, 84, 52, 255))
d.line([(11, 3), (2, 11)], fill=(120, 84, 52, 255))
salvar(im, "caixote")
im, d = nova(14, 20)
sombra(d, 7, 18, 4, 1)
d.rectangle((6, 9, 8, 18), fill=CONTORNO)
d.rectangle((7, 10, 7, 17), fill=(120, 84, 52, 255))
d.rectangle((0, 1, 13, 10), fill=CONTORNO)
d.rectangle((1, 2, 12, 9), fill=(176, 130, 84, 255))
d.rectangle((1, 2, 12, 3), fill=(206, 162, 108, 255))
for y in (5, 7):
    d.line([(3, y), (10, y)], fill=(100, 70, 44, 255))
salvar(im, "placa")
im, d = nova(12, 16)
sombra(d, 6, 14, 5, 1)
d.rounded_rectangle((1, 1, 10, 14), radius=4, fill=CONTORNO)
d.rounded_rectangle((2, 2, 9, 14), radius=3, fill=(138, 142, 154, 255))
d.line([(6, 4), (6, 8)], fill=(80, 84, 96, 255))
d.line([(4, 6), (8, 6)], fill=(80, 84, 96, 255))
salvar(im, "lapide")

# pilar inteiro e quebrado, estátua
def pilar(nome, alto):
    im, d = nova(16, alto)
    sombra(d, 8, alto - 3, 7, 2)
    d.rectangle((2, alto - 6, 13, alto - 2), fill=CONTORNO)
    d.rectangle((3, alto - 5, 12, alto - 3), fill=(112, 106, 126, 255))
    d.rectangle((4, 3 if alto > 26 else 1, 11, alto - 6), fill=CONTORNO)
    d.rectangle((5, 3 if alto > 26 else 1, 10, alto - 6), fill=(130, 124, 146, 255))
    d.rectangle((8, 3 if alto > 26 else 1, 10, alto - 6), fill=(98, 92, 114, 255))
    for y in range(6, alto - 8, 6):
        d.line([(5, y), (10, y)], fill=(88, 82, 102, 255))
    if alto > 26:
        d.rectangle((2, 0, 13, 4), fill=CONTORNO)
        d.rectangle((3, 1, 12, 3), fill=(150, 144, 166, 255))
    else:
        d.polygon([(4, 1), (7, 4), (9, 0), (11, 3), (11, 1)], fill=(0, 0, 0, 0))
    salvar(im, nome)


pilar("pilar", 36)
pilar("pilar_quebrado", 22)
im, d = nova(18, 36)
sombra(d, 9, 33, 7, 2)
d.rectangle((2, 28, 15, 33), fill=CONTORNO)
d.rectangle((3, 29, 14, 32), fill=(112, 106, 126, 255))
d.polygon([(9, 2), (15, 10), (14, 28), (4, 28), (3, 10)], fill=CONTORNO)
d.polygon([(9, 3), (14, 10), (13, 27), (5, 27), (4, 10)], fill=(126, 120, 142, 255))
d.polygon([(9, 3), (14, 10), (13, 27), (10, 27)], fill=(98, 92, 114, 255))
d.ellipse((7, 6, 11, 10), fill=(60, 56, 72, 255))
d.line([(6, 15), (12, 15)], fill=(150, 144, 166, 255))
salvar(im, "estatua")

# baú fechado e aberto
for nome, aberto in (("bau", False), ("bau_aberto", True)):
    im, d = nova(20, 18)
    sombra(d, 10, 16, 8, 2)
    d.rectangle((2, 7, 17, 15), fill=CONTORNO)
    d.rectangle((3, 8, 16, 14), fill=(150, 100, 56, 255))
    d.rectangle((3, 12, 16, 14), fill=(120, 78, 44, 255))
    d.rectangle((3, 10, 16, 10), fill=(214, 176, 70, 255))
    if aberto:
        d.rectangle((2, 1, 17, 6), fill=CONTORNO)
        d.rectangle((3, 2, 16, 5), fill=(120, 78, 44, 255))
        d.rectangle((4, 7, 15, 9), fill=(255, 226, 120, 255))
        for (x, y) in ((6, 8), (10, 7), (13, 8)):
            d.point((x, y), fill=(255, 250, 200, 255))
    else:
        d.rectangle((2, 4, 17, 8), fill=CONTORNO)
        d.rectangle((3, 5, 16, 8), fill=(168, 114, 64, 255))
        d.rectangle((3, 5, 16, 5), fill=(200, 146, 88, 255))
        d.rectangle((9, 8, 11, 11), fill=(214, 176, 70, 255))
        d.point((10, 10), fill=(60, 50, 30, 255))
    salvar(im, nome)

# tocha e fogueira
im, d = nova(12, 26)
sombra(d, 6, 24, 4, 1)
d.rectangle((5, 10, 7, 24), fill=CONTORNO)
d.rectangle((6, 11, 6, 23), fill=(120, 84, 52, 255))
d.rectangle((3, 8, 9, 11), fill=CONTORNO)
d.rectangle((4, 9, 8, 10), fill=(90, 90, 104, 255))
d.polygon([(6, 0), (9, 5), (8, 8), (4, 8), (3, 5)], fill=(255, 140, 40, 255))
d.polygon([(6, 3), (8, 6), (7, 8), (5, 8), (4, 6)], fill=(255, 224, 110, 255))
salvar(im, "tocha")
im, d = nova(24, 20)
sombra(d, 12, 17, 9, 2)
d.ellipse((3, 11, 20, 17), fill=CONTORNO)
for (x0, y0, x1, y1) in ((4, 13, 19, 14), (6, 12, 17, 16)):
    d.line([(x0, y0), (x1, y1)], fill=(118, 80, 48, 255), width=2)
d.line([(5, 16), (18, 12)], fill=(96, 64, 40, 255), width=2)
d.polygon([(12, 0), (17, 8), (16, 13), (8, 13), (7, 8)], fill=(240, 90, 36, 255))
d.polygon([(12, 4), (15, 9), (14, 13), (10, 13), (9, 9)], fill=(255, 170, 50, 255))
d.polygon([(12, 8), (13, 11), (12, 13), (11, 13), (10, 11)], fill=(255, 240, 150, 255))
salvar(im, "fogueira")

# barraca
im, d = nova(44, 34)
sombra(d, 22, 31, 19, 3)
d.polygon([(22, 1), (42, 29), (2, 29)], fill=CONTORNO)
d.polygon([(22, 3), (40, 28), (4, 28)], fill=(196, 74, 70, 255))
for x0 in (8, 16, 28, 36):
    d.polygon([(22, 3), (x0 + 1, 28), (x0 - 3, 28)], fill=(228, 206, 160, 255))
d.polygon([(22, 3), (40, 28), (30, 28)], fill=(158, 52, 54, 255))
d.polygon([(22, 12), (29, 28), (15, 28)], fill=CONTORNO)
d.polygon([(22, 14), (27, 28), (17, 28)], fill=(44, 30, 36, 255))
d.line([(22, 0), (22, 3)], fill=CONTORNO, width=1)
d.polygon([(22, 0), (28, 2), (22, 4)], fill=(250, 214, 80, 255))
salvar(im, "barraca")
# baú: folha de 2 linhas (fechado em cima, aberto embaixo), para `Animacao`
a, b = Image.open("assets/props/bau.png"), Image.open("assets/props/bau_aberto.png")
folha = Image.new("RGBA", (20, 36))
folha.paste(a, (0, 0))
folha.paste(b, (0, 18))
folha.save("assets/props/bau.png")
os.remove("assets/props/bau_aberto.png")

# duas personagens novas (mesmo molde de arte.py) e seus retratos
os.makedirs("assets/sprites", exist_ok=True)
os.makedirs("assets/retratos", exist_ok=True)
MOLDE = [
    "........................", "........................", "........................",
    ".........oooooo.........", "........occccccco.......", ".......occccccccco......",
    ".......occppppppco......", ".......ocppeppeppco.....", ".......ocppppppppco.....",
    ".......ocpppppppco......", "........oopppppoo.......", ".......ooobbbbbbbooo....",
    "......obbbbbbbbbbbbbo...", "......obbbbbbbbbbbbbo...", "......obpbbbbbbbbbpbo...",
    "......obbbbssssbbbbbo...", "......obbbbbbbbbbbbbo...", ".......obbbbbbbbbbbo....",
    ".......obbbbbbbbbbbo....", ".......ossbbbbbbbsso....", "........oooooooooooo....",
    "........................", "........................", "........................"]


def pessoa(nome, capuz, corpo, pele):
    pal = {"o": (20, 18, 30), "c": capuz, "b": corpo, "p": pele, "e": (20, 20, 20),
           "s": tuple(max(0, v - 40) for v in corpo)}
    im = Image.new("RGBA", (24, 24), (0, 0, 0, 0))
    for y, l in enumerate(MOLDE):
        for x, ch in enumerate(l.ljust(24, ".")[:24]):
            if ch in pal:
                im.putpixel((x, y), pal[ch] + (255,))
    im.save(f"assets/sprites/{nome}.png")
    rosto = im.crop((6, 2, 18, 14))
    fundo = Image.new("RGBA", rosto.size, (24, 22, 36, 255))
    fundo.alpha_composite(rosto)
    fundo.resize((96, 96), Image.NEAREST).save(f"assets/retratos/{nome}.png")


pessoa("fazendeira", (226, 190, 110), (222, 110, 140), (236, 190, 150))
pessoa("herbalista", (46, 120, 78), (90, 170, 96), (230, 186, 146))

print("props:", len(os.listdir("assets/props")), "imagens em assets/props")
