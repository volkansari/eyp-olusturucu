//! USB token / akıllı kart erişimi (PKCS#11).
//!
//! Özel anahtar token'dan çıkmaz; yalnızca imzalanacak özet token'a gönderilir.
//! Yanlış PIN denemeleri kartı kilitleyebileceği için hiçbir yerde otomatik
//! yeniden deneme yapılmaz.

use crate::cades::{cades_bes, digest_info_sha256, sertifika_coz, AnahtarTuru, Sertifika};
use crate::model::Sonuc;
use crate::paket::Imzaci;
use cryptoki::context::{CInitializeArgs, Pkcs11};
use cryptoki::error::{Error, RvError};
use cryptoki::mechanism::Mechanism;
use cryptoki::object::{Attribute, AttributeType, ObjectClass, ObjectHandle};
use cryptoki::session::{Session, UserType};
use cryptoki::slot::Slot;
use cryptoki::types::AuthPin;
use sha2::{Digest, Sha256};
use std::path::Path;

/// Token üzerindeki bir sertifika.
#[derive(Clone)]
pub struct TokenSertifika {
    pub slot: Slot,
    pub token_adi: String,
    /// CKA_ID: sertifikayı özel anahtarıyla eşleştirir
    pub kimlik: Vec<u8>,
    pub sertifika: Sertifika,
}

impl TokenSertifika {
    pub fn etiket(&self) -> String {
        format!("{} | {} (bitiş {}, {})", self.sertifika.ozne_adi, self.sertifika.yayinci_adi, self.sertifika.bitis, self.token_adi)
    }
}

fn hata(islem: &str, e: Error) -> String {
    let aciklama = match &e {
        Error::Pkcs11(RvError::PinIncorrect, _) => "PIN YANLIŞ. Tekrarlanan yanlış denemeler kartı kilitler!".to_string(),
        Error::Pkcs11(RvError::PinLocked, _) => "PIN kilitlenmiş. Kartın PUK kodu ile kilidini açmanız gerekir.".to_string(),
        Error::Pkcs11(RvError::PinLenRange | RvError::PinInvalid, _) => "PIN biçimi geçersiz.".to_string(),
        Error::Pkcs11(RvError::TokenNotPresent | RvError::DeviceRemoved, _) => "Token takılı değil.".to_string(),
        Error::LibraryLoading(_) => format!("PKCS#11 kütüphanesi yüklenemedi: {e}"),
        _ => e.to_string(),
    };
    format!("{islem}: {aciklama}")
}

/// Yüklemeden önce: dosya var mı, mimarisi programla uyuşuyor mu? Ayrıca sürücünün
/// klasörü arama yoluna eklenir ki yanındaki bağımlı DLL'ler bulunabilsin.
fn on_denetim(kutuphane: &Path) -> Sonuc<()> {
    if !kutuphane.is_file() {
        return Err(format!("Sürücü dosyası bulunamadı: {}", kutuphane.display()));
    }
    if cfg!(windows) {
        if let Some(makine) = pe_makinesi(kutuphane) {
            let (dll64, program64) = (makine == 0x8664 || makine == 0xAA64, cfg!(target_pointer_width = "64"));
            if dll64 != program64 {
                return Err(format!(
                    "Sürücü {} bit, program {} bit; birlikte çalışamazlar. Sürücünün {} bit sürümünü seçin{}.",
                    if dll64 { 64 } else { 32 },
                    if program64 { 64 } else { 32 },
                    if program64 { 64 } else { 32 },
                    if program64 {
                        " (genellikle C:\\Windows\\System32 altındadır; SysWOW64 altındakiler 32 bittir) ya da programı 32 bit derleyin: cargo build --release --target i686-pc-windows-msvc"
                    } else {
                        ""
                    }
                ));
            }
        }
    }
    if let Some(klasor) = kutuphane.parent().filter(|k| !k.as_os_str().is_empty()) {
        let mut yollar = vec![klasor.to_path_buf()];
        yollar.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).filter(|y| y != klasor));
        if let Ok(yeni) = std::env::join_paths(yollar) {
            std::env::set_var("PATH", yeni);
        }
    }
    Ok(())
}

/// Windows DLL (PE) başlığındaki işlemci türü: 0x8664 = x64, 0x14C = x86.
fn pe_makinesi(yol: &Path) -> Option<u16> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(yol).ok()?;
    let mut b = [0u8; 64];
    f.read_exact(&mut b).ok()?;
    if &b[..2] != b"MZ" {
        return None;
    }
    f.seek(SeekFrom::Start(u32::from_le_bytes([b[60], b[61], b[62], b[63]]) as u64)).ok()?;
    let mut pe = [0u8; 6];
    f.read_exact(&mut pe).ok()?;
    (&pe[..4] == b"PE\0\0").then(|| u16::from_le_bytes([pe[4], pe[5]]))
}

fn yukleme_hatasi(kutuphane: &Path, e: Error) -> String {
    let mut ayrinti = e.to_string();
    let mut kaynak = std::error::Error::source(&e);
    while let Some(k) = kaynak {
        if !ayrinti.contains(&k.to_string()) {
            ayrinti.push_str(&format!(" <- {k}"));
        }
        kaynak = k.source();
    }
    format!(
        "Sürücü yüklenemedi ({}): {ayrinti}. Dosya bir PKCS#11 kütüphanesi olmayabilir ya da bağımlı olduğu DLL'ler eksik olabilir; token sürücüsünün kurulu olduğundan emin olun.",
        kutuphane.display()
    )
}

/// C_Initialize(NULL): en eski ve en yaygın desteklenen başlatma biçimi.
fn parametresiz_baslat(kutuphane: &Path) -> Sonuc<()> {
    unsafe {
        let lib = cryptoki_sys::Pkcs11::new(kutuphane).map_err(|e| e.to_string())?;
        let mut liste: *mut cryptoki_sys::CK_FUNCTION_LIST = std::ptr::null_mut();
        let rv = lib.C_GetFunctionList(&mut liste);
        if rv != cryptoki_sys::CKR_OK || liste.is_null() {
            return Err(format!("C_GetFunctionList başarısız (0x{rv:X})"));
        }
        let baslat = (*liste).C_Initialize.ok_or("sürücüde C_Initialize yok")?;
        match baslat(std::ptr::null_mut()) {
            cryptoki_sys::CKR_OK | cryptoki_sys::CKR_CRYPTOKI_ALREADY_INITIALIZED => Ok(()),
            rv => Err(format!("C_Initialize hata kodu 0x{rv:X}")),
        }
    }
}

pub struct Token {
    ctx: Pkcs11,
    /// AKİS sürücüsü (akisp11): PIN 4-16 karakter olmalıdır
    akis: bool,
}

impl Token {
    /// Token sürücüsünün PKCS#11 kütüphanesini (.dll / .so) yükler ve başlatır.
    pub fn ac(kutuphane: &Path) -> Sonuc<Token> {
        on_denetim(kutuphane)?;
        let ctx = Pkcs11::new(kutuphane).map_err(|e| yukleme_hatasi(kutuphane, e))?;
        // AKİS sürücüsü (akisp11) C_Initialize'a NULL dışında verilen her parametreyi
        // CKR_ARGUMENTS_BAD ile reddeder; bu yüzden reddedilirse parametresiz başlatılır.
        match ctx.initialize(CInitializeArgs::OsThreads) {
            Ok(()) | Err(Error::Pkcs11(RvError::CryptokiAlreadyInitialized, _)) => {}
            Err(ilk) => parametresiz_baslat(kutuphane)
                .map_err(|e| format!("Sürücü başlatılamadı: {ilk} | Parametresiz deneme: {e}"))?,
        }
        let akis = kutuphane.file_name().map(|a| a.to_string_lossy().to_lowercase().contains("akis")).unwrap_or(false);
        Ok(Token { ctx, akis })
    }

    /// Takılı tüm token'lardaki sertifikaları listeler (PIN gerektirmez).
    pub fn sertifikalar(&self) -> Sonuc<Vec<TokenSertifika>> {
        let mut liste = vec![];
        for slot in self.ctx.get_slots_with_token().map_err(|e| hata("Token listesi", e))? {
            let token_adi = self.ctx.get_token_info(slot).map(|t| t.label().trim().to_string()).unwrap_or_default();
            let Ok(oturum) = self.ctx.open_ro_session(slot) else { continue };
            let nesneler = oturum.find_objects(&[Attribute::Class(ObjectClass::CERTIFICATE)]).unwrap_or_default();
            for n in nesneler {
                let (mut kimlik, mut der) = (vec![], vec![]);
                for a in oturum.get_attributes(n, &[AttributeType::Id, AttributeType::Value]).unwrap_or_default() {
                    match a {
                        Attribute::Id(v) => kimlik = v,
                        Attribute::Value(v) => der = v,
                        _ => {}
                    }
                }
                if let Ok(sertifika) = sertifika_coz(&der) {
                    liste.push(TokenSertifika { slot, token_adi: token_adi.clone(), kimlik, sertifika });
                }
            }
        }
        Ok(liste)
    }

    /// Seçilen sertifikanın token'ında oturum açar ve özel anahtarını bulur.
    pub fn imzaci(&self, secim: &TokenSertifika, pin: &str) -> Sonuc<TokenImzaci> {
        // PIN karta gönderilmeden önce denetlenir: biçimi bozuk bir PIN'i sürücü
        // "PIN yanlış" diye bildirir ve kullanıcıyı boşuna telaşlandırır.
        let uzunluk = pin.chars().count();
        if uzunluk < 4 || (self.akis && uzunluk > 16) {
            return Err(format!("{}: PIN {} karakter olmalıdır; karta gönderilmedi.", secim.token_adi, if self.akis { "4-16" } else { "en az 4" }));
        }
        if let Ok(bilgi) = self.ctx.get_token_info(secim.slot) {
            if bilgi.user_pin_locked() {
                return Err(format!("{}: PIN kilitli. Kartın PUK kodu ile kilidini açmanız gerekir.", secim.token_adi));
            }
            if bilgi.user_pin_final_try() {
                return Err(format!(
                    "{}: kartta SON PIN hakkı kalmış. Kartı kilitlememek için program deneme yapmıyor; önce kartın kendi yazılımıyla doğru PIN'i girerek sayacı sıfırlayın.",
                    secim.token_adi
                ));
            }
        }
        let oturum = self.ctx.open_ro_session(secim.slot).map_err(|e| hata("Token oturumu", e))?;
        let pin = AuthPin::new(pin.to_string());
        match oturum.login(UserType::User, Some(&pin)) {
            // Aynı token'da başka bir oturum zaten giriş yaptıysa sorun değil.
            Ok(()) | Err(Error::Pkcs11(RvError::UserAlreadyLoggedIn, _)) => {}
            Err(e) => return Err(hata(&format!("{} için giriş", secim.token_adi), e)),
        }
        let anahtar = oturum
            .find_objects(&[Attribute::Class(ObjectClass::PRIVATE_KEY), Attribute::Id(secim.kimlik.clone())])
            .map_err(|e| hata("Özel anahtar araması", e))?
            .into_iter()
            .next()
            .ok_or_else(|| format!("{}: sertifikaya ait özel anahtar token'da bulunamadı.", secim.sertifika.ozne_adi))?;
        let her_imzada_pin = matches!(
            oturum.get_attributes(anahtar, &[AttributeType::AlwaysAuthenticate]).ok().and_then(|a| a.into_iter().next()),
            Some(Attribute::AlwaysAuthenticate(true))
        );
        Ok(TokenImzaci { oturum, anahtar, sertifika: secim.sertifika.clone(), pin, her_imzada_pin })
    }
}

pub struct TokenImzaci {
    oturum: Session,
    anahtar: ObjectHandle,
    sertifika: Sertifika,
    pin: AuthPin,
    her_imzada_pin: bool,
}

impl TokenImzaci {
    /// İmzalanacak özniteliklerin ham imzasını token'a attırır.
    ///
    /// Önce tek parçalı "ham" mekanizmalar denenir: özet programda alınır, karta
    /// yalnız özet gider (RSA için CKM_RSA_PKCS + DigestInfo, EC için CKM_ECDSA).
    /// AKİS sürücüsünün C_SignInit'i yalnızca bunları (ve RSA-PSS'i) kabul eder;
    /// CKM_SHA256_RSA_PKCS gibi özetli mekanizmalar CKR_MECHANISM_INVALID döndürür.
    fn ham_imza(&self, veri: &[u8]) -> Sonuc<Vec<u8>> {
        let (ham_mek, girdi, ozetli_mek) = match self.sertifika.anahtar {
            AnahtarTuru::Rsa => (Mechanism::RsaPkcs, digest_info_sha256(veri), Mechanism::Sha256RsaPkcs),
            AnahtarTuru::Ec => (Mechanism::Ecdsa, Sha256::digest(veri).to_vec(), Mechanism::EcdsaSha256),
        };
        match self.oturum.sign(&ham_mek, self.anahtar, &girdi) {
            // Yalnız özetli mekanizmayı destekleyen kartlar
            Err(Error::Pkcs11(RvError::MechanismInvalid, _)) => self.oturum.sign(&ozetli_mek, self.anahtar, veri),
            // Her imzada kimlik doğrulaması isteyen anahtarlar (CKA_ALWAYS_AUTHENTICATE):
            // işlem başlatılır, PIN yeniden sunulur, sonra imza alınır.
            Err(Error::Pkcs11(RvError::UserNotLoggedIn, _)) if self.her_imzada_pin => {
                self.oturum.sign_init(&ozetli_mek, self.anahtar).map_err(|e| hata("İmza", e))?;
                self.oturum.login(UserType::ContextSpecific, Some(&self.pin)).map_err(|e| hata("İmza onayı", e))?;
                self.oturum.sign_update(veri).map_err(|e| hata("İmza", e))?;
                self.oturum.sign_final()
            }
            s => s,
        }
        .map_err(|e| hata("İmza", e))
    }
}

impl Imzaci for TokenImzaci {
    fn imzala(&mut self, veri: &[u8]) -> Sonuc<Vec<u8>> {
        let sertifika = self.sertifika.clone();
        cades_bes(veri, &sertifika, &mut |imzalanacak| self.ham_imza(imzalanacak))
    }
}

/// Yaygın token sürücülerinin PKCS#11 kütüphaneleri arasından kurulu olan ilkini bulur.
pub fn kutuphane_bul() -> Option<String> {
    let adaylar: &[&str] = if cfg!(windows) {
        &[
            "C:\\Windows\\System32\\akisp11.dll",   // AKİS (TÜBİTAK) kartları
            "C:\\Windows\\System32\\eTPKCS11.dll",  // SafeNet eToken
            "C:\\Windows\\System32\\aetpkss1.dll",  // SafeSign / G&D
            "C:\\Windows\\System32\\siecap11.dll",  // Siemens CardOS
            "C:\\Windows\\System32\\cmP11.dll",     // Charismathics
        ]
    } else if cfg!(target_os = "macos") {
        &["/usr/local/lib/libakisp11.dylib", "/usr/local/lib/libeTPkcs11.dylib"]
    } else {
        &["/usr/lib/libakisp11.so", "/usr/lib/libeTPkcs11.so", "/usr/lib/softhsm/libsofthsm2.so"]
    };
    adaylar.iter().find(|a| Path::new(a).exists()).map(|a| a.to_string())
}
