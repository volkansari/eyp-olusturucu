//! e-Yazışma Paketi oluşturucu — grafik arayüz.
//!
//! Üst yazı ve ekler arayüzden seçilir, üstveri formdan girilir, paket
//! USB token / akıllı kart (PKCS#11) ile imzalanıp mühürlenir.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use eyp::model::*;
use eyp::paket;
use eyp::token::{self, Token, TokenSertifika};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

const GENISLIK: f32 = 430.0;
const TURUNCU: egui::Color32 = egui::Color32::from_rgb(190, 110, 0);
const KIRMIZI: egui::Color32 = egui::Color32::from_rgb(200, 40, 40);

#[derive(Clone, Copy, PartialEq)]
enum Sekme {
    Belge,
    Dagitim,
    Ekler,
    Ilgiler,
    Imzalar,
    Paketle,
}

enum Mesaj {
    Gunluk(String),
    Bitti(Result<PathBuf, String>),
}

struct Uyg {
    belge: Belge,
    sekme: Sekme,
    /// Açık olan belge tanımı (JSON); göreli dosya yolları buna göre çözülür
    proje: Option<PathBuf>,
    surucu: String,
    sertifikalar: Vec<TokenSertifika>,
    imza_sec: usize,
    muhur_sec: usize,
    pin: String,
    muhur_pin: String,
    cikti_klasoru: String,
    gunluk: Vec<String>,
    is: Option<Receiver<Mesaj>>,
}

impl Default for Uyg {
    fn default() -> Self {
        Uyg {
            belge: Belge::default(),
            sekme: Sekme::Belge,
            proje: None,
            surucu: token::kutuphane_bul().unwrap_or_default(),
            sertifikalar: vec![],
            imza_sec: 0,
            muhur_sec: 0,
            pin: String::new(),
            muhur_pin: String::new(),
            cikti_klasoru: String::new(),
            gunluk: vec![],
            is: None,
        }
    }
}

// ------------------------------------------------------------ form parçaları

fn metin(ui: &mut egui::Ui, etiket: &str, deger: &mut String) {
    ipuclu(ui, etiket, deger, "");
}

fn ipuclu(ui: &mut egui::Ui, etiket: &str, deger: &mut String, ipucu: &str) {
    ui.label(etiket);
    ui.add(egui::TextEdit::singleline(deger).desired_width(GENISLIK).hint_text(ipucu));
    ui.end_row();
}

fn secim(ui: &mut egui::Ui, id: &str, deger: &mut String, secenekler: &[(&str, &str)]) {
    let secili = secenekler.iter().find(|(k, _)| *k == deger.as_str()).map(|(_, a)| *a).unwrap_or("?");
    egui::ComboBox::from_id_salt(id).selected_text(secili).show_ui(ui, |ui| {
        for (kod, ad) in secenekler {
            ui.selectable_value(deger, kod.to_string(), *ad);
        }
    });
}

fn iletisim_ui(ui: &mut egui::Ui, v: &mut Iletisim) {
    ui.collapsing("İletişim bilgileri (isteğe bağlı)", |ui| {
        egui::Grid::new("iletisim").num_columns(2).show(ui, |ui| {
            metin(ui, "Telefon", &mut v.telefon);
            metin(ui, "E-posta", &mut v.e_posta);
            metin(ui, "KEP adresi", &mut v.kep_adresi);
            metin(ui, "Faks", &mut v.faks);
            metin(ui, "İnternet adresi", &mut v.web_adresi);
            metin(ui, "Adres", &mut v.adres);
            metin(ui, "İlçe", &mut v.ilce);
            metin(ui, "İl", &mut v.il);
            metin(ui, "Ülke", &mut v.ulke);
        });
    });
}

fn gercek_ui(ui: &mut egui::Ui, v: &mut GercekSahis) {
    egui::Grid::new("gercek").num_columns(2).show(ui, |ui| {
        metin(ui, "Adı *", &mut v.ilk_adi);
        metin(ui, "İkinci adı", &mut v.ikinci_adi);
        metin(ui, "Soyadı *", &mut v.soyadi);
        metin(ui, "Unvan", &mut v.unvan);
        metin(ui, "Görev", &mut v.gorev);
        metin(ui, "T.C. kimlik no", &mut v.tckn);
    });
}

fn taraf_ui(ui: &mut egui::Ui, v: &mut Taraf) {
    ui.horizontal(|ui| {
        ui.selectable_value(&mut v.tur, TarafTuru::Kurum, "Kurum / kuruluş");
        ui.selectable_value(&mut v.tur, TarafTuru::Gercek, "Gerçek kişi");
        ui.selectable_value(&mut v.tur, TarafTuru::Tuzel, "Tüzel kişi");
    });
    match v.tur {
        TarafTuru::Kurum => {
            egui::Grid::new("kurum").num_columns(2).show(ui, |ui| {
                ipuclu(ui, "DETSİS no *", &mut v.kurum.kkk, "Kurumun Devlet Teşkilatı Numarası");
                metin(ui, "Kurum adı", &mut v.kurum.adi);
                ipuclu(ui, "Birim DETSİS no", &mut v.kurum.birim_kkk, "isteğe bağlı");
            });
            iletisim_ui(ui, &mut v.kurum.iletisim);
        }
        TarafTuru::Gercek => {
            gercek_ui(ui, &mut v.gercek);
            iletisim_ui(ui, &mut v.gercek.iletisim);
        }
        TarafTuru::Tuzel => {
            egui::Grid::new("tuzel").num_columns(2).show(ui, |ui| {
                ipuclu(ui, "MERSİS no *", &mut v.tuzel.id, "tüzel kişinin tekil numarası");
                metin(ui, "Adı", &mut v.tuzel.adi);
            });
            iletisim_ui(ui, &mut v.tuzel.iletisim);
        }
    }
}

fn dosya_adi(yol: &str) -> String {
    Path::new(yol).file_name().map(|a| a.to_string_lossy().into_owned()).unwrap_or_default()
}

fn ek_etiketi(sira: usize, ek: &Ek) -> String {
    let ad = if !ek.ad.trim().is_empty() { ek.ad.clone() } else { dosya_adi(&ek.dosya) };
    format!("Ek-{} {}", sira + 1, ad)
}

/// Liste başlığı ve sağında "Sil" düğmesi; silinmesi istendiyse true döner.
fn baslik_sil(ui: &mut egui::Ui, baslik: &str) -> bool {
    ui.horizontal(|ui| {
        ui.strong(baslik);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.button("Sil").clicked()).inner
    })
    .inner
}

// ------------------------------------------------------------------ sekmeler

impl Uyg {
    fn belge_sekmesi(&mut self, ui: &mut egui::Ui) {
        let b = &mut self.belge;
        ui.heading("Belge");
        egui::Grid::new("belge").num_columns(2).show(ui, |ui| {
            metin(ui, "Konu *", &mut b.konu);

            ui.label("Üst yazı (PDF/A) *");
            ui.horizontal(|ui| {
                if ui.button("Dosya seç…").clicked() {
                    if let Some(y) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file() {
                        b.ust_yazi = y.to_string_lossy().into_owned();
                    }
                }
                let ad = if b.ust_yazi.is_empty() { "(seçilmedi)".to_string() } else { dosya_adi(&b.ust_yazi) };
                ui.label(ad).on_hover_text(b.ust_yazi.as_str());
            });
            ui.end_row();

            ipuclu(ui, "Belge sayısı *", &mut b.belge_no, "E-12345678-900-4752");

            ui.label("Belge tarihi *");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut b.tarih).desired_width(200.0).hint_text("27.11.2026 14:30"));
                if ui.button("Şimdi").clicked() {
                    b.tarih = chrono::Local::now().format("%d.%m.%Y %H:%M").to_string();
                }
            });
            ui.end_row();

            ui.label("Güvenlik kodu");
            secim(ui, "guvenlik", &mut b.guvenlik_kodu, &GUVENLIK_KODLARI);
            ui.end_row();

            metin(ui, "Doğrulama adresi *", &mut b.dogrulama_adresi);
            ipuclu(ui, "Dil", &mut b.dil, "tur");
            ipuclu(ui, "Belge Id", &mut b.belge_id, "boş bırakılırsa otomatik üretilir");
        });

        ui.add_space(10.0);
        ui.heading("Oluşturan");
        ui.push_id("olusturan", |ui| taraf_ui(ui, &mut b.olusturan));

        ui.add_space(10.0);
        ui.collapsing("Standart dosya planı (isteğe bağlı)", |ui| {
            egui::Grid::new("sdp").num_columns(2).show(ui, |ui| {
                ipuclu(ui, "Kod", &mut b.ana_sdp.kod, "900");
                metin(ui, "Ad", &mut b.ana_sdp.ad);
            });
        });
    }

    fn dagitim_sekmesi(&mut self, ui: &mut egui::Ui) {
        ui.heading("Dağıtım listesi");
        ui.label("Üst yazıdaki dağıtımların tümü burada yer almalıdır.");
        let ekler: Vec<(String, String)> =
            self.belge.ekler.iter().enumerate().map(|(i, e)| (e.id.to_uppercase(), ek_etiketi(i, e))).collect();
        let mut sil = None;
        for (i, d) in self.belge.dagitimlar.iter_mut().enumerate() {
            ui.push_id(("dagitim", i), |ui| {
                ui.group(|ui| {
                    if baslik_sil(ui, &format!("{}. dağıtım", i + 1)) {
                        sil = Some(i);
                    }
                    taraf_ui(ui, &mut d.taraf);
                    ui.horizontal(|ui| {
                        ui.label("Tür");
                        secim(ui, "tur", &mut d.dagitim_turu, &DAGITIM_TURLERI);
                        ui.label("İvedilik");
                        secim(ui, "ivedilik", &mut d.ivedilik, &IVEDILIKLER);
                        if d.ivedilik == "GNL" {
                            ui.label("Miat *");
                            ui.add(egui::TextEdit::singleline(&mut d.miat).desired_width(90.0).hint_text("P7D"))
                                .on_hover_text("Süre: P7D = 7 gün, P1M = 1 ay, PT48H = 48 saat");
                        }
                    });
                    if !ekler.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Bu dağıtıma konulmayan ekler:");
                            for (id, etiket) in &ekler {
                                let mut secili = d.konulmamis_ekler.iter().any(|k| k.eq_ignore_ascii_case(id));
                                if ui.checkbox(&mut secili, etiket.as_str()).changed() {
                                    d.konulmamis_ekler.retain(|k| !k.eq_ignore_ascii_case(id));
                                    if secili {
                                        d.konulmamis_ekler.push(id.clone());
                                    }
                                }
                            }
                        });
                    }
                });
            });
        }
        if let Some(i) = sil {
            self.belge.dagitimlar.remove(i);
        }
        if ui.button("+ Dağıtım ekle").clicked() {
            self.belge.dagitimlar.push(Dagitim::default());
        }
    }

    fn ekler_sekmesi(&mut self, ui: &mut egui::Ui) {
        ui.heading("Ekler");
        ui.horizontal(|ui| {
            if ui.button("+ Dosya ekle…").clicked() {
                for y in rfd::FileDialog::new().pick_files().unwrap_or_default() {
                    self.belge.ekler.push(Ek { dosya: y.to_string_lossy().into_owned(), ..Ek::default() });
                }
            }
            if ui.button("+ Fiziksel ek").clicked() {
                self.belge.ekler.push(Ek { tur: "FZK".into(), ..Ek::default() });
            }
            if ui.button("+ Harici referans").clicked() {
                self.belge.ekler.push(Ek { tur: "HRF".into(), ..Ek::default() });
            }
        });
        ui.label("Dosyalar pakete özgün hâlleriyle eklenir. Sıra numarası listedeki sıradır.");

        let (mut sil, mut yukari) = (None, None);
        for (i, ek) in self.belge.ekler.iter_mut().enumerate() {
            ui.push_id(("ek", i), |ui| {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        let tur = EK_TURLERI.iter().find(|(k, _)| *k == ek.tur).map(|(_, a)| *a).unwrap_or("?");
                        ui.strong(format!("Ek-{}", i + 1));
                        ui.label(tur);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Sil").clicked() {
                                sil = Some(i);
                            }
                            if i > 0 && ui.button("Yukarı").clicked() {
                                yukari = Some(i);
                            }
                        });
                    });
                    egui::Grid::new("ek").num_columns(2).show(ui, |ui| {
                        if ek.tur == "DED" {
                            ui.label("Dosya *");
                            ui.horizontal(|ui| {
                                if ui.button("Değiştir…").clicked() {
                                    if let Some(y) = rfd::FileDialog::new().pick_file() {
                                        ek.dosya = y.to_string_lossy().into_owned();
                                    }
                                }
                                ui.label(dosya_adi(&ek.dosya)).on_hover_text(ek.dosya.as_str());
                            });
                            ui.end_row();
                        }
                        metin(ui, "Ek adı", &mut ek.ad);
                        if ek.tur == "HRF" {
                            ipuclu(ui, "Adres (URI) *", &mut ek.referans, "https://…");
                        }
                        ipuclu(ui, "Belge sayısı", &mut ek.belge_no, "ek resmî bir belgeyse");
                        if ek.tur == "DED" {
                            ui.label("");
                            ui.checkbox(&mut ek.imzali, "İmzalı ek (paket özetine girer)")
                                .on_hover_text("İşareti kaldırırsanız dosya 'İmzasız Ek' olarak eklenir ve imza kapsamına girmez.");
                            ui.end_row();
                        }
                    });
                });
            });
        }
        if let Some(i) = yukari {
            self.belge.ekler.swap(i, i - 1);
        }
        if let Some(i) = sil {
            let id = self.belge.ekler.remove(i).id;
            // Silinen eke yapılan atıflar da temizlenir.
            for d in &mut self.belge.dagitimlar {
                d.konulmamis_ekler.retain(|k| !k.eq_ignore_ascii_case(&id));
            }
            for g in &mut self.belge.ilgiler {
                if g.ek_id.eq_ignore_ascii_case(&id) {
                    g.ek_id.clear();
                }
            }
        }
    }

    fn ilgiler_sekmesi(&mut self, ui: &mut egui::Ui) {
        ui.heading("İlgiler");
        let ekler: Vec<(String, String)> =
            self.belge.ekler.iter().enumerate().map(|(i, e)| (e.id.to_uppercase(), ek_etiketi(i, e))).collect();
        let mut sil = None;
        for (i, g) in self.belge.ilgiler.iter_mut().enumerate() {
            ui.push_id(("ilgi", i), |ui| {
                ui.group(|ui| {
                    if baslik_sil(ui, &format!("İlgi {}", g.etiket)) {
                        sil = Some(i);
                    }
                    egui::Grid::new("ilgi").num_columns(2).show(ui, |ui| {
                        ipuclu(ui, "Etiket *", &mut g.etiket, "a");
                        metin(ui, "Belge sayısı", &mut g.belge_no);
                        ipuclu(ui, "Tarih", &mut g.tarih, "02.10.2026");
                        metin(ui, "Açıklama / ad", &mut g.ad);
                        if !ekler.is_empty() {
                            ui.label("Pakette ek olarak");
                            let secili = ekler.iter().find(|(id, _)| id.eq_ignore_ascii_case(&g.ek_id)).map(|(_, e)| e.clone()).unwrap_or_else(|| "(yok)".into());
                            egui::ComboBox::from_id_salt("ilgi_ek").selected_text(secili).show_ui(ui, |ui| {
                                ui.selectable_value(&mut g.ek_id, String::new(), "(yok)");
                                for (id, etiket) in &ekler {
                                    ui.selectable_value(&mut g.ek_id, id.clone(), etiket.as_str());
                                }
                            });
                            ui.end_row();
                        }
                    });
                });
            });
        }
        if let Some(i) = sil {
            self.belge.ilgiler.remove(i);
        }
        if ui.button("+ İlgi ekle").clicked() {
            let etiket = ((b'a' + (self.belge.ilgiler.len() as u8).min(25)) as char).to_string();
            self.belge.ilgiler.push(Ilgi { etiket, ..Ilgi::default() });
        }
    }

    fn imzalar_sekmesi(&mut self, ui: &mut egui::Ui) {
        ui.heading("Belgeyi imzalayanlar");
        ui.label("Üst yazıdaki imza bilgileridir (Nihai Üstveri). Elektronik imzanın kendisi 'Paketle' sekmesinde atılır.");
        let mut sil = None;
        for (i, im) in self.belge.imzalar.iter_mut().enumerate() {
            ui.push_id(("imza", i), |ui| {
                ui.group(|ui| {
                    if baslik_sil(ui, &format!("{}. imza", i + 1)) {
                        sil = Some(i);
                    }
                    gercek_ui(ui, &mut im.imzalayan);
                    egui::Grid::new("imza").num_columns(2).show(ui, |ui| {
                        metin(ui, "Makam", &mut im.makam);
                        ipuclu(ui, "Amaç", &mut im.amac, "Onay");
                        ipuclu(ui, "İmza tarihi", &mut im.tarih, "27.11.2026 14:30");
                    });
                });
            });
        }
        if let Some(i) = sil {
            self.belge.imzalar.remove(i);
        }
        if ui.button("+ İmza ekle").clicked() {
            self.belge.imzalar.push(Imza::default());
        }
    }

    fn sertifikalari_listele(&mut self) {
        match Token::ac(Path::new(self.surucu.trim())).and_then(|t| t.sertifikalar()) {
            Ok(l) => {
                self.gunluk.push(format!("{} sertifika bulundu.", l.len()));
                self.sertifikalar = l;
                self.imza_sec = 0;
                self.muhur_sec = 0;
            }
            Err(e) => self.gunluk.push(format!("HATA: {e}")),
        }
    }

    fn sertifika_secimi(ui: &mut egui::Ui, etiket: &str, id: &str, liste: &[TokenSertifika], sec: &mut usize) {
        ui.label(etiket);
        egui::ComboBox::from_id_salt(id).width(GENISLIK).selected_text(liste[*sec].etiket()).show_ui(ui, |ui| {
            for (i, s) in liste.iter().enumerate() {
                ui.selectable_value(sec, i, s.etiket());
            }
        });
        ui.end_row();
    }

    fn paketle_sekmesi(&mut self, ui: &mut egui::Ui) {
        let calisiyor = self.is.is_some();
        let mut listele = false;
        ui.heading("Token ile imzala ve paketle");
        egui::Grid::new("token").num_columns(2).show(ui, |ui| {
            ui.label("Token sürücüsü (PKCS#11)");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.surucu).desired_width(GENISLIK - 70.0).hint_text("örn. C:\\Windows\\System32\\akisp11.dll"));
                if ui.button("Seç…").clicked() {
                    if let Some(y) = rfd::FileDialog::new().add_filter("PKCS#11 kütüphanesi", &["dll", "so", "dylib"]).pick_file() {
                        self.surucu = y.to_string_lossy().into_owned();
                    }
                }
            });
            ui.end_row();

            ui.label("");
            listele = ui.add_enabled(!calisiyor && !self.surucu.trim().is_empty(), egui::Button::new("Token'daki sertifikaları listele")).clicked();
            ui.end_row();

            if !self.sertifikalar.is_empty() {
                Self::sertifika_secimi(ui, "e-İmza sertifikası", "imza_s", &self.sertifikalar, &mut self.imza_sec);
                Self::sertifika_secimi(ui, "e-Mühür sertifikası", "muhur_s", &self.sertifikalar, &mut self.muhur_sec);
                let ayri_token = self.sertifikalar[self.imza_sec].slot != self.sertifikalar[self.muhur_sec].slot;
                ui.label(if ayri_token { "e-İmza PIN" } else { "PIN" });
                ui.add(egui::TextEdit::singleline(&mut self.pin).password(true).desired_width(140.0));
                ui.end_row();
                if ayri_token {
                    ui.label("e-Mühür PIN");
                    ui.add(egui::TextEdit::singleline(&mut self.muhur_pin).password(true).desired_width(140.0));
                    ui.end_row();
                }
            }

            ui.label("Çıktı klasörü");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.cikti_klasoru).desired_width(GENISLIK - 70.0).hint_text("boşsa üst yazının klasörü"));
                if ui.button("Seç…").clicked() {
                    if let Some(y) = rfd::FileDialog::new().pick_folder() {
                        self.cikti_klasoru = y.to_string_lossy().into_owned();
                    }
                }
            });
            ui.end_row();
        });
        if listele {
            self.sertifikalari_listele();
        }

        ui.add_space(6.0);
        ui.colored_label(TURUNCU, "PIN'i dikkatle girin: art arda yanlış denemeler kartı kilitler. Program yanlış PIN'i yeniden denemez.");
        ui.add_space(6.0);

        let hazir = !calisiyor && !self.sertifikalar.is_empty() && !self.pin.is_empty();
        ui.horizontal(|ui| {
            if ui.add_enabled(hazir, egui::Button::new("  Paketi oluştur ve imzala  ")).clicked() {
                self.baslat(ui.ctx().clone());
            }
            if calisiyor {
                ui.spinner();
                ui.label("Token bekleniyor…");
            }
        });

        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("İşlem günlüğü");
            if ui.small_button("Temizle").clicked() {
                self.gunluk.clear();
            }
        });
        for satir in &self.gunluk {
            if satir.starts_with("HATA") {
                ui.colored_label(KIRMIZI, satir.as_str());
            } else if satir.starts_with("UYARI") {
                ui.colored_label(TURUNCU, satir.as_str());
            } else {
                ui.label(satir.as_str());
            }
        }
    }

    // -------------------------------------------------------------- işlemler

    fn kok(&self) -> PathBuf {
        self.proje.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
    }

    /// İmzalama token'ı bekletebileceği için arayüzü kilitlememek üzere ayrı iş parçacığında yapılır.
    fn baslat(&mut self, ctx: egui::Context) {
        let (belge, kok, surucu) = (self.belge.clone(), self.kok(), self.surucu.trim().to_string());
        let (imza_s, muhur_s) = (self.sertifikalar[self.imza_sec].clone(), self.sertifikalar[self.muhur_sec].clone());
        // PIN'ler alanlardan alınır ve alanlar hemen temizlenir.
        let pin = std::mem::take(&mut self.pin);
        let muhur_pin = std::mem::take(&mut self.muhur_pin);
        let muhur_pin = if imza_s.slot == muhur_s.slot { pin.clone() } else { muhur_pin };
        let klasor = if !self.cikti_klasoru.trim().is_empty() {
            PathBuf::from(self.cikti_klasoru.trim())
        } else {
            Path::new(&belge.ust_yazi).parent().filter(|p| p.is_absolute()).map(Path::to_path_buf).unwrap_or_else(|| kok.clone())
        };
        let (tx, rx) = channel();
        self.is = Some(rx);
        self.gunluk.push("--- Paket oluşturma başladı ---".into());
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let sonuc = (|| -> Sonuc<PathBuf> {
                let token = Token::ac(Path::new(&surucu))?;
                let mut imza = token.imzaci(&imza_s, &pin)?;
                let mut muhur = token.imzaci(&muhur_s, &muhur_pin)?;
                let s = paket::olustur(&belge, &kok, &mut imza, &mut muhur, &mut |m| {
                    let _ = tx2.send(Mesaj::Gunluk(m.to_string()));
                })?;
                for u in &s.uyarilar {
                    let _ = tx2.send(Mesaj::Gunluk(format!("UYARI: {u}")));
                }
                // K.64, K.66: [Paket Id].eyp
                let cikti = klasor.join(format!("{}.eyp", s.belge_id));
                std::fs::write(&cikti, &s.eyp).map_err(|e| format!("{} yazılamadı: {e}", cikti.display()))?;
                let (hatalar, _) = paket::dogrula(&s.eyp);
                for h in hatalar {
                    let _ = tx2.send(Mesaj::Gunluk(format!("HATA (denetim): {h}")));
                }
                Ok(cikti)
            })();
            let _ = tx.send(Mesaj::Bitti(sonuc));
            ctx.request_repaint();
        });
    }

    fn mesajlari_al(&mut self) {
        let Some(rx) = &self.is else { return };
        let mut bitti = false;
        for m in rx.try_iter() {
            match m {
                Mesaj::Gunluk(s) => self.gunluk.push(s),
                Mesaj::Bitti(Ok(yol)) => {
                    self.gunluk.push(format!("Paket yazıldı: {}", yol.display()));
                    bitti = true;
                }
                Mesaj::Bitti(Err(e)) => {
                    self.gunluk.push(format!("HATA: {e}"));
                    bitti = true;
                }
            }
        }
        if bitti {
            self.is = None;
        }
    }

    fn ac(&mut self) {
        let Some(yol) = rfd::FileDialog::new().add_filter("Belge tanımı", &["json"]).pick_file() else { return };
        self.yukle(yol);
    }

    fn yukle(&mut self, yol: PathBuf) {
        match std::fs::read_to_string(&yol).map_err(|e| e.to_string()).and_then(|m| serde_json::from_str::<Belge>(&m).map_err(|e| e.to_string())) {
            Ok(b) => {
                self.belge = b;
                self.proje = Some(yol);
            }
            Err(e) => self.hata_goster(format!("Dosya açılamadı: {e}")),
        }
    }

    fn kaydet(&mut self) {
        let ad = self.proje.as_ref().and_then(|p| p.file_name()).map(|a| a.to_string_lossy().into_owned()).unwrap_or_else(|| "belge.json".into());
        let Some(yol) = rfd::FileDialog::new().add_filter("Belge tanımı", &["json"]).set_file_name(ad).save_file() else { return };
        match serde_json::to_string_pretty(&self.belge).map_err(|e| e.to_string()).and_then(|m| std::fs::write(&yol, m).map_err(|e| e.to_string())) {
            Ok(()) => self.proje = Some(yol),
            Err(e) => self.hata_goster(format!("Kaydedilemedi: {e}")),
        }
    }

    fn paket_denetle(&mut self) {
        let Some(yol) = rfd::FileDialog::new().add_filter("e-Yazışma Paketi", &["eyp"]).pick_file() else { return };
        self.sekme = Sekme::Paketle;
        self.gunluk.push(format!("--- Denetim: {} ---", yol.display()));
        match std::fs::read(&yol) {
            Err(e) => self.gunluk.push(format!("HATA: {e}")),
            Ok(veri) => {
                let (hatalar, bilgiler) = paket::dogrula(&veri);
                self.gunluk.extend(bilgiler);
                let temiz = hatalar.is_empty();
                self.gunluk.extend(hatalar.into_iter().map(|h| format!("HATA: {h}")));
                if temiz {
                    self.gunluk.push("Yapı ve özetler tutarlı (imza/mühür sertifikaları doğrulanmadı).".into());
                }
            }
        }
    }

    fn hata_goster(&mut self, mesaj: String) {
        self.sekme = Sekme::Paketle;
        self.gunluk.push(format!("HATA: {mesaj}"));
    }
}

impl eframe::App for Uyg {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.mesajlari_al();

        egui::TopBottomPanel::top("ust").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Yeni").clicked() {
                    self.belge = Belge::default();
                    self.proje = None;
                }
                if ui.button("Aç…").clicked() {
                    self.ac();
                }
                if ui.button("Kaydet…").clicked() {
                    self.kaydet();
                }
                ui.separator();
                if ui.button("Paket denetle…").clicked() {
                    self.paket_denetle();
                }
                if let Some(p) = &self.proje {
                    ui.separator();
                    ui.weak(p.display().to_string());
                }
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let b = &self.belge;
                let sekmeler = [
                    (Sekme::Belge, "1. Belge".to_string()),
                    (Sekme::Dagitim, format!("2. Dağıtım ({})", b.dagitimlar.len())),
                    (Sekme::Ekler, format!("3. Ekler ({})", b.ekler.len())),
                    (Sekme::Ilgiler, format!("4. İlgiler ({})", b.ilgiler.len())),
                    (Sekme::Imzalar, format!("5. İmzalayanlar ({})", b.imzalar.len())),
                    (Sekme::Paketle, "6. Paketle".to_string()),
                ];
                for (s, ad) in sekmeler {
                    ui.selectable_value(&mut self.sekme, s, ad);
                }
            });
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.sekme {
                Sekme::Belge => self.belge_sekmesi(ui),
                Sekme::Dagitim => self.dagitim_sekmesi(ui),
                Sekme::Ekler => self.ekler_sekmesi(ui),
                Sekme::Ilgiler => self.ilgiler_sekmesi(ui),
                Sekme::Imzalar => self.imzalar_sekmesi(ui),
                Sekme::Paketle => self.paketle_sekmesi(ui),
            });
        });
    }
}

fn main() -> eframe::Result {
    let secenekler = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([820.0, 720.0]).with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native("e-Yazışma Paketi Oluşturucu", secenekler, Box::new(|_cc| {
        let mut uyg = Uyg::default();
        // Program bir belge tanımıyla (JSON) başlatıldıysa onu aç: eyp belge.json
        if let Some(yol) = std::env::args().nth(1) {
            uyg.yukle(PathBuf::from(yol));
        }
        Ok(Box::new(uyg))
    }))
}
