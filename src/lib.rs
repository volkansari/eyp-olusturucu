//! e-Yazışma Paketi (EYP) oluşturucu — e-Yazışma Teknik Rehberi Sürüm 2.1.
//!
//! * `model`  : belge tanımı (form / JSON)
//! * `xml`    : Üstveri, Nihai Üstveri, özetler, Core, ilişkiler
//! * `cades`  : ASN.1 yardımcıları ve tümleşik CAdES-BES imzası
//! * `token`  : USB token / akıllı kart (PKCS#11)
//! * `paket`  : paketin oluşturulması ve yapısal doğrulaması

pub mod cades;
pub mod model;
pub mod paket;
pub mod token;
pub mod xml;

/// K.80: paket içindeki tüm Id değerleri büyük harf olmalıdır.
pub fn yeni_id() -> String {
    uuid::Uuid::new_v4().to_string().to_uppercase()
}
