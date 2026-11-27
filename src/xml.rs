//! Paket bileşenlerinin XML'leri: Üstveri, Nihai Üstveri, Paket Özeti,
//! Nihai Özet, Core, ilişkiler ve içerik türleri (Rehber bölüm 6, 7 ve 10).

use crate::model::*;
use base64::Engine;
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, TimeZone};
use sha2::{Digest, Sha256, Sha512};

pub const NS_USTVERI: &str = "urn:dpt:eyazisma:schema:xsd:Ustveri-2";
pub const NS_NIHAI_USTVERI: &str = "urn:dpt:eyazisma:schema:xsd:NihaiUstveri-2";
pub const NS_TIPLER: &str = "urn:dpt:eyazisma:schema:xsd:Tipler-2";
pub const NS_PAKET_OZETI: &str = "urn:dpt:eyazisma:schema:xsd:PaketOzeti-2";
pub const NS_NIHAI_OZET: &str = "urn:dpt:eyazisma:schema:xsd:NihaiOzet-2";

/// Kök eleman adları. Resmî 2.x şemasında "UstVeri" / "NihaiUstVeri" biçimindedir
/// (1.x'te "Ustveri" idi). Elinizdeki XSD farklıysa buradan değiştirin.
pub const KOK_USTVERI: &str = "UstVeri";
pub const KOK_NIHAI_USTVERI: &str = "NihaiUstVeri";

pub const TUR_DAHILI: &str = "http://eyazisma.dpt/bilesen#dahili";
pub const SHA256: &str = "http://www.w3.org/2001/04/xmlenc#sha256";
pub const SHA384: &str = "http://www.w3.org/2001/04/xmldsig-more#sha384";
pub const SHA512: &str = "http://www.w3.org/2001/04/xmlenc#sha512";

pub fn b64(veri: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(veri)
}

/// Bayt düzeyinde öngörülebilir çıktı veren küçük bir XML düğümü.
pub struct X {
    ad: String,
    metin: Option<String>,
    oz: Vec<(String, String)>,
    cocuk: Vec<X>,
}

impl X {
    pub fn yeni(ad: &str) -> X {
        X { ad: ad.into(), metin: None, oz: vec![], cocuk: vec![] }
    }
    pub fn oz(mut self, ad: &str, deger: &str) -> X {
        self.oz.push((ad.into(), deger.into()));
        self
    }
    pub fn metin(mut self, m: &str) -> X {
        self.metin = Some(m.into());
        self
    }
    pub fn ekle(&mut self, x: X) -> &mut X {
        self.cocuk.push(x);
        self.cocuk.last_mut().unwrap()
    }
    /// Tipler ad alanında boş bir alt eleman ekler.
    fn alt(&mut self, ad: &str) -> &mut X {
        self.ekle(X::yeni(&format!("tipler:{ad}")))
    }
    /// Değer boşsa eleman hiç yazılmaz (seçimli elemanlar).
    fn alan(&mut self, ad: &str, deger: &str) {
        if !deger.trim().is_empty() {
            self.ekle(X::yeni(&format!("tipler:{ad}")).metin(deger.trim()));
        }
    }
    fn yaz(&self, p: &mut String) {
        p.push('<');
        p.push_str(&self.ad);
        for (k, v) in &self.oz {
            p.push_str(&format!(" {k}=\"{}\"", kacis(v, true)));
        }
        if self.metin.is_none() && self.cocuk.is_empty() {
            p.push_str("/>");
            return;
        }
        p.push('>');
        if let Some(m) = &self.metin {
            p.push_str(&kacis(m, false));
        }
        for c in &self.cocuk {
            c.yaz(p);
        }
        p.push_str(&format!("</{}>", self.ad));
    }
    /// K.20/K.21: UTF-8, DTD tanımı yok.
    pub fn bayt(&self) -> Vec<u8> {
        let mut p = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
        self.yaz(&mut p);
        p.into_bytes()
    }
}

fn kacis(s: &str, oznitelik: bool) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' if oznitelik => o.push_str("&quot;"),
            // XML 1.0'da geçersiz denetim karakterleri atılır
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => o.push(c),
        }
    }
    o
}

pub fn guid_mi(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// Tarihi doğrular ve ISO 8601 biçimine çevirir. Kabul edilen girişler:
/// `27.11.2026`, `27.11.2026 14:30`, `2026-11-27`, `2026-11-27T14:30:00`,
/// `2026-11-27T14:30:00+03:00`. Saat dilimi verilmezse +03:00 kabul edilir.
pub fn tarih(deger: &str, alan: &str) -> Sonuc<String> {
    let d = deger.trim();
    let tr = FixedOffset::east_opt(3 * 3600).unwrap();
    let dt: Option<DateTime<FixedOffset>> = DateTime::parse_from_rfc3339(d).ok().or_else(|| {
        ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M", "%d.%m.%Y %H:%M:%S", "%d.%m.%Y %H:%M"]
            .iter()
            .find_map(|f| NaiveDateTime::parse_from_str(d, f).ok())
            .or_else(|| {
                ["%Y-%m-%d", "%d.%m.%Y"]
                    .iter()
                    .find_map(|f| NaiveDate::parse_from_str(d, f).ok())
                    .and_then(|g| g.and_hms_opt(0, 0, 0))
            })
            .and_then(|n| tr.from_local_datetime(&n).single())
    });
    dt.map(|t| t.format("%Y-%m-%dT%H:%M:%S%:z").to_string())
        .ok_or_else(|| format!("{alan}: '{d}' geçerli bir tarih değil (örnek: 27.11.2026 14:30)"))
}

fn sure_mi(s: &str) -> bool {
    // xs:duration için yeterli bir denetim: P7D, P1M, PT48H, P1DT12H ...
    let Some(govde) = s.strip_prefix('P') else { return false };
    if govde.is_empty() || govde.ends_with('T') {
        return false;
    }
    let (mut zaman, mut sayi) = (false, false);
    for c in govde.chars() {
        match c {
            '0'..='9' => sayi = true,
            'T' if !zaman && !sayi => zaman = true,
            'Y' | 'D' if sayi && !zaman => sayi = false,
            'M' if sayi => sayi = false,
            'H' | 'S' if sayi && zaman => sayi = false,
            _ => return false,
        }
    }
    !sayi
}

fn iletisim(ust: &mut X, v: &Iletisim) {
    if v.bos_mu() {
        return;
    }
    let e = ust.alt("IletisimBilgisi");
    e.alan("Telefon", &v.telefon);
    e.alan("TelefonDiger", &v.telefon_diger);
    e.alan("EPosta", &v.e_posta);
    e.alan("KepAdresi", &v.kep_adresi);
    e.alan("Faks", &v.faks);
    e.alan("WebAdresi", &v.web_adresi);
    e.alan("Adres", &v.adres);
    e.alan("Il", &v.il);
    e.alan("Ilce", &v.ilce);
    e.alan("Ulke", &v.ulke);
}

fn gercek_sahis(ust: &mut X, eleman: &str, v: &GercekSahis, alan: &str) -> Sonuc<()> {
    if v.ilk_adi.trim().is_empty() || v.soyadi.trim().is_empty() {
        return Err(format!("{alan}: gerçek şahıs için ad ve soyad zorunludur."));
    }
    let t = v.tckn.trim();
    if !t.is_empty() && !(t.len() == 11 && t.chars().all(|c| c.is_ascii_digit()) && !t.starts_with('0')) {
        return Err(format!("{alan}: TCKN 11 haneli olmalı ve 0 ile başlamamalıdır."));
    }
    let e = ust.alt(eleman);
    let k = e.alt("Kisi");
    k.alan("IlkAdi", &v.ilk_adi);
    k.alan("Soyadi", &v.soyadi);
    k.alan("IkinciAdi", &v.ikinci_adi);
    k.alan("Unvan", &v.unvan);
    k.alan("OnEk", &v.on_ek);
    e.alan("TCKN", t);
    e.alan("Gorev", &v.gorev);
    iletisim(e, &v.iletisim);
    Ok(())
}

fn taraf(ust: &mut X, v: &Taraf, alan: &str) -> Sonuc<()> {
    match v.tur {
        TarafTuru::Kurum => {
            let kkk = v.kurum.kkk.trim();
            if kkk.is_empty() || !kkk.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err(format!("{alan}: kurum için DETSİS numarası (KKK) zorunludur."));
            }
            let e = ust.alt("KurumKurulus");
            e.alan("KKK", kkk);
            e.alan("Adi", &v.kurum.adi);
            iletisim(e, &v.kurum.iletisim);
            e.alan("BirimKKK", &v.kurum.birim_kkk);
        }
        TarafTuru::Gercek => gercek_sahis(ust, "GercekSahis", &v.gercek, alan)?,
        TarafTuru::Tuzel => {
            if v.tuzel.id.trim().is_empty() {
                return Err(format!("{alan}: tüzel şahıs için kimlik (ör. MERSİS no) zorunludur."));
            }
            let sema = if v.tuzel.id_semasi.trim().is_empty() { "MERSIS" } else { v.tuzel.id_semasi.trim() };
            let e = ust.alt("TuzelSahis");
            e.ekle(X::yeni("tipler:Id").oz("schemeID", sema).metin(v.tuzel.id.trim()));
            e.alan("Adi", &v.tuzel.adi);
            iletisim(e, &v.tuzel.iletisim);
        }
    }
    Ok(())
}

fn kimlik(ust: &mut X, id: &str, eyazisma: bool) {
    let mut x = X::yeni("tipler:Id").oz("Value", id);
    if eyazisma {
        x = x.oz("EYazismaIdMi", "true");
    }
    ust.ekle(x);
}

/// Pakete girmeye hazır ek: model + (DED ise) paket içindeki adı ve türü.
pub struct HazirEk<'a> {
    pub ek: &'a Ek,
    pub id: String,
    pub sira_no: usize,
    pub dosya_adi: String,
    pub mime: String,
    /// HRF ekinin yerel kopyasından alınan SHA-256 özeti
    pub ozet: Option<String>,
}

pub fn ustveri(b: &Belge, belge_id: &str, ust_yazi_adi: &str, ekler: &[HazirEk]) -> Sonuc<Vec<u8>> {
    if b.konu.trim().is_empty() {
        return Err("Konu zorunludur.".into());
    }
    if !GUVENLIK_KODLARI.iter().any(|(k, _)| *k == b.guvenlik_kodu) {
        return Err("Güvenlik kodu YOK, HZO, GZL veya CGZ olmalıdır.".into());
    }
    if b.dogrulama_adresi.trim().is_empty() {
        return Err("Belge doğrulama adresi zorunludur.".into());
    }
    if b.dagitimlar.is_empty() {
        return Err("En az bir dağıtım bulunmalıdır.".into());
    }
    let ek_var = |id: &str| ekler.iter().any(|e| e.id.eq_ignore_ascii_case(id.trim()));

    let mut kok = X::yeni(KOK_USTVERI).oz("xmlns", NS_USTVERI).oz("xmlns:tipler", NS_TIPLER);
    kok.alan("BelgeId", belge_id);
    kok.alan("Konu", &b.konu);
    kok.alan("GuvenlikKodu", &b.guvenlik_kodu);
    if !b.guvenlik_kodu_gecerlilik_tarihi.trim().is_empty() {
        kok.alan("GuvenlikKoduGecerlilikTarihi", &tarih(&b.guvenlik_kodu_gecerlilik_tarihi, "Güvenlik kodu geçerlilik tarihi")?);
    }
    kok.alan("MimeTuru", "application/pdf");

    let liste = kok.alt("DagitimListesi");
    for (i, d) in b.dagitimlar.iter().enumerate() {
        let alan = format!("{}. dağıtım", i + 1);
        let e = liste.alt("Dagitim");
        taraf(e, &d.taraf, &alan)?;
        if !IVEDILIKLER.iter().any(|(k, _)| *k == d.ivedilik) {
            return Err(format!("{alan}: ivedilik NRM, ACL veya GNL olmalıdır."));
        }
        if !DAGITIM_TURLERI.iter().any(|(k, _)| *k == d.dagitim_turu) {
            return Err(format!("{alan}: dağıtım türü GRG veya BLG olmalıdır."));
        }
        let miat = d.miat.trim();
        if d.ivedilik == "GNL" && miat.is_empty() {
            return Err(format!("{alan}: ivedilik 'Günlüdür' ise miat zorunludur (ör. P7D)."));
        }
        if !miat.is_empty() && !sure_mi(miat) {
            return Err(format!("{alan}: miat süre biçiminde olmalıdır (ör. P7D = 7 gün, PT48H = 48 saat)."));
        }
        e.alan("Ivedilik", &d.ivedilik);
        e.alan("DagitimTuru", &d.dagitim_turu);
        e.alan("Miat", miat);
        let konulmamis: Vec<&String> = d.konulmamis_ekler.iter().filter(|x| !x.trim().is_empty()).collect();
        if !konulmamis.is_empty() {
            let kl = e.alt("KonulmamisEkListesi");
            for id in konulmamis {
                if !ek_var(id) {
                    return Err(format!("{alan}: konulmamış ek {id} ekler arasında yok."));
                }
                kl.alt("KonulmamisEk").alan("EkId", &id.trim().to_uppercase());
            }
        }
    }

    if !ekler.is_empty() {
        let el = kok.alt("Ekler");
        for h in ekler {
            let e = el.alt("Ek");
            kimlik(e, &h.id, h.ek.eyazisma_id_mi);
            e.alan("BelgeNo", &h.ek.belge_no);
            e.alan("Tur", &h.ek.tur);
            e.alan("DosyaAdi", &h.dosya_adi);
            e.alan("MimeTuru", &h.mime);
            e.alan("Ad", &h.ek.ad);
            e.alan("SiraNo", &h.sira_no.to_string());
            e.alan("Aciklama", &h.ek.aciklama);
            if h.ek.tur == "HRF" {
                e.alan("Referans", &h.ek.referans);
            } else {
                e.alan("ImzaliMi", if h.ek.tur == "DED" && h.ek.imzali { "true" } else { "false" });
            }
            if let Some(o) = &h.ozet {
                let oz = e.alt("Ozet");
                oz.ekle(X::yeni("tipler:OzetAlgoritmasi").oz("Algorithm", SHA256));
                oz.alan("OzetDegeri", o);
            }
        }
    }

    if !b.ilgiler.is_empty() {
        let mut gorulen: Vec<String> = ekler.iter().map(|e| e.id.clone()).collect();
        gorulen.push(belge_id.to_string());
        let il = kok.alt("Ilgiler");
        for (i, g) in b.ilgiler.iter().enumerate() {
            let alan = format!("{}. ilgi", i + 1);
            if g.etiket.trim().is_empty() {
                return Err(format!("{alan}: etiket zorunludur (a, b, c ...)."));
            }
            let id = if g.id.trim().is_empty() { crate::yeni_id() } else { g.id.trim().to_uppercase() };
            if !guid_mi(&id) || gorulen.contains(&id) {
                return Err(format!("{alan}: Id geçerli ve paket içinde tekil bir GUID olmalıdır (K.61)."));
            }
            gorulen.push(id.clone());
            if !g.ek_id.trim().is_empty() && !ek_var(&g.ek_id) {
                return Err(format!("{alan}: bağlı olduğu ek ({}) ekler arasında yok (K.25).", g.ek_id));
            }
            let e = il.alt("Ilgi");
            kimlik(e, &id, g.eyazisma_id_mi);
            e.alan("BelgeNo", &g.belge_no);
            if !g.tarih.trim().is_empty() {
                e.alan("Tarih", &tarih(&g.tarih, &format!("{alan} tarihi"))?);
            }
            e.alan("Etiket", &g.etiket);
            e.alan("EkId", &g.ek_id.trim().to_uppercase());
            e.alan("Ad", &g.ad);
            e.alan("Aciklama", &g.aciklama);
        }
    }

    kok.alan("Dil", &b.dil);
    taraf(kok.alt("Olusturan"), &b.olusturan, "Oluşturan")?;

    if !b.ilgililer.is_empty() {
        let l = kok.alt("IlgiliListesi");
        for (i, g) in b.ilgililer.iter().enumerate() {
            taraf(l.alt("Ilgili"), g, &format!("{}. ilgili", i + 1))?;
        }
    }

    kok.alan("DosyaAdi", ust_yazi_adi);

    let sdp = |ust: &mut X, v: &Sdp, alan: &str| -> Sonuc<()> {
        if v.kod.trim().is_empty() || v.ad.trim().is_empty() {
            return Err(format!("{alan}: kod ve ad birlikte verilmelidir."));
        }
        ust.alan("Kod", &v.kod);
        ust.alan("Ad", &v.ad);
        ust.alan("Aciklama", &v.aciklama);
        Ok(())
    };
    if b.ana_sdp != Sdp::default() || !b.diger_sdpler.is_empty() {
        let s = kok.alt("SdpBilgisi");
        sdp(s.alt("AnaSdp"), &b.ana_sdp, "Standart dosya planı")?;
        if !b.diger_sdpler.is_empty() {
            let dg = s.alt("DigerSdpler");
            for (i, v) in b.diger_sdpler.iter().enumerate() {
                sdp(dg.alt("SdpListesi"), v, &format!("{}. diğer dosya planı", i + 1))?;
            }
        }
    }

    if !b.heysk.is_empty() {
        let h = kok.alt("HeyskListesi");
        for (i, v) in b.heysk.iter().enumerate() {
            let kod = v.kod.trim();
            if kod.is_empty() || !kod.chars().all(|c| c.is_ascii_digit()) || v.ad.trim().is_empty() {
                return Err(format!("{}. HEYS kaydı: sayısal kod ve ad zorunludur.", i + 1));
            }
            let e = h.alt("Heysk");
            e.alan("Kod", kod);
            e.alan("Ad", &v.ad);
            e.alan("Tanim", &v.tanim);
        }
    }

    kok.alt("DogrulamaBilgisi").alan("DogrulamaAdresi", &b.dogrulama_adresi);
    Ok(kok.bayt())
}

/// Rehber 7.2: belgenin son imzasıyla belirlenen tarih, sayı ve imza bilgileri.
pub fn nihai_ustveri(b: &Belge) -> Sonuc<Vec<u8>> {
    if b.tarih.trim().is_empty() || b.belge_no.trim().is_empty() {
        return Err("Belge tarihi ve belge sayısı zorunludur.".into());
    }
    if b.imzalar.is_empty() {
        return Err("En az bir imza bilgisi (imzalayan) girilmelidir.".into());
    }
    let mut kok = X::yeni(KOK_NIHAI_USTVERI).oz("xmlns", NS_NIHAI_USTVERI).oz("xmlns:tipler", NS_TIPLER);
    kok.alan("Tarih", &tarih(&b.tarih, "Belge tarihi")?);
    kok.alan("BelgeNo", &b.belge_no);
    let liste = kok.alt("BelgeImzalar");
    for (i, im) in b.imzalar.iter().enumerate() {
        let alan = format!("{}. imza", i + 1);
        let e = liste.alt("Imza");
        gercek_sahis(e, "Imzalayan", &im.imzalayan, &format!("{alan} (imzalayan)"))?;
        if let Some(v) = &im.yetki_devreden {
            gercek_sahis(e, "YetkiDevreden", v, &format!("{alan} (yetki devreden)"))?;
        }
        if let Some(v) = &im.vekalet_veren {
            gercek_sahis(e, "VekaletVeren", v, &format!("{alan} (vekâlet veren)"))?;
        }
        e.alan("Makam", &im.makam);
        e.alan("Amac", &im.amac);
        e.alan("Aciklama", &im.aciklama);
        if !im.tarih.trim().is_empty() {
            e.alan("Tarih", &tarih(&im.tarih, &format!("{alan} tarihi"))?);
        }
    }
    Ok(kok.bayt())
}

/// Paket Özeti / Nihai Özet. Her bileşen için iki özet zorunludur; biri SHA-512.
pub fn ozet(kok_adi: &str, ns: &str, belge_id: &str, parcalar: &[(&str, &[u8])]) -> Vec<u8> {
    let mut kok = X::yeni(kok_adi).oz("Id", belge_id).oz("xmlns", ns);
    for (ad, veri) in parcalar {
        // Reference tipi Paket Özeti şemasında tanımlıdır.
        let mut r = X::yeni("Reference");
        if ns != NS_PAKET_OZETI {
            r = r.oz("xmlns", NS_PAKET_OZETI);
        }
        let r = kok.ekle(r.oz("URI", ad).oz("Type", TUR_DAHILI));
        for (alg, deger) in [(SHA256, b64(&Sha256::digest(veri))), (SHA512, b64(&Sha512::digest(veri)))] {
            let d = r.ekle(X::yeni("DigestItem"));
            d.ekle(X::yeni("DigestMethod").oz("Algorithm", alg));
            d.ekle(X::yeni("DigestValue").metin(&deger));
        }
    }
    kok.bayt()
}

pub fn core(belge_id: &str, konu: &str, olusturan: &str, surum: &str) -> Vec<u8> {
    let mut kok = X::yeni("coreProperties")
        .oz("xmlns", "http://schemas.openxmlformats.org/package/2006/metadata/core-properties")
        .oz("xmlns:dc", "http://purl.org/dc/elements/1.1/")
        .oz("xmlns:dcterms", "http://purl.org/dc/terms/")
        .oz("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance");
    let simdi = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    kok.ekle(X::yeni("dc:identifier").metin(belge_id)); // = BelgeId (K.68)
    kok.ekle(X::yeni("dcterms:created").oz("xsi:type", "dcterms:W3CDTF").metin(&simdi));
    kok.ekle(X::yeni("dc:creator").metin(olusturan));
    kok.ekle(X::yeni("dc:subject").metin(konu.trim())); // = Konu (K.69)
    kok.ekle(X::yeni("category").metin("RESMIYAZISMA")); // K.71
    kok.ekle(X::yeni("contentType").metin("application/eyazisma")); // K.73
    kok.ekle(X::yeni("version").metin(surum));
    kok.ekle(X::yeni("revision").metin(concat!("Rust/eyp-", env!("CARGO_PKG_VERSION"))));
    kok.bayt()
}

/// iliskiler: (tip, hedef, Id)
pub fn iliskiler(liste: &[(String, String, String)]) -> Vec<u8> {
    let mut kok = X::yeni("Relationships").oz("xmlns", "http://schemas.openxmlformats.org/package/2006/relationships");
    for (tip, hedef, id) in liste {
        kok.ekle(X::yeni("Relationship").oz("Type", tip).oz("Target", hedef).oz("Id", id));
    }
    kok.bayt()
}

/// turler: (parça adı, içerik türü). Uzantı başına Default, çakışanlara Override.
pub fn icerik_turleri(turler: &[(String, String)]) -> Vec<u8> {
    let mut varsayilan: Vec<(String, String)> = vec![
        ("xml".into(), "application/xml".into()),
        ("rels".into(), "application/vnd.openxmlformats-package.relationships+xml".into()),
    ];
    let mut ozel = vec![];
    for (ad, tur) in turler {
        let uz = ad.rsplit('.').next().unwrap_or("").to_lowercase();
        match varsayilan.iter().find(|(u, _)| *u == uz) {
            Some((_, t)) if t == tur => {}
            Some(_) => ozel.push((ad, tur)),
            None => varsayilan.push((uz, tur.clone())),
        }
    }
    let mut kok = X::yeni("Types").oz("xmlns", "http://schemas.openxmlformats.org/package/2006/content-types");
    for (uz, tur) in &varsayilan {
        kok.ekle(X::yeni("Default").oz("Extension", uz).oz("ContentType", tur));
    }
    for (ad, tur) in ozel {
        kok.ekle(X::yeni("Override").oz("PartName", ad).oz("ContentType", tur));
    }
    kok.bayt()
}
