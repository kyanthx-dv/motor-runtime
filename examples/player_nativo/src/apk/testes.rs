use super::*;
use rsa::sha2::Digest;

fn textos(t: &[&str], utf8: bool) -> Vec<u8> {
    let (mut onde, mut dados) = (Vec::new(), Vec::new());
    for s in t {
        onde.extend((dados.len() as u32).to_le_bytes());
        if utf8 {
            dados.extend([s.chars().count() as u8, s.len() as u8]);
            dados.extend(s.as_bytes());
            dados.push(0);
        } else {
            let u: Vec<u16> = s.encode_utf16().collect();
            dados.extend((u.len() as u16).to_le_bytes());
            dados.extend(u.iter().flat_map(|c| c.to_le_bytes()));
            dados.extend([0, 0]);
        }
    }
    while dados.len() % 4 != 0 {
        dados.push(0);
    }
    let ini = 28 + onde.len();
    let mut v = vec![1, 0, 28, 0];
    for x in [
        ini + dados.len(),
        t.len(),
        0,
        usize::from(utf8) << 8,
        ini,
        0,
    ] {
        v.extend((x as u32).to_le_bytes());
    }
    v.extend(onde);
    v.extend(dados);
    v
}

/// Um manifesto como o do aapt2: os dois números, e os textos que a base traz.
fn manifesto(utf8: bool) -> Vec<u8> {
    let mut c = textos(
        &[
            "versionCode",
            "screenOrientation",
            "manifest",
            BASE_PACOTE,
            BASE_NOME,
            BASE_VERSAO,
        ],
        utf8,
    );
    for x in [0x0008_0180u32, 16, 0x0101_021b, 0x0101_001e] {
        c.extend(x.to_le_bytes());
    }
    let mut e = Vec::new();
    for x in [0x0010_0102u32, 36 + 40, 1, u32::MAX, u32::MAX, 2] {
        e.extend(x.to_le_bytes());
    }
    for x in [20u16, 20, 2, 0, 0, 0] {
        e.extend(x.to_le_bytes());
    }
    for (nome, valor) in [(0u32, 1u32), (1, 6)] {
        for x in [u32::MAX, nome, u32::MAX, 0x1000_0008, valor] {
            e.extend(x.to_le_bytes());
        }
    }
    c.extend(e);
    let mut v = vec![3, 0, 8, 0];
    v.extend((c.len() as u32 + 8).to_le_bytes());
    v.extend(c);
    v
}

fn numero(xml: &[u8], do_fim: usize) -> u32 {
    let i = xml.len() - do_fim;
    u32::from_le_bytes(xml[i..i + 4].try_into().unwrap())
}

#[test]
fn manifesto_troca_textos_versao_e_orientacao() {
    for utf8 in [true, false] {
        let t = [
            (BASE_PACOTE, "com.veyra.a"),
            (BASE_NOME, "Pão & <Mel> 🎮"),
            (BASE_VERSAO, "1.2"),
        ];
        let m = manifesto::trocar(&manifesto(utf8), &t, 77, true).unwrap();
        assert_eq!((numero(&m, 24), numero(&m, 4)), (77, 1));
        let u: Vec<u8> = "Pão & <Mel> 🎮"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert!(m.windows(u.len()).any(|j| j == u));
        // O que saiu volta a ler-se, e deitado a orientação fica como estava.
        let de_novo = manifesto::trocar(&m, &[("com.veyra.a", "com.veyra.b")], 78, false).unwrap();
        assert_eq!((numero(&de_novo, 24), numero(&de_novo, 4)), (78, 1));
        assert!(manifesto::trocar(&m, &t, 1, false)
            .unwrap_err()
            .contains(BASE_PACOTE));
    }
    assert!(manifesto::trocar(b"<xml/>", &[], 1, false).is_err());
    assert!(manifesto::trocar(&manifesto(true)[..60], &[], 1, false).is_err());
}

fn base() -> Vec<u8> {
    let mut e = vec![
        zip::Entrada::comprimida("AndroidManifest.xml", &manifesto(true)).unwrap(),
        zip::Entrada::simples("lib/arm64-v8a/libplayer_nativo.so", vec![7; 5000]),
        zip::Entrada::simples("resources.arsc", vec![1, 2, 3]),
        zip::Entrada::simples("META-INF/VELHA.RSA", vec![1]),
        zip::Entrada::simples("assets/jogo/cena.json", b"{}".to_vec()),
    ];
    for (d, _) in DENSIDADES {
        e.push(zip::Entrada::simples(
            &format!("res/{d}-v4/ic_launcher.png"),
            vec![0],
        ));
    }
    zip::escrever(&e).unwrap()
}

fn jogo() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/chuva-de-estrelas")
}

fn dados(codigo: u32) -> Dados {
    Dados {
        nome: "Chuva".into(),
        pacote: "com.veyra.chuva".into(),
        versao: "1.0".into(),
        codigo,
    }
}

#[test]
fn apk_leva_o_jogo_alinhado_e_a_assinatura_confere() {
    let chave = Chave::nova().unwrap();
    let (apk, aviso) = montar(&base(), &jogo(), &dados(3), &chave).unwrap();
    assert!(aviso.is_none(), "{aviso:?}");
    let e = zip::ler(&apk).unwrap();
    let tem = |n: &str| e.iter().filter(|e| e.nome == n).count();
    assert_eq!(tem("assets/jogo/cena.json"), 1);
    assert_eq!(tem("META-INF/VELHA.RSA"), 0);
    let cena = e
        .iter()
        .find(|e| e.nome == "assets/jogo/cena.json")
        .unwrap();
    assert_eq!(
        cena.conteudo().unwrap(),
        std::fs::read(jogo().join("cena.json")).unwrap()
    );
    let onde = |dados: &[u8]| apk.windows(dados.len()).position(|j| j == dados).unwrap();
    assert_eq!(
        onde(&[7; 5000]) % (16 * 1024),
        0,
        "a .so no início da página"
    );
    // Bloco: tamanho dos dois lados e a marca, encostado ao índice.
    let f = zip::fim(&apk).unwrap();
    let indice = numero(&apk, apk.len() - f - 16) as usize;
    assert_eq!(&apk[indice - 16..indice], b"APK Sig Block 42");
    let n = u64::from_le_bytes(apk[indice - 24..indice - 16].try_into().unwrap()) as usize;
    let ini = indice - n - 8;
    assert_eq!(apk[ini..ini + 8], apk[indice - 24..indice - 16]);
    // O resumo guardado é o do que está lá (uma fatia por parte: tudo cabe em 1 MB cada).
    let mut fim = apk[f..].to_vec();
    fim[16..20].copy_from_slice(&(ini as u32).to_le_bytes());
    let partes: Vec<&[u8]> = [&apk[..ini], &apk[indice..f], &fim]
        .into_iter()
        .flat_map(|p| p.chunks(1024 * 1024))
        .collect();
    let mut h = rsa::sha2::Sha256::new();
    h.update([0x5a]);
    h.update((partes.len() as u32).to_le_bytes());
    for p in partes {
        let mut x = rsa::sha2::Sha256::new();
        x.update([0xa5]);
        x.update((p.len() as u32).to_le_bytes());
        x.update(p);
        h.update(x.finalize());
    }
    let r = h.finalize();
    assert!(apk[ini..indice].windows(32).any(|j| j == r.as_slice()));
}

#[test]
fn a_mesma_chave_volta_do_arquivo_e_um_arquivo_estragado_nao_e_trocado() {
    let d = std::env::temp_dir().join(format!("veyra_chave_{}", std::process::id()));
    let arq = d.join("sub/assinatura.pem");
    let a = chave(&arq).unwrap();
    let b = chave(&arq).unwrap();
    assert_eq!(a.para_texto().unwrap(), b.para_texto().unwrap());
    let windows = a.para_texto().unwrap().replace('\n', "\r\n");
    assert_eq!(
        Chave::de_texto(&windows).unwrap().para_texto().unwrap(),
        a.para_texto().unwrap()
    );
    // O certificado de outra chave não serve.
    let outra = Chave::nova().unwrap().para_texto().unwrap();
    let corte = |t: &str| t.find("-----BEGIN CERT").unwrap();
    let (x, y) = (a.para_texto().unwrap(), outra);
    let trocada = format!("{}{}", &x[..corte(&x)], &y[corte(&y)..]);
    assert!(Chave::de_texto(&trocada).is_err());
    std::fs::write(&arq, "lixo").unwrap();
    assert!(chave(&arq).is_err());
    assert_eq!(std::fs::read_to_string(&arq).unwrap(), "lixo");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn dados_errados_dao_erro_claro() {
    let c = Chave::nova().unwrap();
    let com = |f: &dyn Fn(&mut Dados)| {
        let mut d = dados(1);
        f(&mut d);
        montar(&base(), &jogo(), &d, &c).map(|_| ()).unwrap_err()
    };
    assert!(com(&|d| d.nome = "  ".into()).contains("nome"));
    assert!(com(&|d| d.versao = String::new()).contains("versão"));
    assert!(com(&|d| d.codigo = 0).contains("número"));
    for p in ["jogo", "com.1a", "com.Veyra.a", "com..a", "com.a-b"] {
        assert!(
            com(&|d| d.pacote = p.into()).contains("identificação"),
            "{p}"
        );
    }
    assert!(montar(b"nada", &jogo(), &dados(1), &c).is_err());
}
