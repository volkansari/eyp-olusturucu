# e-Yazışma Paketi Oluşturucu (Rust)

e-Yazışma Teknik Rehberi Sürüm 2.1'e göre şifresiz e-Yazışma Paketi (`.eyp`) üretir.
Üst yazı ve ekler arayüzden seçilir, üstveri formdan girilir, paket USB token /
akıllı kart ile (PKCS#11) imzalanır ve mühürlenir.

## Derleme

Güncel bir Rust kurulumu gerekir (https://rustup.rs, ardından `rustup update`).

    cargo build --release

Çıktılar `target/release/` altındadır: `eyp` (arayüz) ve `eyp-cli` (komut satırı).
Windows'ta `eyp.exe` konsol penceresi açmadan çalışır.

### 32 bit / 64 bit

Program ile token sürücüsü (DLL) aynı mimaride olmalıdır. Yukarıdaki komut 64 bit
program üretir; bu program yalnız 64 bit sürücüyü yükleyebilir (64 bit Windows'ta
`C:\Windows\System32\akisp11.dll`). Elinizde yalnız 32 bit sürücü varsa programı
32 bit derleyin:

    rustup target add i686-pc-windows-msvc
    cargo build --release --target i686-pc-windows-msvc

(çıktı: `target\i686-pc-windows-msvc\release\eyp.exe`)

### AKİS sürücüsü (akisp11.dll) notları

Sürücünün 2.6.4.2 sürümü incelenerek kod buna göre düzenlenmiştir:

* `C_Initialize` yalnız parametresiz (NULL) çağrıyı kabul eder; program önce
  standart biçimi dener, reddedilirse parametresiz başlatır.
* İmzada yalnız `CKM_RSA_PKCS`, `CKM_RSA_PKCS_PSS` ve `CKM_ECDSA` desteklenir; özet
  programda alınır, karta yalnız özet gönderilir.
* PIN 4-16 karakter olmalıdır; program bu aralık dışındaki PIN'i karta göndermez.
* Kart "son PIN hakkı" veya "kilitli" bildirirse program giriş denemesi yapmaz.

## Kullanım

1. **Belge**: konu, üst yazı (PDF/A), belge sayısı ve tarihi, oluşturan kurum.
2. **Dağıtım**: üst yazıdaki tüm dağıtımlar.
3. **Ekler**: dosyalar, fiziksel ekler, harici referanslar.
4. **İlgiler** ve 5. **İmzalayanlar**: üst yazıdaki ilgi ve imza bilgileri.
6. **Paketle**: token sürücüsünü (ör. `C:\Windows\System32\akisp11.dll`) seçin,
   sertifikaları listeleyin, e-imza ve e-mühür sertifikasını seçip PIN'i girin.
   Paket `[Belge Id].eyp` adıyla yazılır ve ardından otomatik denetlenir.

Form `Kaydet…` ile JSON olarak saklanıp `Aç…` ile (veya `eyp belge.json`) geri
yüklenebilir. `Paket denetle…` var olan bir paketin yapısını ve özetlerini denetler.

Komut satırı:

    eyp-cli liste   <pkcs11-kütüphanesi>
    set EYP_PIN=...            (Linux/macOS: export EYP_PIN=...)
    eyp-cli olustur ornek_belge.json --surucu <pkcs11-kütüphanesi> --imza 0 --muhur 1
    eyp-cli dogrula paket.eyp

## Sınırlar

* İmza ve mühür **CAdES-BES** düzeyindedir (zaman damgası ve iptal bilgisi içermez).
  Rehber e-imza için CAdES-X Long, e-mühür için CAdES-A ister; bu düzeye yükseltme
  zaman damgası hizmeti ve OCSP/SİL erişimi gerektirir ve bu programda yoktur.
* Paraf imzası, şifreli paket (`.eyps`) ve güncelleme paketi (`.eypg`) üretilmez.
* Üst yazının PDF olduğu denetlenir; PDF/A uygunluğu denetlenmez (yalnız uyarı).
* Arayüzde bulunmayan alanlar (ilgililer, HEYS kodları, diğer dosya planları,
  yetki devreden / vekâlet veren) JSON dosyasından okunur ve pakete yazılır.
* Kök eleman adları (`UstVeri`, `NihaiUstVeri`) `src/xml.rs` başındadır; resmî XSD
  ile karşılaştırmanız önerilir.

## Kaynak düzeni

    src/model.rs   belge tanımı (form / JSON)
    src/xml.rs     Üstveri, Nihai Üstveri, özetler, Core, ilişkiler
    src/cades.rs   ASN.1 yardımcıları, sertifika okuma, CAdES-BES
    src/token.rs   PKCS#11 (token) erişimi
    src/paket.rs   paket oluşturma ve denetim
    src/main.rs    arayüz        src/bin/eyp-cli.rs   komut satırı

git init
git branch -M main
git add .
git commit -m "e-Yazisma Paketi olusturucu (Rust, GUI, PKCS#11)"
git remote add origin https://github.com/volkansari/eyp-olusturucu.git
git push -u origin main