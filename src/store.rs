//! Chrome Web Store CRX3 packages. Require both the requested identity and
//! Chromium's production publisher signature before processing archive contents.
use base64::Engine;
use prost::Message;
use rsa::{
    sha2::{Digest, Sha256},
    signature::Verifier,
};
use spki::DecodePublicKey;
use std::{
    io::Read,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};

#[derive(Message, Clone)]
struct Header {
    #[prost(message, repeated, tag = "2")]
    rsa: Vec<Proof>,
    #[prost(message, repeated, tag = "3")]
    ec: Vec<Proof>,
    #[prost(bytes, tag = "10000")]
    signed: Vec<u8>,
}
#[derive(Message, Clone)]
struct Proof {
    #[prost(bytes, tag = "1")]
    key: Vec<u8>,
    #[prost(bytes, tag = "2")]
    signature: Vec<u8>,
}
#[derive(Message, Clone)]
struct Identity {
    #[prost(bytes, tag = "1")]
    id: Vec<u8>,
}

// chromium/src/components/crx_file/crx_verifier.cc, kPublisherKeyHash
const PUBLISHER: [u8; 32] = [
    0x61, 0xf7, 0xf2, 0xa6, 0xbf, 0xcf, 0x74, 0xcd, 0x0b, 0xc1, 0xfe, 0x24, 0x97, 0xcc, 0x9b, 0x04,
    0x25, 0x4c, 0x65, 0x8f, 0x79, 0xf2, 0x14, 0x53, 0x92, 0x86, 0x7e, 0xa8, 0x36, 0x63, 0x67, 0xcf,
];

pub fn id(url: &str) -> Option<&str> {
    let path = url
        .strip_prefix("https://chromewebstore.google.com/detail/")?
        .split(['?', '#'])
        .next()?
        .trim_end_matches('/');
    let id = path.rsplit('/').next()?;
    (id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))).then_some(id)
}
fn verify(data: &[u8], requested: &str) -> Option<(usize, String)> {
    if data.get(..8)? != b"Cr24\x03\0\0\0" {
        return None;
    }
    let size = u32::from_le_bytes(data.get(8..12)?.try_into().ok()?) as usize;
    if size > 65536 {
        return None;
    }
    let off = 12 + size;
    let header = Header::decode(data.get(12..off)?).ok()?;
    let identity = Identity::decode(header.signed.as_slice()).ok()?;
    if identity.id.len() != 16 {
        return None;
    }
    let name: String = identity
        .id
        .iter()
        .flat_map(|v| [(b'a' + (v >> 4)) as char, (b'a' + (v & 15)) as char])
        .collect();
    if name != requested {
        return None;
    }
    let msg = [
        b"CRX3 SignedData\0".as_slice(),
        &(header.signed.len() as u32).to_le_bytes(),
        &header.signed,
        &data[off..],
    ]
    .concat();
    let mut store = false;
    let mut developer = None;
    for (ec, proof) in header
        .rsa
        .iter()
        .map(|p| (false, p))
        .chain(header.ec.iter().map(|p| (true, p)))
    {
        let hash = Sha256::digest(&proof.key);
        let publisher = hash[..] == PUBLISHER;
        if !publisher && hash[..16] != identity.id {
            continue;
        }
        if ec {
            let key = p256::ecdsa::VerifyingKey::from_public_key_der(&proof.key).ok()?;
            key.verify(
                &msg,
                &p256::ecdsa::Signature::from_der(&proof.signature).ok()?,
            )
            .ok()?;
        } else {
            let key =
                rsa::pkcs1v15::VerifyingKey::<Sha256>::from_public_key_der(&proof.key).ok()?;
            key.verify(
                &msg,
                &rsa::pkcs1v15::Signature::try_from(proof.signature.as_slice()).ok()?,
            )
            .ok()?;
        }
        if publisher {
            store = true
        } else {
            developer = Some(base64::engine::general_purpose::STANDARD.encode(&proof.key))
        }
    }
    if !store {
        return None;
    }
    Some((off, developer?))
}
const MAX_CRX: u64 = 128 << 20;
const TOO_LARGE: &str = "Пакет расширения больше 128 МиБ.";
pub fn fetch(id: &str) -> Result<(Vec<u8>, String), &'static str> {
    let unavailable = "Не удалось запустить curl.exe в Windows.";
    let url=format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion=145.0.0.0&acceptformat=crx3&x=id%3D{id}%26uc");
    let curl = std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(unavailable)?)
        .join("System32/curl.exe");
    let mut child = Command::new(curl)
        .args([
            "-q",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "-fsSL",
            "--max-time",
            "180",
            "--max-redirs",
            "5",
            "--max-filesize",
            &MAX_CRX.to_string(),
            &url,
        ])
        .creation_flags(0x08000000)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| unavailable)?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(MAX_CRX + 1)
        .read_to_end(&mut bytes);
    let network = "Сбой загрузки из Google. Проверьте подключение.";
    let status = child.wait().map_err(|_| network)?;
    if bytes.len() as u64 > MAX_CRX || status.code() == Some(63) {
        return Err(TOO_LARGE);
    }
    read.map_err(|_| network)?;
    match status.code() {
        Some(0) => (),
        Some(28) => return Err("Время загрузки истекло. Повторите попытку."),
        Some(22) => return Err("Google отклонил запрос на скачивание."),
        _ => return Err(network),
    }
    if bytes.is_empty() {
        return Err("Google не вернул пакет расширения.");
    }
    let (off, key) = verify(&bytes, id).ok_or("Ошибка проверки подписи или ID расширения.")?;
    bytes.drain(..off);
    Ok((bytes, key))
}
#[test]
fn origin() {
    assert_eq!(id("https://chromewebstore.google.com/detail/dark-reader/eimadpbcbfnmbkopoojfekhnkhdbieeh?hl=ru"),Some("eimadpbcbfnmbkopoojfekhnkhdbieeh"));
    assert_eq!(
        id("https://chromewebstore.google.com.example.com/detail/eimadpbcbfnmbkopoojfekhnkhdbieeh"),
        None
    );
}
#[test]
#[ignore = "requires downloaded test CRX"]
fn real_crx() {
    let mut bytes = std::fs::read("target/store-test.crx").unwrap();
    let expected = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
    assert!(verify(&bytes, expected).is_some());
    assert!(verify(&bytes, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_none());
    *bytes.last_mut().unwrap() ^= 1;
    assert!(verify(&bytes, expected).is_none());
}
