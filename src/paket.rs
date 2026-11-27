//! e-Yazışma Paketinin (OPC/ZIP) oluşturulması ve yapısal doğrulaması.

use crate::cades::cms_icerigi;
use crate::model::*;
use crate::xml::{self, HazirEk};
use sha2::{Digest, Sha256, Sha384, Sha512};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

const ILISKI: &str = "http://eyazisma.dpt/iliskiler/";
const ILISKI_CORE: &str = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const P_USTVERI: &str = "/Ustveri/Ustveri.xml";
const P_NIHAI_USTVERI: &str = "/NihaiUstveri/NihaiUstveri.xml";
const P_PAKET_OZETI: &str = "/PaketOzeti/PaketOzeti.xml";
const P_NIHAI_OZET: &str = "/NihaiOzet/NihaiOzet.xml";
const P_IMZA: &str = "/Imzalar/ImzaCades.imz";
const P_MUHUR: &str = "/Muhur/MuhurCades.imz";
const CT_XML: &str = "application/xml";
const CT_CORE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
const CT_IMZA: &str = "application/octet-stream";

/// Verilen bileşeni imzalayıp tümleşik CAdES (.imz) içeriğini döndüren taraf.
pub trait Imzaci {
    fn imzala(&mut self, veri: &[u8]) -> Sonuc<Vec<u8>>;
}

pub struct Sonuclar {
    pub belge_id: String,
    pub eyp: Vec<u8>,
    pub uyarilar: Vec<String>,
}

/// Dosya adını OPC "Part URI" kurallarına uygun, boşluksuz ve ASCII bir ada çevirir.
pub fn parca_adi(dosya_adi: &str) -> Sonuc<String> {
    let mut ad = String::new();
    for c in dosya_adi.chars() {
        let k = match c {
            'ı' | 'İ' => if c == 'ı' { 'i' } else { 'I' },
            'ğ' => 'g', 'Ğ' => 'G', 'ü' => 'u', 'Ü' => 'U', 'ş' => 's', 'Ş' => 'S',
            'ö' => 'o', 'Ö' => 'O', 'ç' => 'c', 'Ç' => 'C',
            c if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') => c,
            _ => '_',
        };
        if !(k == '_' && ad.ends_with('_')) {
            ad.push(k);
        }
    }
    let ad = ad.trim_matches(|c| c == '.' || c == '_').to_string();
    match ad.rsplit_once('.') {
        Some((govde, uzanti)) if !govde.is_empty() && !uzanti.is_empty() => Ok(ad),
        _ => Err(format!("'{dosya_adi}': dosya adında uzantı bulunmalıdır.")),
    }
}

fn mime(ad: &str) -> &'static str {
    match ad.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "xml" => "application/xml",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "tif" | "tiff" => "image/tiff",
        "zip" => "application/zip",
        "eyp" => "application/eyazisma",
        _ => "application/octet-stream",
    }
}

fn dosya_oku(kok: &Path, yol: &str, alan: &str) -> Sonuc<(PathBuf, Vec<u8>)> {
    let y = if Path::new(yol).is_absolute() { PathBuf::from(yol) } else { kok.join(yol) };
    let veri = std::fs::read(&y).map_err(|e| format!("{alan}: {} okunamadı ({e}).", y.display()))?;
    Ok((y, veri))
}

fn imza_denetle(imz: &[u8], beklenen: &[u8], ad: &str, bilesen: &str) -> Sonuc<()> {
    match cms_icerigi(imz) {
        None => Err(format!("{ad}: tümleşik (attached) bir CAdES/CMS imzası değil.")),
        Some(i) if i != beklenen => Err(format!("{ad}: imzanın içindeki veri {bilesen} ile aynı değil.")),
        _ => Ok(()),
    }
}

/// Paketi oluşturur. `kok`, göreli dosya yollarının çözüleceği klasördür.
/// Önce `imza` Paket Özetini, ardından `muhur` Nihai Özeti imzalar.
pub fn olustur(
    b: &Belge,
    kok: &Path,
    imza: &mut dyn Imzaci,
    muhur: &mut dyn Imzaci,
    gunluk: &mut dyn FnMut(&str),
) -> Sonuc<Sonuclar> {
    let mut uyarilar = vec![];
    // K.62, K.80: her paket için yeni ve büyük harfli bir Id
    let belge_id = if b.belge_id.trim().is_empty() { crate::yeni_id() } else { b.belge_id.trim().to_uppercase() };
    if !xml::guid_mi(&belge_id) {
        return Err("Belge Id geçerli bir GUID olmalıdır.".into());
    }

    // (parça adı, içerik, içerik türü)
    let mut parcalar: Vec<(String, Vec<u8>, String)> = vec![];

    // --- Üst yazı
    if b.ust_yazi.trim().is_empty() {
        return Err("Üst yazı (PDF) seçilmelidir.".into());
    }
    let (yol, veri) = dosya_oku(kok, &b.ust_yazi, "Üst yazı")?;
    let uzanti_pdf = yol.extension().map(|e| e.eq_ignore_ascii_case("pdf")).unwrap_or(false);
    if !veri.starts_with(b"%PDF-") || !uzanti_pdf {
        return Err("Üst yazı PDF biçiminde olmalıdır (Rehber bölüm 11: PDF/A).".into());
    }
    if !veri.windows(6).any(|w| w == b"pdfaid") {
        uyarilar.push("Üst yazıda PDF/A işareti bulunamadı. Rehber PDF/A-1 (ISO 19005-1) biçimini zorunlu tutar.".to_string());
    }
    let ust_yazi_adi = parca_adi(&yol.file_name().unwrap_or_default().to_string_lossy())?;
    let p_ust_yazi = format!("/UstYazi/{ust_yazi_adi}");
    parcalar.push((p_ust_yazi.clone(), veri, "application/pdf".into()));

    // --- Ekler
    let mut hazir: Vec<HazirEk> = vec![];
    let mut ek_iliskileri = vec![]; // (parça, id, imzalı mı)
    let mut idler = vec![belge_id.clone()];
    for (i, ek) in b.ekler.iter().enumerate() {
        let alan = format!("{}. ek", i + 1);
        let id = if ek.id.trim().is_empty() { crate::yeni_id() } else { ek.id.trim().to_uppercase() };
        if !xml::guid_mi(&id) || idler.contains(&id) {
            return Err(format!("{alan}: Id geçerli ve paket içinde tekil bir GUID olmalıdır (K.61)."));
        }
        idler.push(id.clone());
        let mut h = HazirEk { ek, id: id.clone(), sira_no: i + 1, dosya_adi: String::new(), mime: String::new(), ozet: None };
        match ek.tur.as_str() {
            "DED" => {
                if ek.dosya.trim().is_empty() {
                    return Err(format!("{alan}: dosya seçilmelidir."));
                }
                let (yol, veri) = dosya_oku(kok, &ek.dosya, &alan)?;
                h.dosya_adi = parca_adi(&yol.file_name().unwrap_or_default().to_string_lossy())?;
                h.mime = mime(&h.dosya_adi).to_string();
                let parca = format!("/{}/{}", if ek.imzali { "Ekler" } else { "ImzasizEkler" }, h.dosya_adi);
                if parcalar.iter().any(|(p, _, _)| p.eq_ignore_ascii_case(&parca)) {
                    return Err(format!("{alan}: pakette aynı adlı ikinci bir dosya olamaz ({}).", h.dosya_adi));
                }
                // K.8: dosya özgün hâliyle eklenir
                parcalar.push((parca.clone(), veri, h.mime.clone()));
                ek_iliskileri.push((parca, id, ek.imzali));
            }
            "HRF" => {
                if ek.referans.trim().is_empty() {
                    return Err(format!("{alan}: harici referans için adres (URI) zorunludur."));
                }
                if !ek.dosya.trim().is_empty() {
                    let (_, veri) = dosya_oku(kok, &ek.dosya, &alan)?;
                    h.ozet = Some(xml::b64(&Sha256::digest(&veri)));
                }
            }
            "FZK" => {}
            _ => return Err(format!("{alan}: tür DED, FZK veya HRF olmalıdır.")),
        }
        hazir.push(h);
    }

    // --- Üstveri ve Paket Özeti (Üst Yazı + Üstveri + imzalı ekler, K.33)
    parcalar.push((P_USTVERI.into(), xml::ustveri(b, &belge_id, &ust_yazi_adi, &hazir)?, CT_XML.into()));
    // Nihai Üstveri girdileri imzadan ÖNCE denetlenir ki PIN boşa girilmesin.
    let nihai_ustveri = xml::nihai_ustveri(b)?;

    let imzali_ekler: Vec<String> = ek_iliskileri.iter().filter(|e| e.2).map(|e| e.0.clone()).collect();
    let bul = |p: &[(String, Vec<u8>, String)], ad: &str| -> Vec<u8> {
        p.iter().find(|x| x.0 == ad).map(|x| x.1.clone()).unwrap_or_default()
    };
    let ozet_al = |p: &[(String, Vec<u8>, String)], kok_adi: &str, ns: &str, sira: &[String]| -> Vec<u8> {
        let veriler: Vec<Vec<u8>> = sira.iter().map(|a| bul(p, a)).collect();
        let cift: Vec<(&str, &[u8])> = sira.iter().zip(&veriler).map(|(a, v)| (a.as_str(), v.as_slice())).collect();
        xml::ozet(kok_adi, ns, &belge_id, &cift)
    };

    let mut sira = vec![p_ust_yazi.clone(), P_USTVERI.to_string()];
    sira.extend(imzali_ekler.iter().cloned());
    let paket_ozeti = ozet_al(&parcalar, "PaketOzeti", xml::NS_PAKET_OZETI, &sira);
    parcalar.push((P_PAKET_OZETI.into(), paket_ozeti.clone(), CT_XML.into()));

    // --- Elektronik imza (Paket Özeti imzalanır; K.81)
    gunluk("Paket Özeti imzalanıyor (e-imza)...");
    let imz = imza.imzala(&paket_ozeti)?;
    imza_denetle(&imz, &paket_ozeti, "Elektronik imza", "PaketOzeti.xml")?;
    parcalar.push((P_IMZA.into(), imz, CT_IMZA.into()));

    // --- Nihai Üstveri, Core
    parcalar.push((P_NIHAI_USTVERI.into(), nihai_ustveri, CT_XML.into()));
    let olusturan = match b.olusturan.tur {
        TarafTuru::Kurum => format!("{}/{}", b.olusturan.kurum.adi.trim(), b.olusturan.kurum.kkk.trim()),
        TarafTuru::Gercek => format!("{} {}", b.olusturan.gercek.ilk_adi.trim(), b.olusturan.gercek.soyadi.trim()),
        TarafTuru::Tuzel => b.olusturan.tuzel.adi.trim().to_string(),
    };
    let p_core = format!("/package/services/metadata/core-properties/{}.psmdcp", uuid::Uuid::new_v4().simple());
    let surum = if b.surum.trim().is_empty() { "2.0" } else { b.surum.trim() };
    parcalar.push((p_core.clone(), xml::core(&belge_id, &b.konu, &olusturan, surum), CT_CORE.into()));

    // --- Nihai Özet (K.43) ve elektronik mühür (K.100)
    let mut sira: Vec<String> =
        [&p_ust_yazi, P_USTVERI, P_NIHAI_USTVERI, &p_core, P_PAKET_OZETI, P_IMZA].iter().map(|s| s.to_string()).collect();
    sira.extend(imzali_ekler.iter().cloned());
    let nihai_ozet = ozet_al(&parcalar, "NihaiOzet", xml::NS_NIHAI_OZET, &sira);
    parcalar.push((P_NIHAI_OZET.into(), nihai_ozet.clone(), CT_XML.into()));

    gunluk("Nihai Özet mühürleniyor (e-mühür)...");
    let muh = muhur.imzala(&nihai_ozet)?;
    imza_denetle(&muh, &nihai_ozet, "Elektronik mühür", "NihaiOzet.xml")?;
    parcalar.push((P_MUHUR.into(), muh, CT_IMZA.into()));

    // --- İlişkiler
    let il = |tip: &str, hedef: &str, id: &str| (format!("{ILISKI}{tip}"), hedef.to_string(), id.to_string());
    let mut kok_iliskiler = vec![
        il("ustyazi", &p_ust_yazi, "IdUstYazi"),
        il("ustveri", P_USTVERI, "IdUstveri"),
        il("nihaiustveri", P_NIHAI_USTVERI, "IdNihaiUstveri"),
        il("paketozeti", P_PAKET_OZETI, "IdPaketOzeti"),
        il("nihaiozet", P_NIHAI_OZET, "IdNihaiOzet"),
        (ILISKI_CORE.to_string(), p_core.clone(), format!("R{}", &uuid::Uuid::new_v4().simple().to_string()[..16])),
    ];
    for (parca, id, imzali) in &ek_iliskileri {
        kok_iliskiler.push(if *imzali {
            il("ek", parca, &format!("IdEk_{id}"))
        } else {
            il("imzasizEk", parca, &format!("IdImzasizEk_{id}"))
        });
    }
    let turler: Vec<(String, String)> = parcalar.iter().map(|p| (p.0.clone(), p.2.clone())).collect();
    // İmzanın ilişki kaynağı Paket Özeti, mührünki Nihai Özet bileşenidir.
    let mut dosyalar: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), xml::icerik_turleri(&turler)),
        ("_rels/.rels".into(), xml::iliskiler(&kok_iliskiler)),
        ("PaketOzeti/_rels/PaketOzeti.xml.rels".into(), xml::iliskiler(&[il("imzacades", P_IMZA, "IdImzaCades")])),
        ("NihaiOzet/_rels/NihaiOzet.xml.rels".into(), xml::iliskiler(&[il("muhurcades", P_MUHUR, "IdMuhurCades")])),
    ];
    dosyalar.extend(parcalar.into_iter().map(|p| (p.0.trim_start_matches('/').to_string(), p.1)));

    // --- ZIP
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let secenek = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (ad, veri) in &dosyalar {
        z.start_file(ad.as_str(), secenek).map_err(|e| format!("ZIP yazılamadı: {e}"))?;
        z.write_all(veri).map_err(|e| format!("ZIP yazılamadı: {e}"))?;
    }
    let eyp = z.finish().map_err(|e| format!("ZIP yazılamadı: {e}"))?.into_inner();
    Ok(Sonuclar { belge_id, eyp, uyarilar })
}

// ------------------------------------------------------------------ Doğrulama

fn ozet_hesapla(alg: &str, veri: &[u8]) -> Option<String> {
    Some(xml::b64(&match alg {
        xml::SHA256 => Sha256::digest(veri).to_vec(),
        xml::SHA384 => Sha384::digest(veri).to_vec(),
        xml::SHA512 => Sha512::digest(veri).to_vec(),
        _ => return None,
    }))
}

/// Bir .eyp dosyasının yapısını ve özet değerlerini denetler; (hatalar, bilgiler)
/// döndürür. İmza ve mührün sertifika/kriptografik geçerliliğini DOĞRULAMAZ.
pub fn dogrula(eyp: &[u8]) -> (Vec<String>, Vec<String>) {
    let (mut hata, mut bilgi) = (vec![], vec![]);
    let Ok(mut z) = zip::ZipArchive::new(Cursor::new(eyp)) else {
        return (vec!["Dosya bir ZIP/OPC paketi değil.".into()], bilgi);
    };
    let mut dosyalar: Vec<(String, Vec<u8>)> = vec![];
    for i in 0..z.len() {
        if let Ok(mut f) = z.by_index(i) {
            let mut v = vec![];
            if f.read_to_end(&mut v).is_ok() {
                dosyalar.push((f.name().to_string(), v));
            }
        }
    }
    let oku = |parca: &str| -> Option<&[u8]> {
        let p = parca.trim_start_matches('/');
        dosyalar.iter().find(|d| d.0.eq_ignore_ascii_case(p)).map(|d| d.1.as_slice())
    };
    // ilişki dosyası -> (tip, hedef)
    let iliskiler = |ad: &str| -> Vec<(String, String)> {
        let Some(v) = oku(ad) else { return vec![] };
        let Ok(d) = roxmltree::Document::parse(std::str::from_utf8(v).unwrap_or("")) else { return vec![] };
        d.root_element()
            .children()
            .filter(|n| n.is_element())
            .map(|n| (n.attribute("Type").unwrap_or("").to_string(), n.attribute("Target").unwrap_or("").to_string()))
            .collect()
    };
    let alanlar = |v: &[u8]| -> Vec<(String, String)> {
        let Ok(d) = roxmltree::Document::parse(std::str::from_utf8(v).unwrap_or("")) else { return vec![] };
        d.root_element()
            .children()
            .filter(|n| n.is_element())
            .map(|n| (n.tag_name().name().to_string(), n.text().unwrap_or("").to_string()))
            .collect()
    };
    let al = |a: &[(String, String)], ad: &str| a.iter().find(|x| x.0 == ad).map(|x| x.1.clone()).unwrap_or_default();

    if oku("[Content_Types].xml").is_none() {
        hata.push("[Content_Types].xml yok (OPC).".to_string());
    }
    let kok = iliskiler("_rels/.rels");
    let hedef = |tip: &str| kok.iter().find(|r| r.0 == tip).map(|r| r.1.clone());
    for (anahtar, ad) in [("ustyazi", "Üst Yazı"), ("ustveri", "Üstveri"), ("nihaiustveri", "Nihai Üstveri"),
                          ("paketozeti", "Paket Özeti"), ("nihaiozet", "Nihai Özet")] {
        match hedef(&format!("{ILISKI}{anahtar}")) {
            None => hata.push(format!("{ad} ilişkisi yok.")),
            Some(h) if oku(&h).is_none() => hata.push(format!("{ad} bileşeni pakette yok: {h}")),
            _ => {}
        }
    }
    let core_yolu = hedef(ILISKI_CORE);
    if core_yolu.as_deref().and_then(|c| oku(c)).is_none() {
        hata.push("Core bileşeni yok.".to_string());
    }
    if !hata.is_empty() {
        return (hata, bilgi);
    }
    let core_yolu = core_yolu.unwrap();

    let ustveri = alanlar(oku(P_USTVERI).unwrap_or_default());
    let (belge_id, konu) = (al(&ustveri, "BelgeId"), al(&ustveri, "Konu"));
    let nihai = alanlar(oku(P_NIHAI_USTVERI).unwrap_or_default());
    bilgi.push(format!("Belge Id : {belge_id}"));
    bilgi.push(format!("Konu     : {konu}"));
    bilgi.push(format!("Sayı     : {}", al(&nihai, "BelgeNo")));
    bilgi.push(format!("Tarih    : {}", al(&nihai, "Tarih")));
    if belge_id != belge_id.to_uppercase() {
        hata.push("BelgeId büyük harf olmalıdır (K.80).".to_string());
    }
    let core = alanlar(oku(&core_yolu).unwrap_or_default());
    for (alan, beklenen, kural) in [("identifier", belge_id.as_str(), "BelgeId ile aynı değil (K.68)"),
                                    ("subject", konu.as_str(), "Konu ile aynı değil (K.69)"),
                                    ("category", "RESMIYAZISMA", "RESMIYAZISMA değil (K.71)"),
                                    ("contentType", "application/eyazisma", "application/eyazisma değil (K.73)")] {
        if al(&core, alan) != beklenen {
            hata.push(format!("Core {alan} {kural}."));
        }
    }

    let ekler: Vec<String> = kok.iter().filter(|r| r.0 == format!("{ILISKI}ek")).map(|r| r.1.clone()).collect();
    let ust_yazi = hedef(&format!("{ILISKI}ustyazi")).unwrap_or_default();
    let imza_h = iliskiler("PaketOzeti/_rels/PaketOzeti.xml.rels").into_iter().find(|r| r.0 == format!("{ILISKI}imzacades")).map(|r| r.1);
    let muhur_h = iliskiler("NihaiOzet/_rels/NihaiOzet.xml.rels").into_iter().find(|r| r.0 == format!("{ILISKI}muhurcades")).map(|r| r.1);

    let mut ozet_denetle = |parca: &str, ad: &str, beklenenler: Vec<String>| {
        let metin = String::from_utf8_lossy(oku(parca).unwrap_or_default()).into_owned();
        let Ok(d) = roxmltree::Document::parse(&metin) else {
            hata.push(format!("{ad}: XML çözümlenemedi."));
            return;
        };
        if d.root_element().attribute("Id") != Some(belge_id.as_str()) {
            hata.push(format!("{ad}: Id, BelgeId ile aynı değil."));
        }
        let mut gorulen = vec![];
        for r in d.root_element().children().filter(|n| n.is_element()) {
            let uri = r.attribute("URI").unwrap_or("");
            gorulen.push(uri.to_lowercase());
            if r.attribute("Type") != Some(xml::TUR_DAHILI) {
                continue; // harici bileşen: pakette aranmaz
            }
            let Some(veri) = oku(uri) else {
                bilgi.push(format!("{ad}: {uri} pakette yok (çıkarılmış olabilir)."));
                continue;
            };
            let mut algler = vec![];
            for oge in r.children().filter(|n| n.has_tag_name((n.tag_name().namespace().unwrap_or(""), "DigestItem"))) {
                let alg = oge.children().find(|n| n.tag_name().name() == "DigestMethod").and_then(|n| n.attribute("Algorithm")).unwrap_or("");
                let deger: String = oge.children().find(|n| n.tag_name().name() == "DigestValue").and_then(|n| n.text()).unwrap_or("")
                    .chars().filter(|c| !c.is_whitespace()).collect();
                algler.push(alg.to_string());
                match ozet_hesapla(alg, veri) {
                    None => hata.push(format!("{ad}: {uri} için bilinmeyen özet algoritması: {alg}")),
                    Some(h) if h != deger => hata.push(format!("{ad}: {uri} özeti TUTMUYOR ({}).", alg.rsplit('#').next().unwrap_or(""))),
                    _ => {}
                }
            }
            if algler.len() != 2 || algler[0] == algler[1] || !algler.iter().any(|a| a == xml::SHA512) {
                hata.push(format!("{ad}: {uri} için biri SHA-512 olan iki farklı özet bulunmalıdır."));
            }
        }
        for b in beklenenler {
            if !b.is_empty() && !gorulen.contains(&b.to_lowercase()) {
                hata.push(format!("{ad}: {b} bileşeninin özeti yok."));
            }
        }
    };
    let mut beklenen = vec![ust_yazi.clone(), P_USTVERI.to_string()];
    beklenen.extend(ekler.iter().cloned());
    ozet_denetle(P_PAKET_OZETI, "Paket Özeti", beklenen);
    let mut beklenen = vec![ust_yazi, P_USTVERI.into(), P_NIHAI_USTVERI.into(), core_yolu, P_PAKET_OZETI.into(), imza_h.clone().unwrap_or_default()];
    beklenen.extend(ekler);
    ozet_denetle(P_NIHAI_OZET, "Nihai Özet", beklenen);

    for (h, ad, bilesen, kural) in [(imza_h, "Elektronik İmza", P_PAKET_OZETI, "K.81"), (muhur_h, "Elektronik Mühür", P_NIHAI_OZET, "K.100")] {
        match h.as_deref().and_then(|h| oku(h)) {
            None => hata.push(format!("{ad} bileşeni yok.")),
            Some(v) if cms_icerigi(v).as_deref() != oku(bilesen) => hata.push(format!("{ad} içindeki veri {bilesen} ile aynı değil ({kural}).")),
            _ => {}
        }
    }
    (hata, bilgi)
}
