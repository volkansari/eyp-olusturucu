//! Belge tanımı: arayüzdeki formun ve kaydedilen JSON dosyasının veri modeli.
//! Boş bırakılan metin alanları pakete yazılmaz (seçimli elemanlar).

use serde::{Deserialize, Serialize};

pub type Sonuc<T> = Result<T, String>;

pub const GUVENLIK_KODLARI: [(&str, &str); 4] =
    [("YOK", "Yok"), ("HZO", "Hizmete Özel"), ("GZL", "Gizli"), ("CGZ", "Çok Gizli")];
pub const IVEDILIKLER: [(&str, &str); 3] = [("NRM", "Normal"), ("ACL", "Acele"), ("GNL", "Günlüdür")];
pub const DAGITIM_TURLERI: [(&str, &str); 2] = [("GRG", "Gereği"), ("BLG", "Bilgi")];
pub const EK_TURLERI: [(&str, &str); 3] =
    [("DED", "Dosya (pakete eklenir)"), ("FZK", "Fiziksel nesne"), ("HRF", "Harici referans (URI)")];

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Iletisim {
    pub telefon: String,
    pub telefon_diger: String,
    pub e_posta: String,
    pub kep_adresi: String,
    pub faks: String,
    pub web_adresi: String,
    pub adres: String,
    pub il: String,
    pub ilce: String,
    pub ulke: String,
}

impl Iletisim {
    pub fn bos_mu(&self) -> bool {
        *self == Iletisim::default()
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GercekSahis {
    pub ilk_adi: String,
    pub soyadi: String,
    pub ikinci_adi: String,
    pub unvan: String,
    pub on_ek: String,
    pub tckn: String,
    pub gorev: String,
    pub iletisim: Iletisim,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KurumKurulus {
    /// DETSİS'teki Türkiye Cumhuriyeti Devlet Teşkilatı Numarası
    pub kkk: String,
    pub birim_kkk: String,
    pub adi: String,
    pub iletisim: Iletisim,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TuzelSahis {
    /// Tekil belirteç (Türkiye'deki tüzel kişiler için MERSİS no)
    pub id: String,
    pub id_semasi: String,
    pub adi: String,
    pub iletisim: Iletisim,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum TarafTuru {
    #[default]
    Kurum,
    Gercek,
    Tuzel,
}

/// Kurum/kuruluş, gerçek şahıs veya tüzel şahıs. Yalnız `tur` ile seçilen yazılır.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Taraf {
    pub tur: TarafTuru,
    pub kurum: KurumKurulus,
    pub gercek: GercekSahis,
    pub tuzel: TuzelSahis,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Dagitim {
    pub taraf: Taraf,
    pub ivedilik: String,
    pub dagitim_turu: String,
    /// İvedilik GNL ise zorunlu; xs:duration (ör. P7D)
    pub miat: String,
    /// Bu dağıtıma konulmayan eklerin Id değerleri
    pub konulmamis_ekler: Vec<String>,
}

impl Default for Dagitim {
    fn default() -> Self {
        Dagitim {
            taraf: Taraf::default(),
            ivedilik: "NRM".into(),
            dagitim_turu: "GRG".into(),
            miat: String::new(),
            konulmamis_ekler: vec![],
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Ek {
    pub id: String,
    /// DED, FZK veya HRF
    pub tur: String,
    /// DED: pakete eklenecek dosyanın yolu. HRF: (varsa) özeti alınacak yerel kopya.
    pub dosya: String,
    pub ad: String,
    pub aciklama: String,
    pub belge_no: String,
    /// HRF: ekin bulunduğu adres
    pub referans: String,
    /// DED: imzalı ekler /Ekler/, imzasızlar /ImzasizEkler/ altına konur
    pub imzali: bool,
    /// Ek daha önce üretilmiş bir e-Yazışma nesnesi ise (K.63)
    pub eyazisma_id_mi: bool,
}

impl Default for Ek {
    fn default() -> Self {
        Ek {
            id: crate::yeni_id(),
            tur: "DED".into(),
            dosya: String::new(),
            ad: String::new(),
            aciklama: String::new(),
            belge_no: String::new(),
            referans: String::new(),
            imzali: true,
            eyazisma_id_mi: false,
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Ilgi {
    pub id: String,
    /// a, b, c ...
    pub etiket: String,
    pub belge_no: String,
    pub tarih: String,
    pub ad: String,
    pub aciklama: String,
    /// İlgi pakete ek olarak da konulduysa o ekin Id değeri
    pub ek_id: String,
    pub eyazisma_id_mi: bool,
}

impl Default for Ilgi {
    fn default() -> Self {
        Ilgi {
            id: crate::yeni_id(),
            etiket: String::new(),
            belge_no: String::new(),
            tarih: String::new(),
            ad: String::new(),
            aciklama: String::new(),
            ek_id: String::new(),
            eyazisma_id_mi: false,
        }
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sdp {
    pub kod: String,
    pub ad: String,
    pub aciklama: String,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Heysk {
    pub kod: String,
    pub ad: String,
    pub tanim: String,
}

/// Belgenin üzerindeki bir imzaya ilişkin bilgi (Nihai Üstveri > BelgeImzalar).
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Imza {
    pub imzalayan: GercekSahis,
    pub yetki_devreden: Option<GercekSahis>,
    pub vekalet_veren: Option<GercekSahis>,
    pub makam: String,
    pub amac: String,
    pub aciklama: String,
    pub tarih: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Belge {
    /// Boşsa paket oluşturulurken üretilir. Aynı zamanda belge doğrulama kodudur.
    pub belge_id: String,
    pub konu: String,
    pub guvenlik_kodu: String,
    pub guvenlik_kodu_gecerlilik_tarihi: String,
    pub dil: String,
    /// Üst yazı PDF dosyasının yolu
    pub ust_yazi: String,
    pub dogrulama_adresi: String,
    pub olusturan: Taraf,
    pub dagitimlar: Vec<Dagitim>,
    pub ekler: Vec<Ek>,
    pub ilgiler: Vec<Ilgi>,
    pub ilgililer: Vec<Taraf>,
    pub ana_sdp: Sdp,
    pub diger_sdpler: Vec<Sdp>,
    pub heysk: Vec<Heysk>,
    /// Belge sayısı (Nihai Üstveri)
    pub belge_no: String,
    /// Belge tarihi (Nihai Üstveri)
    pub tarih: String,
    pub imzalar: Vec<Imza>,
    /// Core bileşenine yazılan rehber sürümü
    pub surum: String,
}

impl Default for Belge {
    fn default() -> Self {
        Belge {
            belge_id: String::new(),
            konu: String::new(),
            guvenlik_kodu: "YOK".into(),
            guvenlik_kodu_gecerlilik_tarihi: String::new(),
            dil: "tur".into(),
            ust_yazi: String::new(),
            dogrulama_adresi: "https://www.turkiye.gov.tr/belge-dogrulama".into(),
            olusturan: Taraf::default(),
            dagitimlar: vec![Dagitim::default()],
            ekler: vec![],
            ilgiler: vec![],
            ilgililer: vec![],
            ana_sdp: Sdp::default(),
            diger_sdpler: vec![],
            heysk: vec![],
            belge_no: String::new(),
            tarih: String::new(),
            imzalar: vec![Imza::default()],
            surum: "2.0".into(),
        }
    }
}
