//! Player nativo (computador). Uso: `player [--jogo PASTA] [--carga N] [--auto-sair SEGUNDOS] [--software] [--console] [--hud|--sem-hud] [--celular LxA]`
//! Jogo em arquivo único: `player --empacotar PASTA jogo.motor` (abre com `--jogo jogo.motor`) ou
//! `player --empacotar-exe PASTA jogo.exe` (o .exe já abre o jogo sozinho).
//! Android: `player --empacotar-apk PASTA jogo.apk --base base.apk --chave assinatura.pem --pacote com.veyra.jogo
//! --nome "Meu jogo" --versao 1.0 --codigo 1` (ver `apk`).
//! App da Veyra: `player --jogo ARQ --app NOME --convite TEXTO --id-jogo ID --pasta-save DIR` e `player --conferir ARQ`
//! (ver `na_app`).
//! ou `player --jogo PASTA --despejar PASSOS` (sem janela: imprime os retângulos de desenho após N passos fixos).
use player_nativo::{executar, Opcoes};

/// Windows: o jogador comum não deve ver uma janela preta de console. Some logo que o jogo abre (`--console` mantém).
#[cfg(windows)]
fn esconder_console() {
    extern "system" {
        fn FreeConsole() -> i32;
    }
    // SAFETY: chamada simples da API do Windows, sem ponteiros; falhar só deixa o console aberto.
    unsafe {
        FreeConsole();
    }
}

fn main() {
    let mut o = Opcoes::padrao();
    let mut despejar: Option<u32> = None;
    let mut console = false;
    // Jogo em arquivo único: se o pacote está anexado a este executável, ele abre direto (sem argumentos).
    if player_nativo::empacotar::tem_jogo_embutido() {
        o.pacote = Some(player_nativo::empacotar::ORIGEM_EXE.to_string());
    }
    let mut a = std::env::args().skip(1);
    while let Some(arg) = a.next() {
        match arg.as_str() {
            "--carga" => o.carga = a.next().and_then(|v| v.parse().ok()).unwrap_or(o.carga),
            "--auto-sair" => o.auto_sair = a.next().and_then(|v| v.parse().ok()),
            "--software" => o.software = true,
            "--renderer" => match a.next() {
                Some(n) if player_nativo::tela::RENDERERS.contains(&n.as_str()) => {
                    o.renderer = Some(n)
                }
                _ => {
                    eprintln!(
                        "--renderer: use {}",
                        player_nativo::tela::RENDERERS.join(", ")
                    );
                    std::process::exit(2);
                }
            },
            "--console" => console = true,
            // Ferramentas de teste sem mão humana: salva o último quadro em BMP e injeta teclas em horários certos.
            "--captura" => o.captura = a.next(),
            "--pasta-save" => o.pasta_save = a.next(),
            "--erros" => o.erros = a.next(),
            "--ao-vivo" => o.ao_vivo = a.next(),
            "--teclas" => {
                let txt = a.next().unwrap_or_default();
                for par in txt.split(',').filter(|p| !p.is_empty()) {
                    match par.split_once(':').and_then(|(t, k)| {
                        let t: f64 = t.parse().ok()?;
                        (t.is_finite() && t >= 0.0).then_some((t, k))
                    }) {
                        Some((t, k)) => o.teclas.push((t, k.to_string())),
                        None => {
                            eprintln!(
                                "--teclas: use SEGUNDOS:TECLA,SEGUNDOS:TECLA (ex.: 1.5:Escape)"
                            );
                            std::process::exit(2);
                        }
                    }
                }
            }
            // Cliques de teste: SEGUNDOS:X:Y (pixels da janela). Move, aperta e solta o botão esquerdo.
            "--cliques" => {
                let txt = a.next().unwrap_or_default();
                for par in txt.split(',').filter(|p| !p.is_empty()) {
                    let v: Vec<f64> = par.split(':').filter_map(|n| n.parse().ok()).collect();
                    if v.len() != 3 || v.iter().any(|n| !n.is_finite() || *n < 0.0) {
                        eprintln!("--cliques: use SEGUNDOS:X:Y,SEGUNDOS:X:Y (ex.: 1.5:700:80)");
                        std::process::exit(2);
                    }
                    o.cliques.push((v[0], v[1] as i32, v[2] as i32));
                }
            }
            "--hitboxes" => o.hitboxes = true,
            // Aberto pela app da Veyra (ver `na_app`).
            "--app" => o.na_app.get_or_insert_default().nome = a.next().unwrap_or_default(),
            "--convite" => o.na_app.get_or_insert_default().convite = a.next().unwrap_or_default(),
            "--lingua" => o.lingua = a.next(),
            "--canal" => o.canal = a.next(),
            "--dentro" => match a.next().and_then(|n| n.parse().ok()) {
                Some(j) => o.dentro = Some(j),
                None => {
                    eprintln!("--dentro precisa do número da janela da app");
                    std::process::exit(2);
                }
            },
            "--id-jogo" => match a.next() {
                Some(id) if player_nativo::progresso::nome_valido(&id, true) => {
                    o.id_jogo = Some(id)
                }
                _ => {
                    eprintln!("--id-jogo: use letras, números, _ e -");
                    std::process::exit(2);
                }
            },
            "--conferir" => {
                let r = a
                    .next()
                    .ok_or_else(|| "--conferir precisa de um arquivo .motor".to_string())
                    .and_then(|p| std::fs::read(&p).map_err(|e| format!("{p}: {e}")));
                match r {
                    Ok(b) => println!("{}", player_nativo::na_app::conferir(&b)),
                    Err(e) => {
                        eprintln!("player: erro: {e}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            "--semente" => match a.next().and_then(|n| n.parse().ok()) {
                Some(n) => o.semente = Some(n),
                None => {
                    eprintln!("--semente precisa de um número");
                    std::process::exit(2);
                }
            },
            "--celular" => match a
                .next()
                .as_deref()
                .and_then(player_nativo::celular::ler_tamanho)
            {
                Some(t) => o.celular = Some(t),
                None => {
                    eprintln!("--celular precisa de LARGURAxALTURA (ex.: 900x405)");
                    std::process::exit(2);
                }
            },
            "--hud" => o.hud = Some(true),
            "--sem-hud" => o.hud = Some(false),
            "--despejar" => match a.next().and_then(|v| v.parse().ok()) {
                Some(n) => despejar = Some(n),
                None => {
                    eprintln!("--despejar precisa do número de passos");
                    std::process::exit(2);
                }
            },
            "--jogo" => match a.next() {
                Some(pasta) => o.pacote = Some(pasta),
                None => {
                    eprintln!("--jogo precisa de uma pasta (a que tem cena.json), um arquivo .motor ou @exe");
                    std::process::exit(2);
                }
            },
            "--empacotar-apk" => {
                let resto: Vec<String> = a.collect();
                match empacotar_apk(&resto) {
                    Ok(t) => println!("player: {t}"),
                    Err(e) => {
                        eprintln!("player: erro: {e}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            "--empacotar" | "--empacotar-exe" => {
                let (Some(pasta), Some(saida)) = (a.next(), a.next()) else {
                    eprintln!("{arg} precisa de PASTA e SAIDA");
                    std::process::exit(2);
                };
                let pasta = std::path::Path::new(&pasta);
                let saida = std::path::Path::new(&saida);
                let r = if arg == "--empacotar" {
                    player_nativo::empacotar::empacotar_pasta(pasta).and_then(|b| {
                        std::fs::write(saida, b).map_err(|e| {
                            format!("não foi possível escrever {}: {e}", saida.display())
                        })
                    })
                } else {
                    player_nativo::empacotar::criar_exe_com_jogo(pasta, saida)
                };
                match r {
                    Ok(()) => println!("player: criado {}", saida.display()),
                    Err(e) => {
                        eprintln!("player: erro: {e}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            outro => {
                eprintln!("argumento desconhecido: {outro}");
                std::process::exit(2);
            }
        }
    }
    if o.captura.is_some() && o.auto_sair.is_none() {
        eprintln!("--captura precisa de --auto-sair (o quadro é salvo na saída)");
        std::process::exit(2);
    }
    if let Some(passos) = despejar {
        let Some(pasta) = o.pacote.as_deref() else {
            eprintln!("--despejar precisa de --jogo PASTA");
            std::process::exit(2);
        };
        match player_nativo::pacote::despejar(std::path::Path::new(pasta), passos) {
            Ok(texto) => print!("{texto}"),
            Err(e) => {
                eprintln!("player: erro: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // Jogo de verdade (pacote, sem --auto-sair nem --console): sem console; erros viram caixa de mensagem.
    #[cfg(windows)]
    if !console && o.pacote.is_some() && o.auto_sair.is_none() {
        esconder_console();
        o.caixa_de_erro = true;
    }
    #[cfg(not(windows))]
    let _ = console;
    // `executar` já escreve o erro em stderr; aqui só sinalizamos a falha ao sistema.
    if executar(o).is_err() {
        std::process::exit(1);
    }
}

fn empacotar_apk(args: &[String]) -> Result<String, String> {
    use player_nativo::apk;
    let (Some(pasta), Some(saida)) = (args.first(), args.get(1)) else {
        return Err("--empacotar-apk precisa de PASTA e SAIDA".into());
    };
    let opcao = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .ok_or_else(|| format!("--empacotar-apk precisa de {n}"))
    };
    let base = opcao("--base")?;
    let dados = apk::Dados {
        nome: opcao("--nome")?.clone(),
        pacote: opcao("--pacote")?.clone(),
        versao: opcao("--versao")?.clone(),
        codigo: opcao("--codigo")?
            .parse()
            .map_err(|_| "--codigo precisa ser um número".to_string())?,
    };
    let base = std::fs::read(base).map_err(|e| format!("{base}: {e}"))?;
    let chave = apk::chave(std::path::Path::new(opcao("--chave")?))?;
    let (bytes, aviso) = apk::montar(&base, std::path::Path::new(pasta), &dados, &chave)?;
    if let Some(a) = aviso {
        eprintln!("player: aviso: {a}");
    }
    std::fs::write(saida, bytes).map_err(|e| format!("não foi possível escrever {saida}: {e}"))?;
    Ok(format!("criado {saida}"))
}
