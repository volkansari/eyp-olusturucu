//! ASN.1 (DER/BER) yardımcıları, X.509 sertifikasından gerekli alanların
//! okunması ve tümleşik (attached) CAdES-BES imzasının oluşturulması.
//!
//! Özel anahtar hiçbir zaman bu koda girmez: imzalanacak öznitelikler
//! hazırlanır, imza değeri dışarıdan (token) alınır ve CMS yapısı kurulur.

use crate::model::Sonuc;
use chrono::Utc;
use sha2::{Digest, Sha256};

// ---------------------------------------------------------------- DER yazma

pub fn tlv(etiket: u8, icerik: &[u8]) -> Vec<u8> {
    let mut v = vec![etiket];
    let n = icerik.len();
    if n < 0x80 {
        v.push(n as u8);
    } else {
        let bayt: Vec<u8> = n.to_be_bytes().iter().copied().skip_while(|b| *b == 0).collect();
        v.push(0x80 | bayt.len() as u8);
        v.extend(bayt);
    }
    v.extend_from_slice(icerik);
    v
}

pub fn dizi(etiket: u8, parcalar: &[&[u8]]) -> Vec<u8> {
    tlv(etiket, &parcalar.concat())
}

fn seq(parcalar: &[&[u8]]) -> Vec<u8> {
    dizi(0x30, parcalar)
}

/// DER "SET OF": elemanlar kodlanmış baytlarına göre sıralanır.
fn set_of(etiket: u8, mut elemanlar: Vec<Vec<u8>>) -> Vec<u8> {
    elemanlar.sort();
    tlv(etiket, &elemanlar.concat())
}

pub fn oid(noktali: &str) -> Vec<u8> {
    let s: Vec<u64> = noktali.split('.').map(|x| x.parse().unwrap()).collect();
    let mut v = vec![(s[0] * 40 + s[1]) as u8];
    for &n in &s[2..] {
        let mut grup = vec![(n & 0x7F) as u8];
        let mut k = n >> 7;
        while k > 0 {
            grup.push((k & 0x7F) as u8 | 0x80);
            k >>= 7;
        }
        grup.reverse();
        v.extend(grup);
    }
    tlv(0x06, &v)
}

/// İşaretsiz büyük tam sayı (big-endian baytlar) -> DER INTEGER
fn tamsayi(bayt: &[u8]) -> Vec<u8> {
    let mut b: Vec<u8> = bayt.iter().copied().skip_while(|x| *x == 0).collect();
    if b.is_empty() || b[0] & 0x80 != 0 {
        b.insert(0, 0);
    }
    tlv(0x02, &b)
}

// ---------------------------------------------------------------- BER okuma

#[derive(Clone, Copy)]
pub struct Tlv {
    pub etiket: u8,
    /// TLV başlığının başladığı konum
    pub bas0: usize,
    pub bas: usize,
    pub son: usize,
    pub sonraki: usize,
}

pub fn oku(b: &[u8], mut p: usize) -> Option<Tlv> {
    let bas0 = p;
    let etiket = *b.get(p)?;
    if etiket & 0x1F == 0x1F {
        return None; // çok baytlı etiket beklenmiyor
    }
    p += 1;
    let mut n = *b.get(p)? as usize;
    p += 1;
    if n == 0x80 {
        // belirsiz uzunluk: 00 00 ile biter
        let mut q = p;
        while b.get(q..q + 2)? != [0, 0] {
            q = oku(b, q)?.sonraki;
        }
        return Some(Tlv { etiket, bas0, bas: p, son: q, sonraki: q + 2 });
    }
    if n & 0x80 != 0 {
        let k = n & 0x7F;
        if k > 8 {
            return None;
        }
        n = 0;
        for x in b.get(p..p + k)? {
            n = n.checked_mul(256)? + *x as usize;
        }
        p += k;
    }
    let son = p.checked_add(n)?;
    if son > b.len() {
        return None;
    }
    Some(Tlv { etiket, bas0, bas: p, son, sonraki: son })
}

pub fn cocuklar(b: &[u8], ust: Tlv) -> Option<Vec<Tlv>> {
    let (mut p, mut v) = (ust.bas, vec![]);
    while p < ust.son {
        let t = oku(b, p)?;
        p = t.sonraki;
        v.push(t);
    }
    Some(v)
}

fn oktet(b: &[u8], t: Tlv) -> Option<Vec<u8>> {
    if t.etiket & 0x20 != 0 {
        // parçalı (constructed) OCTET STRING
        let mut v = vec![];
        for c in cocuklar(b, t)? {
            v.extend(oktet(b, c)?);
        }
        Some(v)
    } else {
        Some(b[t.bas..t.son].to_vec())
    }
}

/// Tümleşik CMS SignedData içindeki imzalanan veriyi döndürür.
/// Dosya CMS değilse ya da içerik taşımıyorsa (ayrık imza) None döner.
pub fn cms_icerigi(imz: &[u8]) -> Option<Vec<u8>> {
    let ci = cocuklar(imz, oku(imz, 0)?)?;
    let signed_data = oid("1.2.840.113549.1.7.2");
    if imz.get(ci.first()?.bas0..ci.first()?.sonraki)? != signed_data.as_slice() {
        return None;
    }
    let sd = cocuklar(imz, oku(imz, ci.get(1)?.bas)?)?;
    let eci = cocuklar(imz, *sd.get(2)?)?;
    oktet(imz, oku(imz, eci.get(1)?.bas)?)
}

// ---------------------------------------------------------------- Sertifika

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AnahtarTuru {
    Rsa,
    Ec,
}

#[derive(Clone)]
pub struct Sertifika {
    pub der: Vec<u8>,
    seri: Vec<u8>,
    yayinci: Vec<u8>,
    pub ozne_adi: String,
    pub yayinci_adi: String,
    pub bitis: String,
    pub anahtar: AnahtarTuru,
}

fn ortak_ad(b: &[u8], ad: Tlv) -> Option<String> {
    let cn = oid("2.5.4.3");
    for rdn in cocuklar(b, ad)? {
        for atv in cocuklar(b, rdn)? {
            let c = cocuklar(b, atv)?;
            if b[c.first()?.bas0..c.first()?.sonraki] == cn[..] {
                let d = c.get(1)?;
                let ham = &b[d.bas..d.son];
                return Some(if d.etiket == 0x1E {
                    let u: Vec<u16> = ham.chunks(2).map(|x| u16::from_be_bytes([x[0], *x.get(1).unwrap_or(&0)])).collect();
                    String::from_utf16_lossy(&u)
                } else {
                    String::from_utf8_lossy(ham).into_owned()
                });
            }
        }
    }
    None
}

pub fn sertifika_coz(der: &[u8]) -> Sonuc<Sertifika> {
    let coz = || -> Option<Sertifika> {
        let ust = cocuklar(der, oku(der, 0)?)?;
        let tbs = cocuklar(der, *ust.first()?)?;
        let k = if tbs.first()?.etiket == 0xA0 { 1 } else { 0 };
        let (seri, yayinci, gecerlilik, ozne, spki) =
            (tbs.get(k)?, tbs.get(k + 2)?, tbs.get(k + 3)?, tbs.get(k + 4)?, tbs.get(k + 5)?);
        let alg = cocuklar(der, *cocuklar(der, *spki)?.first()?)?;
        let alg_oid = &der[alg.first()?.bas0..alg.first()?.sonraki];
        let anahtar = if alg_oid == oid("1.2.840.113549.1.1.1") {
            AnahtarTuru::Rsa
        } else if alg_oid == oid("1.2.840.10045.2.1") {
            AnahtarTuru::Ec
        } else {
            return None;
        };
        let bitis = cocuklar(der, *gecerlilik)?.get(1).map(|t| {
            let s = String::from_utf8_lossy(&der[t.bas..t.son]).into_owned();
            let s = if t.etiket == 0x17 { format!("20{s}") } else { s };
            if s.len() >= 8 { format!("{}.{}.{}", &s[6..8], &s[4..6], &s[0..4]) } else { s }
        })?;
        Some(Sertifika {
            der: der[..oku(der, 0)?.sonraki].to_vec(),
            seri: der[seri.bas0..seri.sonraki].to_vec(),
            yayinci: der[yayinci.bas0..yayinci.sonraki].to_vec(),
            ozne_adi: ortak_ad(der, *ozne).unwrap_or_else(|| "(adsız)".into()),
            yayinci_adi: ortak_ad(der, *yayinci).unwrap_or_default(),
            bitis,
            anahtar,
        })
    };
    coz().ok_or_else(|| "Sertifika çözümlenemedi (RSA veya EC anahtarlı X.509 bekleniyor).".to_string())
}

// ---------------------------------------------------------------- CAdES-BES

const OID_SHA256: &str = "2.16.840.1.101.3.4.2.1";
const OID_VERI: &str = "1.2.840.113549.1.7.1";

fn oznitelik(oid_: &str, deger: Vec<u8>) -> Vec<u8> {
    seq(&[&oid(oid_), &tlv(0x31, &deger)])
}

/// SHA-256 özeti için PKCS#1 v1.5 DigestInfo (CKM_RSA_PKCS ile imzalanır).
pub fn digest_info_sha256(veri: &[u8]) -> Vec<u8> {
    let alg = seq(&[&oid(OID_SHA256), &[0x05, 0x00]]);
    seq(&[&alg, &tlv(0x04, &Sha256::digest(veri))])
}

/// `icerik` için tümleşik CAdES-BES (CMS SignedData) üretir.
///
/// `imzala`, imzalanacak özniteliklerin DER kodunu alır ve ham imza değerini
/// döndürür: RSA için PKCS#1 v1.5 imzası (SHA-256), EC için r||s.
pub fn cades_bes(
    icerik: &[u8],
    sertifika: &Sertifika,
    imzala: &mut dyn FnMut(&[u8]) -> Sonuc<Vec<u8>>,
) -> Sonuc<Vec<u8>> {
    let sha256 = seq(&[&oid(OID_SHA256)]);

    // ESS signing-certificate-v2: imzayı sertifikaya bağlar (CAdES-BES zorunlu özniteliği)
    let yayinci_seri = seq(&[&seq(&[&tlv(0xA4, &sertifika.yayinci)]), &sertifika.seri]);
    let ess = seq(&[&seq(&[&seq(&[&tlv(0x04, &Sha256::digest(&sertifika.der)), &yayinci_seri])])]);
    let zaman = tlv(0x17, Utc::now().format("%y%m%d%H%M%SZ").to_string().as_bytes());

    let oznitelikler = vec![
        oznitelik("1.2.840.113549.1.9.3", oid(OID_VERI)),                      // contentType
        oznitelik("1.2.840.113549.1.9.5", zaman),                              // signingTime
        oznitelik("1.2.840.113549.1.9.4", tlv(0x04, &Sha256::digest(icerik))), // messageDigest
        oznitelik("1.2.840.113549.1.9.16.2.47", ess),                          // signingCertificateV2
    ];
    // İmza, özniteliklerin SET (0x31) etiketiyle kodlanmış hâli üzerinden atılır;
    // SignerInfo içine ise [0] IMPLICIT (0xA0) etiketiyle yazılır.
    let imzalanacak = set_of(0x31, oznitelikler);
    let ham = imzala(&imzalanacak)?;
    let mut imzali_oznitelikler = imzalanacak.clone();
    imzali_oznitelikler[0] = 0xA0;

    let (imza_alg, imza) = match sertifika.anahtar {
        AnahtarTuru::Rsa => (seq(&[&oid("1.2.840.113549.1.1.11"), &[0x05, 0x00]]), ham),
        AnahtarTuru::Ec => {
            if ham.is_empty() || ham.len() % 2 != 0 {
                return Err("Token'dan beklenmeyen biçimde ECDSA imzası döndü.".into());
            }
            let (r, s) = ham.split_at(ham.len() / 2);
            (seq(&[&oid("1.2.840.10045.4.3.2")]), seq(&[&tamsayi(r), &tamsayi(s)]))
        }
    };

    let imzaci = seq(&[
        &[0x02, 0x01, 0x01],
        &seq(&[&sertifika.yayinci, &sertifika.seri]),
        &sha256,
        &imzali_oznitelikler,
        &imza_alg,
        &tlv(0x04, &imza),
    ]);
    let signed_data = seq(&[
        &[0x02, 0x01, 0x01],
        &tlv(0x31, &sha256),
        &seq(&[&oid(OID_VERI), &tlv(0xA0, &tlv(0x04, icerik))]),
        &tlv(0xA0, &sertifika.der),
        &tlv(0x31, &imzaci),
    ]);
    Ok(seq(&[&oid("1.2.840.113549.1.7.2"), &tlv(0xA0, &signed_data)]))
}
