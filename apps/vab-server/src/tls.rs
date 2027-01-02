use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use rustls::pki_types::{
    CertificateDer, PrivateKeyDer, PrivatePkcs1KeyDer, PrivatePkcs8KeyDer, PrivateSec1KeyDer,
};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};
use tokio_rustls::TlsAcceptor;

pub struct Tls {
    pub acceptor: TlsAcceptor,
    pub ca_der: Option<Vec<u8>>,
    pub fingerprint: String,
    pub left_out: Vec<String>,
    pub notes: Vec<String>,
}

const OID_ECDSA_SHA256: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x04, 0x03, 0x02];
const OID_EC_PUBLIC_KEY: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01];
const OID_P256: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07];
const OID_CN: &[u8] = &[0x55, 0x04, 0x03];
const OID_O: &[u8] = &[0x55, 0x04, 0x0A];
const OID_BASIC_CONSTRAINTS: &[u8] = &[0x55, 0x1D, 0x13];
const OID_KEY_USAGE: &[u8] = &[0x55, 0x1D, 0x0F];
const OID_EXT_KEY_USAGE: &[u8] = &[0x55, 0x1D, 0x25];
const OID_SAN: &[u8] = &[0x55, 0x1D, 0x11];
const OID_NAME_CONSTRAINTS: &[u8] = &[0x55, 0x1D, 0x1E];
const OID_SKI: &[u8] = &[0x55, 0x1D, 0x0E];
const OID_AKI: &[u8] = &[0x55, 0x1D, 0x23];
const OID_SERVER_AUTH: &[u8] = &[0x2B, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01];

const PRIVATE: [(IpAddr, u8); 9] = [
    (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 0)), 8),
    (IpAddr::V4(Ipv4Addr::new(172, 16, 0, 0)), 12),
    (IpAddr::V4(Ipv4Addr::new(192, 168, 0, 0)), 16),
    (IpAddr::V4(Ipv4Addr::new(169, 254, 0, 0)), 16),
    (IpAddr::V4(Ipv4Addr::new(100, 64, 0, 0)), 10),
    (IpAddr::V4(Ipv4Addr::new(127, 0, 0, 0)), 8),
    (IpAddr::V6(Ipv6Addr::new(0xFC00, 0, 0, 0, 0, 0, 0, 0)), 7),
    (IpAddr::V6(Ipv6Addr::new(0xFE80, 0, 0, 0, 0, 0, 0, 0)), 10),
    (IpAddr::V6(Ipv6Addr::LOCALHOST), 128),
];

fn push_len(v: &mut Vec<u8>, n: usize) {
    if n < 0x80 {
        v.push(n as u8);
    } else {
        let b = n.to_be_bytes();
        let skip = b.iter().take_while(|x| **x == 0).count();
        v.push(0x80 | (b.len() - skip) as u8);
        v.extend_from_slice(&b[skip..]);
    }
}

fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![tag];
    push_len(&mut v, body.len());
    v.extend_from_slice(body);
    v
}

fn seq(parts: &[Vec<u8>]) -> Vec<u8> {
    tlv(0x30, &parts.concat())
}

fn oid(b: &[u8]) -> Vec<u8> {
    tlv(0x06, b)
}

fn uint(b: &[u8]) -> Vec<u8> {
    let skip = b
        .iter()
        .take_while(|x| **x == 0)
        .count()
        .min(b.len().saturating_sub(1));
    let b = &b[skip..];
    let mut body = Vec::with_capacity(b.len() + 1);
    if b.first().is_some_and(|x| x & 0x80 != 0) {
        body.push(0);
    }
    body.extend_from_slice(b);
    tlv(0x02, &body)
}

fn bits(b: &[u8]) -> Vec<u8> {
    let mut body = vec![0];
    body.extend_from_slice(b);
    tlv(0x03, &body)
}

fn time_der(t: OffsetDateTime) -> Vec<u8> {
    let (y, mo, d) = (t.year(), t.month() as u8, t.day());
    let (h, mi, s) = (t.hour(), t.minute(), t.second());
    if (1950..2050).contains(&y) {
        let s = format!("{:02}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z", y % 100);
        tlv(0x17, s.as_bytes())
    } else {
        let s = format!("{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z");
        tlv(0x18, s.as_bytes())
    }
}

fn name(cn: &str) -> Vec<u8> {
    let rdn = |o: &[u8], v: &str| tlv(0x31, &seq(&[oid(o), tlv(0x0C, v.as_bytes())]));
    seq(&[rdn(OID_O, "VAB"), rdn(OID_CN, cn)])
}

fn ext(id: &[u8], critical: bool, value: Vec<u8>) -> Vec<u8> {
    let mut parts = vec![oid(id)];
    if critical {
        parts.push(vec![0x01, 0x01, 0xFF]);
    }
    parts.push(tlv(0x04, &value));
    seq(&parts)
}

fn key_id(public: &[u8]) -> Vec<u8> {
    ring::digest::digest(&ring::digest::SHA256, public).as_ref()[..20].to_vec()
}

fn spki(public: &[u8]) -> Vec<u8> {
    seq(&[seq(&[oid(OID_EC_PUBLIC_KEY), oid(OID_P256)]), bits(public)])
}

fn octets(ip: IpAddr) -> Vec<u8> {
    match ip {
        IpAddr::V4(v4) => v4.octets().to_vec(),
        IpAddr::V6(v6) => v6.octets().to_vec(),
    }
}

fn ip_range(ip: IpAddr, prefix: u8) -> Vec<u8> {
    let mut v = octets(ip);
    for i in 0..v.len() {
        let bits = (usize::from(prefix)).saturating_sub(i * 8).min(8);
        v.push((0xFF00u16 >> bits) as u8);
    }
    v
}

fn in_range(range: &[u8], ip: IpAddr) -> bool {
    let ip = octets(ip);
    range.len() == ip.len() * 2
        && ip
            .iter()
            .enumerate()
            .all(|(i, b)| (b ^ range[i]) & range[ip.len() + i] == 0)
}

#[derive(Default)]
struct Limits {
    dns: Vec<String>,
    ips: Vec<Vec<u8>>,
}

impl Limits {
    fn of(dns: &[String], ips: &[IpAddr]) -> Self {
        let mut l = Limits {
            dns: vec!["localhost".into()],
            ips: PRIVATE.iter().map(|(ip, n)| ip_range(*ip, *n)).collect(),
        };
        for d in dns {
            if !l.allows_dns(d) {
                l.dns.push(d.clone());
            }
        }
        for ip in ips {
            if !l.allows_ip(*ip) {
                l.ips.push(ip_range(*ip, 128));
            }
        }
        l
    }

    fn allows_dns(&self, name: &str) -> bool {
        self.dns.iter().any(|d| {
            name == d
                || name
                    .strip_suffix(d.as_str())
                    .is_some_and(|h| h.ends_with('.'))
        })
    }

    fn allows_ip(&self, ip: IpAddr) -> bool {
        self.ips.iter().any(|r| in_range(r, ip))
    }

    fn der(&self) -> Vec<u8> {
        let mut list = Vec::new();
        for d in &self.dns {
            list.extend(seq(&[tlv(0x82, d.as_bytes())]));
        }
        for r in &self.ips {
            list.extend(seq(&[tlv(0x87, r)]));
        }
        seq(&[tlv(0xA0, &list)])
    }

    fn read(cert: &[u8]) -> Option<Self> {
        let value = extension(cert, OID_NAME_CONSTRAINTS)?;
        let (_, body, _) = next_tlv(&value)?;
        let (_, mut rest, _) = next_tlv(body).filter(|(all, ..)| all[0] == 0xA0)?;
        let mut l = Limits::default();
        while let Some((_, sub, tail)) = next_tlv(rest) {
            rest = tail;
            let (all, v, _) = next_tlv(sub)?;
            match all[0] {
                0x82 => l.dns.push(String::from_utf8_lossy(v).into_owned()),
                0x87 => l.ips.push(v.to_vec()),
                _ => {}
            }
        }
        Some(l)
    }
}

struct Spec<'a> {
    subject: Vec<u8>,
    issuer: Vec<u8>,
    public: &'a [u8],
    issuer_public: &'a [u8],
    days: i64,
    ca: Option<Limits>,
    dns: Vec<String>,
    ips: Vec<IpAddr>,
}

fn build(spec: &Spec, issuer_key: &EcdsaKeyPair, rng: &SystemRandom) -> Result<Vec<u8>> {
    let mut serial = [0u8; 16];
    rng.fill(&mut serial)
        .map_err(|_| anyhow!("không tạo được số ngẫu nhiên"))?;
    serial[0] = (serial[0] & 0x7F) | 0x10;
    let now = OffsetDateTime::now_utc();
    let alg = seq(&[oid(OID_ECDSA_SHA256)]);
    let mut exts = vec![];
    if let Some(limits) = &spec.ca {
        exts.push(ext(
            OID_BASIC_CONSTRAINTS,
            true,
            seq(&[vec![0x01, 0x01, 0xFF], uint(&[0])]),
        ));
        exts.push(ext(OID_KEY_USAGE, true, tlv(0x03, &[0x01, 0x86])));
        if !(limits.dns.is_empty() && limits.ips.is_empty()) {
            exts.push(ext(OID_NAME_CONSTRAINTS, true, limits.der()));
        }
    } else {
        exts.push(ext(OID_BASIC_CONSTRAINTS, true, seq(&[])));
        exts.push(ext(OID_KEY_USAGE, true, tlv(0x03, &[0x07, 0x80])));
        exts.push(ext(OID_EXT_KEY_USAGE, false, seq(&[oid(OID_SERVER_AUTH)])));
        let mut san = Vec::new();
        for d in &spec.dns {
            san.extend(tlv(0x82, d.as_bytes()));
        }
        for ip in &spec.ips {
            san.extend(tlv(0x87, &octets(*ip)));
        }
        exts.push(ext(OID_SAN, false, tlv(0x30, &san)));
        exts.push(ext(
            OID_AKI,
            false,
            seq(&[tlv(0x80, &key_id(spec.issuer_public))]),
        ));
    }
    exts.push(ext(OID_SKI, false, tlv(0x04, &key_id(spec.public))));
    let tbs = seq(&[
        vec![0xA0, 0x03, 0x02, 0x01, 0x02],
        uint(&serial),
        alg.clone(),
        spec.issuer.clone(),
        seq(&[
            time_der(now - Duration::days(1)),
            time_der(now + Duration::days(spec.days)),
        ]),
        spec.subject.clone(),
        spki(spec.public),
        tlv(0xA3, &seq(&exts)),
    ]);
    let sig = issuer_key
        .sign(rng, &tbs)
        .map_err(|_| anyhow!("không ký được chứng chỉ"))?;
    Ok(seq(&[tbs, alg, bits(sig.as_ref())]))
}

fn pem(label: &str, der: &[u8]) -> String {
    let b = B64.encode(der);
    let mut s = format!("-----BEGIN {label}-----\n");
    for chunk in b.as_bytes().chunks(64) {
        s.push_str(std::str::from_utf8(chunk).unwrap_or_default());
        s.push('\n');
    }
    s.push_str(&format!("-----END {label}-----\n"));
    s
}

fn pem_blocks(text: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut label: Option<String> = None;
    let mut body = String::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(l) = line
            .strip_prefix("-----BEGIN ")
            .and_then(|l| l.strip_suffix("-----"))
        {
            label = Some(l.to_owned());
            body.clear();
        } else if line.starts_with("-----END ") {
            if let Some(l) = label.take()
                && let Ok(der) = B64.decode(body.as_bytes())
            {
                out.push((l, der));
            }
        } else if label.is_some() {
            body.push_str(line);
        }
    }
    out
}

fn next_tlv(d: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let first = *d.get(1)?;
    let (len, head) = if first < 0x80 {
        (first as usize, 2)
    } else {
        let n = (first & 0x7F) as usize;
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | *d.get(2 + i)? as usize;
        }
        (len, 2 + n)
    };
    let end = head.checked_add(len)?;
    (end <= d.len()).then(|| (&d[..end], &d[head..end], &d[end..]))
}

fn subject_of(cert: &[u8]) -> Option<Vec<u8>> {
    let (_, c, _) = next_tlv(cert)?;
    let (_, tbs, _) = next_tlv(c)?;
    let mut rest = tbs;
    if rest.first() == Some(&0xA0) {
        rest = next_tlv(rest)?.2;
    }
    for _ in 0..4 {
        rest = next_tlv(rest)?.2;
    }
    Some(next_tlv(rest)?.0.to_vec())
}

fn extension(cert: &[u8], id: &[u8]) -> Option<Vec<u8>> {
    let (_, c, _) = next_tlv(cert)?;
    let (_, mut rest, _) = next_tlv(c)?;
    let exts = loop {
        let (all, body, tail) = next_tlv(rest)?;
        if all[0] == 0xA3 {
            break body;
        }
        rest = tail;
    };
    let (_, mut list, _) = next_tlv(exts)?;
    while let Some((_, e, tail)) = next_tlv(list) {
        list = tail;
        let (_, found, mut value) = next_tlv(e)?;
        if found == id {
            if value.first() == Some(&0x01) {
                value = next_tlv(value)?.2;
            }
            return Some(next_tlv(value)?.1.to_vec());
        }
    }
    None
}

pub fn fingerprint(der: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, der)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn write(path: &Path, text: &str) -> Result<()> {
    std::fs::write(path, text).with_context(|| format!("không ghi được {}", path.display()))
}

pub fn write_secret(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(path)?;
    #[cfg(unix)]
    f.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    f.write_all(text.as_bytes())
}

fn write_key(path: &Path, text: &str) -> Result<()> {
    write_secret(path, text).with_context(|| format!("không ghi được {}", path.display()))
}

#[cfg(unix)]
fn close_to_others(dir: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &Path| std::fs::metadata(p).map(|m| m.permissions().mode());
    let open_dir = mode(dir).is_ok_and(|m| m & 0o077 != 0);
    let ca_key = dir.join("vab-ca.key");
    let exposed = open_dir && mode(&ca_key).is_ok_and(|m| m & 0o077 != 0);
    let keys = ["vab-ca.key", "server.key", "custom.key"].map(|f| (dir.join(f), 0o600));
    for (p, m) in std::iter::once((dir.to_owned(), 0o700)).chain(keys) {
        if mode(&p).is_ok_and(|now| now & 0o077 != 0)
            && let Err(e) = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(m))
        {
            tracing::warn!("không siết được quyền {}: {e}", p.display());
        }
    }
    exposed
}

#[cfg(not(unix))]
fn close_to_others(_dir: &Path) -> bool {
    false
}

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn acceptor(
    chain: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
) -> Result<TlsAcceptor> {
    let mut cfg = rustls::ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .context("chứng chỉ hoặc khóa không dùng được")?;
    cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(cfg)))
}

fn custom(dir: &Path) -> Result<Option<Tls>> {
    let (c, k) = (dir.join("custom.crt"), dir.join("custom.key"));
    if !c.exists() || !k.exists() {
        return Ok(None);
    }
    let chain: Vec<CertificateDer<'static>> = pem_blocks(&std::fs::read_to_string(&c)?)
        .into_iter()
        .filter(|(l, _)| l == "CERTIFICATE")
        .map(|(_, d)| CertificateDer::from(d))
        .collect();
    let first = chain
        .first()
        .context("tls/custom.crt không có chứng chỉ nào")?
        .to_vec();
    let key = pem_blocks(&std::fs::read_to_string(&k)?)
        .into_iter()
        .find_map(|(l, d)| match l.as_str() {
            "PRIVATE KEY" => Some(PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(d))),
            "EC PRIVATE KEY" => Some(PrivateKeyDer::Sec1(PrivateSec1KeyDer::from(d))),
            "RSA PRIVATE KEY" => Some(PrivateKeyDer::Pkcs1(PrivatePkcs1KeyDer::from(d))),
            _ => None,
        })
        .context("tls/custom.key không có khóa riêng dạng PEM")?;
    Ok(Some(Tls {
        acceptor: acceptor(chain, key)?,
        ca_der: None,
        fingerprint: fingerprint(&first),
        left_out: Vec::new(),
        notes: Vec::new(),
    }))
}

fn load_key(path: &Path, rng: &SystemRandom) -> Result<(Vec<u8>, EcdsaKeyPair)> {
    let text = std::fs::read_to_string(path)?;
    let der = pem_blocks(&text)
        .into_iter()
        .find(|(l, _)| l == "PRIVATE KEY")
        .map(|(_, d)| d)
        .context("khóa không đúng dạng")?;
    let kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &der, rng)
        .map_err(|_| anyhow!("khóa không đúng dạng"))?;
    Ok((der, kp))
}

fn new_key(rng: &SystemRandom) -> Result<(Vec<u8>, EcdsaKeyPair)> {
    let doc = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, rng)
        .map_err(|_| anyhow!("không tạo được khóa"))?;
    let der = doc.as_ref().to_vec();
    let kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &der, rng)
        .map_err(|_| anyhow!("không tạo được khóa"))?;
    Ok((der, kp))
}

fn ca(dir: &Path, limits: Limits, rng: &SystemRandom) -> Result<(Vec<u8>, EcdsaKeyPair)> {
    let (c, k) = (dir.join("vab-ca.crt"), dir.join("vab-ca.key"));
    if c.exists() && k.exists() {
        let cert = pem_blocks(&std::fs::read_to_string(&c)?)
            .into_iter()
            .find(|(l, _)| l == "CERTIFICATE")
            .map(|(_, d)| d);
        if let (Some(cert), Ok((_, kp))) = (cert, load_key(&k, rng))
            && subject_of(&cert).is_some()
        {
            return Ok((cert, kp));
        }
        bail!(
            "tls/vab-ca.crt hoặc tls/vab-ca.key bị hỏng; xóa cả hai để VAB tạo lại (máy khác phải cài lại chứng chỉ)"
        );
    }
    let (der, kp) = new_key(rng)?;
    let mut tag = [0u8; 4];
    rng.fill(&mut tag)
        .map_err(|_| anyhow!("không tạo được số ngẫu nhiên"))?;
    let host = host_name().unwrap_or_else(|| "may-chu".into());
    let cn = format!(
        "VAB {host} {:02X}{:02X}{:02X}{:02X}",
        tag[0], tag[1], tag[2], tag[3]
    );
    let subject = name(&cn);
    let public = kp.public_key().as_ref().to_vec();
    let cert = build(
        &Spec {
            subject: subject.clone(),
            issuer: subject,
            public: &public,
            issuer_public: &public,
            days: 3650,
            ca: Some(limits),
            dns: vec![],
            ips: vec![],
        },
        &kp,
        rng,
    )?;
    write_key(&k, &pem("PRIVATE KEY", &der))?;
    write(&c, &pem("CERTIFICATE", &cert))?;
    Ok((cert, kp))
}

pub fn host_name() -> Option<String> {
    let raw = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())?;
    let h: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '.')
        .collect::<String>()
        .to_ascii_lowercase();
    (!h.is_empty() && h.len() <= 63).then_some(h)
}

pub fn load_or_create(root: &Path, dns: &[String], ips: &[IpAddr]) -> Result<Tls> {
    let dir = root.join("tls");
    std::fs::create_dir_all(&dir).context("không tạo được thư mục tls")?;
    let exposed = close_to_others(&dir);
    if let Some(t) = custom(&dir)? {
        return Ok(t);
    }
    let rng = SystemRandom::new();
    let (ca_der, ca_kp) = ca(&dir, Limits::of(dns, ips), &rng)?;
    let limits = Limits::read(&ca_der);
    let mut notes = Vec::new();
    if exposed || limits.is_none() {
        notes.push(
            "Nên thay chứng chỉ gốc của máy chủ này: bản VAB trước để tài khoản khác trên máy đọc được khóa riêng, hoặc không giới hạn tên mà chứng chỉ được ký. Dừng VAB, xóa tls/vab-ca.crt và tls/vab-ca.key, mở lại VAB, rồi gỡ chứng chỉ cũ và cài chứng chỉ mới trên các máy khác."
                .to_owned(),
        );
    }
    let issuer = subject_of(&ca_der).context("chứng chỉ gốc hỏng")?;
    let (leaf_key, leaf_kp) = new_key(&rng)?;
    let allowed = |ok: bool| limits.is_none() || ok;
    let in_limits = limits.as_ref();
    let (mut dns, no_dns): (Vec<String>, Vec<String>) = dns
        .iter()
        .cloned()
        .partition(|d| allowed(in_limits.is_some_and(|l| l.allows_dns(d))));
    let (mut ips, no_ips): (Vec<IpAddr>, Vec<IpAddr>) = ips
        .iter()
        .partition(|ip| allowed(in_limits.is_some_and(|l| l.allows_ip(**ip))));
    let left_out: Vec<String> = no_dns
        .into_iter()
        .chain(no_ips.iter().map(IpAddr::to_string))
        .collect();
    if !left_out.is_empty() {
        notes.push(format!(
            "Chứng chỉ gốc của máy chủ không gồm {}: máy khác mở VAB bằng địa chỉ này sẽ bị trình duyệt cảnh báo. Hãy dùng địa chỉ khác, hoặc thay chứng chỉ gốc: dừng VAB, xóa tls/vab-ca.crt và tls/vab-ca.key, mở lại VAB, rồi cài chứng chỉ mới trên các máy khác.",
            left_out.join(", ")
        ));
    }
    dns.push("localhost".into());
    dns.sort();
    dns.dedup();
    ips.extend([
        IpAddr::from([127, 0, 0, 1]),
        IpAddr::from([0u16, 0, 0, 0, 0, 0, 0, 1]),
    ]);
    ips.sort();
    ips.dedup();
    let cn = dns
        .iter()
        .find(|d| *d != "localhost")
        .cloned()
        .unwrap_or_else(|| "localhost".into());
    let leaf = build(
        &Spec {
            subject: name(&cn),
            issuer,
            public: leaf_kp.public_key().as_ref(),
            issuer_public: ca_kp.public_key().as_ref(),
            days: 397,
            ca: None,
            dns,
            ips,
        },
        &ca_kp,
        &rng,
    )?;
    write(
        &dir.join("server.crt"),
        &format!(
            "{}{}",
            pem("CERTIFICATE", &leaf),
            pem("CERTIFICATE", &ca_der)
        ),
    )?;
    write_key(&dir.join("server.key"), &pem("PRIVATE KEY", &leaf_key))?;
    let chain = vec![
        CertificateDer::from(leaf),
        CertificateDer::from(ca_der.clone()),
    ];
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key));
    Ok(Tls {
        acceptor: acceptor(chain, key)?,
        fingerprint: fingerprint(&ca_der),
        ca_der: Some(ca_der),
        left_out,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::ServerName;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("vab-tls-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    async fn handshake(tls: &Tls, ca: &[u8], server_name: &str) -> Result<()> {
        let mut roots = rustls::RootCertStore::empty();
        roots.add(CertificateDer::from(ca.to_vec()))?;
        let client = rustls::ClientConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(client));
        let (c, s) = tokio::io::duplex(64 * 1024);
        let name = ServerName::try_from(server_name)?.to_owned();
        let acceptor = tls.acceptor.clone();
        let (a, b) = tokio::join!(acceptor.accept(s), connector.connect(name, c));
        b?;
        a?;
        Ok(())
    }

    #[tokio::test]
    async fn the_server_certificate_is_trusted_through_the_vab_root() {
        let root = tmp("ok");
        let ip: IpAddr = "192.168.1.10".parse().unwrap();
        let tls = load_or_create(&root, &["ketoan-pc".into()], &[ip]).unwrap();
        let ca = tls.ca_der.clone().unwrap();
        assert_eq!(fingerprint(&ca), tls.fingerprint);
        handshake(&tls, &ca, "192.168.1.10").await.unwrap();
        handshake(&tls, &ca, "ketoan-pc").await.unwrap();
        handshake(&tls, &ca, "localhost").await.unwrap();
        handshake(&tls, &ca, "127.0.0.1").await.unwrap();
        assert!(
            handshake(&tls, &ca, "192.168.1.11").await.is_err(),
            "another address must not match"
        );
        let ip2: IpAddr = "10.0.0.7".parse().unwrap();
        let again = load_or_create(&root, &[], &[ip2]).unwrap();
        assert_eq!(again.ca_der.as_deref(), Some(ca.as_slice()));
        handshake(&again, &ca, "10.0.0.7").await.unwrap();
        let other_root = tmp("other");
        let other = load_or_create(&other_root, &[], &[ip2]).unwrap();
        assert!(
            handshake(&again, other.ca_der.as_ref().unwrap(), "10.0.0.7")
                .await
                .is_err()
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other_root);
    }

    #[tokio::test]
    async fn a_certificate_of_the_organisation_wins() {
        let root = tmp("custom");
        let made = load_or_create(&root, &["vab.congty.vn".into()], &[]).unwrap();
        let dir = root.join("tls");
        std::fs::copy(dir.join("server.crt"), dir.join("custom.crt")).unwrap();
        std::fs::copy(dir.join("server.key"), dir.join("custom.key")).unwrap();
        let tls = load_or_create(&root, &[], &[]).unwrap();
        assert!(tls.ca_der.is_none());
        handshake(&tls, made.ca_der.as_ref().unwrap(), "vab.congty.vn")
            .await
            .unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    fn forged(root: &Path, dns: &[&str], ips: &[IpAddr]) -> Tls {
        let rng = SystemRandom::new();
        let (ca_der, ca_kp) = ca(&root.join("tls"), Limits::default(), &rng).unwrap();
        let (key, kp) = new_key(&rng).unwrap();
        let leaf = build(
            &Spec {
                subject: name("x"),
                issuer: subject_of(&ca_der).unwrap(),
                public: kp.public_key().as_ref(),
                issuer_public: ca_kp.public_key().as_ref(),
                days: 30,
                ca: None,
                dns: dns.iter().map(|d| (*d).to_owned()).collect(),
                ips: ips.to_vec(),
            },
            &ca_kp,
            &rng,
        )
        .unwrap();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key));
        Tls {
            acceptor: acceptor(vec![CertificateDer::from(leaf)], key).unwrap(),
            ca_der: Some(ca_der),
            fingerprint: String::new(),
            left_out: Vec::new(),
            notes: Vec::new(),
        }
    }

    #[tokio::test]
    async fn sec_013_the_root_signs_only_for_this_server_and_private_networks() {
        let root = tmp("limits");
        let public: IpAddr = "203.0.113.5".parse().unwrap();
        let made = load_or_create(&root, &["ketoan-pc".into()], &[public]).unwrap();
        let ca = made.ca_der.clone().unwrap();
        assert!(made.notes.is_empty() && made.left_out.is_empty());
        for ok in ["ketoan-pc", "a.ketoan-pc", "localhost"] {
            handshake(&forged(&root, &[ok], &[]), &ca, ok)
                .await
                .unwrap();
        }
        for bad in ["www.vietcombank.com.vn", "xketoan-pc", "ketoan-pc.evil.vn"] {
            assert!(
                handshake(&forged(&root, &[bad], &[]), &ca, bad)
                    .await
                    .is_err(),
                "{bad}"
            );
        }
        for (ip, ok) in [
            ("10.1.2.3", true),
            ("172.31.0.1", true),
            ("172.32.0.1", false),
            ("192.168.255.1", true),
            ("fd00::1", true),
            ("203.0.113.5", true),
            ("203.0.113.6", false),
            ("8.8.8.8", false),
            ("2001:4860:4860::8888", false),
        ] {
            let t = forged(&root, &[], &[ip.parse().unwrap()]);
            assert_eq!(handshake(&t, &ca, ip).await.is_ok(), ok, "{ip}");
        }
        let ip: IpAddr = "192.168.1.10".parse().unwrap();
        let other: IpAddr = "198.51.100.1".parse().unwrap();
        let again = load_or_create(&root, &["vab.congty.vn".into()], &[ip, other]).unwrap();
        assert_eq!(again.left_out, ["vab.congty.vn", "198.51.100.1"]);
        assert!(
            again.notes[0].contains("vab.congty.vn"),
            "{:?}",
            again.notes
        );
        handshake(&again, &ca, "192.168.1.10").await.unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn sec_013_an_unlimited_root_keeps_working_with_a_notice() {
        let (root, rng) = (tmp("old"), SystemRandom::new());
        let dir = root.join("tls");
        std::fs::create_dir_all(&dir).unwrap();
        let (der, kp) = new_key(&rng).unwrap();
        let public = kp.public_key().as_ref().to_vec();
        let old = build(
            &Spec {
                subject: name("VAB cu"),
                issuer: name("VAB cu"),
                public: &public,
                issuer_public: &public,
                days: 3650,
                ca: Some(Limits::default()),
                dns: vec![],
                ips: vec![],
            },
            &kp,
            &rng,
        )
        .unwrap();
        write_key(&dir.join("vab-ca.key"), &pem("PRIVATE KEY", &der)).unwrap();
        write(&dir.join("vab-ca.crt"), &pem("CERTIFICATE", &old)).unwrap();
        let tls = load_or_create(&root, &["vab.congty.vn".into()], &[]).unwrap();
        assert_eq!(tls.ca_der.as_deref(), Some(old.as_slice()));
        assert!(tls.left_out.is_empty());
        assert!(tls.notes[0].contains("Nên thay chứng chỉ gốc"));
        handshake(&tls, &old, "vab.congty.vn").await.unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn der_lengths_and_integers() {
        assert_eq!(
            ip_range("172.16.0.0".parse().unwrap(), 12),
            [172, 16, 0, 0, 255, 240, 0, 0]
        );
        assert_eq!(tlv(0x04, &[0; 3]), vec![0x04, 3, 0, 0, 0]);
        assert_eq!(&tlv(0x04, &[0; 200])[..3], &[0x04, 0x81, 200]);
        assert_eq!(&tlv(0x04, &[0; 300])[..4], &[0x04, 0x82, 0x01, 0x2C]);
        assert_eq!(uint(&[0x80]), vec![0x02, 2, 0, 0x80]);
        assert_eq!(uint(&[0, 0, 5]), vec![0x02, 1, 5]);
        let blocks = pem_blocks(&pem("CERTIFICATE", &[1, 2, 3]));
        assert_eq!(blocks, vec![("CERTIFICATE".to_owned(), vec![1, 2, 3])]);
    }
}
