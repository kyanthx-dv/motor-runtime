//! Assinatura de APK, esquema v2 (Android 7 em diante): RSA de 2048 bits com SHA-256 e certificado próprio.
//! https://source.android.com/docs/security/features/apksigning/v2
use super::zip;
use rsa::pkcs1v15::{SigningKey, VerifyingKey};
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey, LineEnding};
use rsa::sha2::{Digest, Sha256};
use rsa::signature::{SignatureEncoding, Signer, Verifier};
use rsa::RsaPrivateKey;

const BLOCO_V2: u32 = 0x7109_871a;
const RSA_SHA256: u32 = 0x0103;
const MAGIA: &[u8; 16] = b"APK Sig Block 42";
const FATIA: usize = 1024 * 1024;
const ROTULO: &str = "CERTIFICATE";

/// A chave e o certificado andam juntos: o Android compara o certificado, e um novo, mesmo com a mesma chave, já não
/// atualizava o jogo.
pub struct Chave {
    privada: RsaPrivateKey,
    certificado: Vec<u8>,
}

/// Um pedaço DER: etiqueta, tamanho e conteúdo.
fn der(etiqueta: u8, partes: &[&[u8]]) -> Vec<u8> {
    let c = partes.concat();
    let mut v = vec![etiqueta];
    if c.len() < 0x80 {
        v.push(c.len() as u8);
    } else {
        let t = c.len().to_be_bytes();
        let t = &t[t.iter().position(|b| *b != 0).unwrap_or(0)..];
        v.push(0x80 | t.len() as u8);
        v.extend(t);
    }
    v.extend(c);
    v
}

fn certificar(privada: &RsaPrivateKey) -> Result<Vec<u8>, String> {
    let publica = privada
        .to_public_key()
        .to_public_key_der()
        .map_err(|e| e.to_string())?;
    // sha256WithRSAEncryption, sem parâmetros.
    let algoritmo = der(
        0x30,
        &[
            &der(
                0x06,
                &[&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b]],
            ),
            &[0x05, 0x00],
        ],
    );
    let cn = der(
        0x30,
        &[&der(0x06, &[&[0x55, 0x04, 0x03]]), &der(0x0c, &[b"Veyra"])],
    );
    let nome = der(0x30, &[&der(0x31, &[&cn])]);
    let validade = der(
        0x30,
        &[
            &der(0x17, &[b"250101000000Z"]),
            &der(0x18, &[b"20750101000000Z"]),
        ],
    );
    // Série tirada da própria chave: positiva e diferente em cada uma.
    let mut serie = Sha256::digest(publica.as_bytes())[..8].to_vec();
    serie[0] = serie[0] & 0x7f | 0x40;
    let corpo = der(
        0x30,
        &[
            &der(0xa0, &[&der(0x02, &[&[2]])]),
            &der(0x02, &[&serie]),
            &algoritmo,
            &nome,
            &validade,
            &nome,
            publica.as_bytes(),
        ],
    );
    let assinatura = SigningKey::<Sha256>::new(privada.clone())
        .sign(&corpo)
        .to_vec();
    Ok(der(
        0x30,
        &[&corpo, &algoritmo, &der(0x03, &[&[0], &assinatura])],
    ))
}

impl Chave {
    pub fn nova() -> Result<Self, String> {
        let privada = RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048)
            .map_err(|e| format!("não consegui criar a assinatura: {e}"))?;
        let certificado = certificar(&privada)?;
        Ok(Self {
            privada,
            certificado,
        })
    }

    pub fn para_texto(&self) -> Result<String, String> {
        let c = rsa::pkcs8::der::pem::encode_string(ROTULO, LineEnding::LF, &self.certificado)
            .map_err(|e| e.to_string())?;
        let p = self
            .privada
            .to_pkcs8_pem(LineEnding::LF)
            .map_err(|e| e.to_string())?;
        Ok(format!("{}{c}", p.as_str()))
    }

    pub fn de_texto(t: &str) -> Result<Self, String> {
        let ruim = || "não é uma assinatura da Veyra, ou o arquivo está estragado".to_string();
        let t = t.replace("\r\n", "\n");
        let corte = t.find("-----BEGIN CERTIFICATE").ok_or_else(ruim)?;
        let (p, c) = t.split_at(corte);
        let privada = RsaPrivateKey::from_pkcs8_pem(p.trim()).map_err(|_| ruim())?;
        let (rotulo, certificado) =
            rsa::pkcs8::der::pem::decode_vec(c.as_bytes()).map_err(|_| ruim())?;
        let publica = privada
            .to_public_key()
            .to_public_key_der()
            .map_err(|_| ruim())?;
        // O certificado tem de ser desta chave: senão o APK saía com uma assinatura que nenhum celular aceita.
        let minha = certificado
            .windows(publica.as_bytes().len())
            .any(|j| j == publica.as_bytes());
        if rotulo != ROTULO || !minha {
            return Err(ruim());
        }
        Ok(Self {
            privada,
            certificado,
        })
    }
}

/// Com o tamanho (4 bytes) à frente.
fn com_tamanho(partes: &[&[u8]]) -> Vec<u8> {
    let c = partes.concat();
    let mut v = (c.len() as u32).to_le_bytes().to_vec();
    v.extend(c);
    v
}

/// Resumo do APK sem o bloco da assinatura: em fatias de 1 MB de cada parte.
fn resumo(partes: [&[u8]; 3]) -> Vec<u8> {
    let fatias: Vec<&[u8]> = partes.iter().flat_map(|p| p.chunks(FATIA)).collect();
    let mut tudo = Sha256::new();
    tudo.update([0x5a]);
    tudo.update((fatias.len() as u32).to_le_bytes());
    for f in fatias {
        let mut h = Sha256::new();
        h.update([0xa5]);
        h.update((f.len() as u32).to_le_bytes());
        h.update(f);
        tudo.update(h.finalize());
    }
    tudo.finalize().to_vec()
}

pub fn assinar(apk: Vec<u8>, chave: &Chave) -> Result<Vec<u8>, String> {
    let fim = zip::fim(&apk)?;
    let p = &apk[fim + 16..fim + 20];
    let indice = u32::from_le_bytes([p[0], p[1], p[2], p[3]]) as usize;
    let (conteudo, resto) = apk.split_at(indice);
    let (indice, fim) = resto.split_at(fim - indice);
    // No resumo, o fim do arquivo aponta para onde o bloco começa, que é onde o índice está agora: nada a trocar.
    let r = resumo([conteudo, indice, fim]);
    let algoritmo = RSA_SHA256.to_le_bytes();
    let assinado = [
        com_tamanho(&[&com_tamanho(&[&algoritmo, &com_tamanho(&[&r])])]),
        com_tamanho(&[&com_tamanho(&[&chave.certificado])]),
        com_tamanho(&[]),
    ]
    .concat();
    let quem = SigningKey::<Sha256>::new(chave.privada.clone());
    let a = quem.sign(&assinado);
    VerifyingKey::<Sha256>::new(chave.privada.to_public_key())
        .verify(&assinado, &a)
        .map_err(|e| format!("a assinatura não confere: {e}"))?;
    let publica = chave
        .privada
        .to_public_key()
        .to_public_key_der()
        .map_err(|e| e.to_string())?;
    let assinante = com_tamanho(&[
        &com_tamanho(&[&assinado]),
        &com_tamanho(&[&com_tamanho(&[&algoritmo, &com_tamanho(&[&a.to_vec()])])]),
        &com_tamanho(&[publica.as_bytes()]),
    ]);
    let valor = com_tamanho(&[&assinante]);
    let mut bloco = Vec::new();
    // Tamanho do bloco (sem contar este campo), o par id-valor, o tamanho outra vez e a marca.
    let tamanho = (8 + 4 + valor.len() + 8 + MAGIA.len()) as u64;
    bloco.extend(tamanho.to_le_bytes());
    bloco.extend((4 + valor.len() as u64).to_le_bytes());
    bloco.extend(BLOCO_V2.to_le_bytes());
    bloco.extend(valor);
    bloco.extend(tamanho.to_le_bytes());
    bloco.extend(MAGIA);

    let novo = u32::try_from(conteudo.len() + bloco.len()).map_err(|_| "o APK passa de 4 GB")?;
    let mut fim = fim.to_vec();
    fim[16..20].copy_from_slice(&novo.to_le_bytes());
    Ok([conteudo, &bloco, indice, &fim].concat())
}
