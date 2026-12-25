# Borsa Botu (Rust)

ABD hisseleri için günlük al-sat botu. Alpaca **sanal (paper)** hesapla çalışır; gerçek hesap adresi kodda yoktur.
Python botundan ayrıdır, onun dosyalarını değiştirmez.

| İş | Nerede |
|---|---|
| Model eğitimi, geçmiş testleri, bilanço ve yönetici alımı tabloları (ayda bir) | Python botu (`kur`, `egit`) |
| Fiyat güncelleme, göstergeler, puanlama, seçim, zarar-kes, emirler (her gün) | Bu bot |

## Nasıl karar veriyor?
Para dört cebe bölünür. Fon/ETF almaz, tüm likit ABD hisselerinden tek tek seçer.

| Cep | Pay | Ne alır | Yenileme | Zarar-kes |
|---|---|---|---|---|
| Trade | %35 | Modelin en yüksek puan verdiği 20 hisse (portföy betası en fazla 1,1) | 5 işlem günü | %8 |
| Uzun vade | %35 | Trendi yukarı, kârlı, borcu makul, pahalı olmayan 25 hisse | 21 işlem günü | %20 |
| Düşüşte alım | %15 | 5 yılda en az 11 kat, düzenli yükselmiş ve zirvesinden %20-50 düşmüş hisseler; 3 parçada alınır | 5 işlem günü | %25 |
| Potansiyel | %15 | Satışı yılda en az %25 büyüyen 15 küçük/orta şirket | 21 işlem günü | %20 |

Düşüş ve potansiyel ceplerinin boş parası uzun vade hisselerinde bekler. Hesap bir günde %5 düşerse her şey satılır, bot durur.

## Çalışma mantığı
Bot her işlem günü New York saatiyle 10:00'da (Türkiye 17:00 ya da 18:00) bir kez çalışır:

1. **Hesaba bakar.** Piyasa kapalıysa bir şey yapmaz. Hesap bir günde %5'ten fazla düştüyse her şeyi satar ve durur.
2. **Zarar-kes.** Sınırını aşan hisseyi satış listesine alır.
3. **Yenileme günü mü?** Trade cebi 5, uzun vade ve potansiyel 21 işlem gününde bir yenilenir. Diğer günler hisse değişmez.
4. **Veriyi günceller.** Fiyatlar, S&P 500, VIX, belirsizlik endeksi ve haberler. Fiyatların %70'inden azı gelirse işlem yapmaz.
5. **Göstergeleri hesaplar.** Her hisse için, sadece o güne kadar bilinen verilerle.
6. **Seçer.** Trade'de model her hisseye puan verir ve en yüksek 20'si alınır; portföy fazla sert olursa en sert hisse,
   sıradaki daha sakin hisseyle değişir. Diğer ceplerde önce şartlara uymayanlar elenir, kalanlar puanla sıralanır.
7. **Düşüş cebini kontrol eder.** Eldekilerde satış sebebi var mı (zarar, hedefe ulaşma, yükselişin zayıflaması) her gün bakılır.
8. **Hesabı hedefe göre düzeltir.** Dört cebin hedefini toplar, önce satar sonra alır. Hedeften %20'den az sapan pozisyona dokunmaz.
9. **Kaydeder.** Hangi hisse hangi cepte, son yenileme ne zaman: `logs/state.json`. İşlemler: `logs/islemler.csv`.

```
veri → göstergeler → puan / filtre → dört cebin seçimi → hedef portföy → sat → al
```

İnternet kesilirse 5 dakikada bir, yaklaşık 1 saat tekrar dener. Aynı gün ikinci kez çalıştırmak yeniden alım yaptırmaz.

## Neler kullanılıyor?
- **Model:** LightGBM, 70 gösterge. "Bu hisse 5 gün sonra piyasanın iyi yarısında olur mu?" sorusuna puan verir.
- **Teknik analiz:** momentum, RSI, MACD, Bollinger, ATR, 20/50/200 günlük ortalamalar, hacim, 52 hafta zirve/dip, beta
- **Temel analiz:** kâr, satış büyümesi, özkaynak kârlılığı, borç, nakit akışı, değerleme, Piotroski F-Skoru
- **Siyasi veri:** belirsizlik endeksi (EPU), 2016'dan beri büyük siyasi olaylar, hisselerin bu olaylara geçmiş tepkisi, haber taraması
- **Yönetici alımları:** yöneticilerin kendi şirketinden aldığı hisseler (SEC Form 4)

| Veri | Kaynak |
|---|---|
| Fiyatlar, S&P 500, VIX | Yahoo Finance |
| Bilançolar, yönetici alımları | SEC EDGAR |
| Belirsizlik endeksi | FRED / policyuncertainty.com |
| Haberler, emirler | Alpaca |

**Rust kütüphaneleri:** `arrow` / `parquet` (veri), `ureq` (internet), `serde` (JSON), `chrono` (tarih), `csv`, `roxmltree` (XML), `anyhow` (hatalar)

## Geçmiş test (Python botuyla, 2015-2026)
| | Bot | S&P 500 |
|---|---|---|
| Yıllık getiri | ~%14,5 | ~%12,6 |
| Sharpe | 0,73 | 0,76 |
| En büyük düşüş | -%37,9 | -%33,7 |
| 2022 | -%13,6 | -%22,5 |

Getiri biraz yüksek ama risk de yüksek; riske göre endeksten iyi değil. Ayarlar aynı dönemde seçildiği ve borsadan
çıkmış şirketler veride eksik olduğu için gerçek sonuç muhtemelen daha düşük olur.

**Denenip iptal edilenler:** siyasi fren, çöküş sonrası fırsat modu, akademik/makro faktörler. Testte getiriyi düşürdüler.

## Kurulum
1. Rust: https://rustup.rs (Windows'ta Visual Studio "C++ Build Tools" da ister).
2. (Sadece emir için; `sinyal` komutu Alpaca istemez.) Alpaca'da **ikinci bir sanal hesap** aç. Bot bağlı olduğu hesaptaki tüm pozisyonları yönetir;
   Python botuyla aynı hesabı kullanırsa birbirlerinin hisselerini satarlar.
3. `.env.example` dosyasını `.env` adıyla kopyala, kendi e-postanı (SEC istiyor) ve varsa yeni hesabın anahtarlarını yaz. `.env` GitHub'a yüklenmez.
4. Derle: `cargo build --release`
5. Veriyi ve modeli kopyala: `cargo run --release -- veri-al "C:\...\abd-borsa-botu"`
   (Python botu yoksa `data` ve `models` klasörlerini proje sahibinden al; büyük oldukları için repoda değiller.)

## Kullanım
```
cargo run --release -- sinyal             bugünün seçimleri, hesaba bağlanmaz
cargo run --release -- haber              haberleri yapay zekâ ile okur, sadece not tutar
cargo run --release -- calistir           DENEME: ne yapacağını yazar, emir göndermez
cargo run --release -- calistir --emir    sanal hesaba emir gönderir
cargo run --release -- surekli --emir     her işlem günü New York 10:00'da çalışır
```
Ayda bir Python'da `kur` ve `egit` bitince `veri-al` tekrar çalıştırılır.

## Yapay zekâ ile haber okuma (deneme)
Bot şu an haberlerde kelime sayar; haberin iyi mi kötü mü olduğunu bilmez. Denenen yöntemde bir dil modeli her haberin konusunu,
yönünü ve önemini belirler. **Hisse seçimini ve emirleri etkilemez**, iki yöntemin sonucu yan yana kaydedilir:
`raporlar/haber_gunluk.csv` (konu özeti), `raporlar/haber_TARIH.csv` (haber haber). Yeterince not birikince karar verilecek.

`.env` ayarları: `YZ_ANAHTAR` (varsayılan Gemini, ücretsiz anahtar: Google AI Studio). Başka servis için `YZ_ADRES` ve `YZ_MODEL`;
örneğin bilgisayardaki Ollama: `YZ_ADRES=http://localhost:11434/v1`. Modele sadece herkese açık haber başlıkları gönderilir.

## Python ile aynı mı?
```
cargo run --release -- sinyal --kontrol
python araclar/karsilastir.py "C:\...\abd-borsa-botu"
```
Göstergeleri, puanları ve dört cebin seçimlerini aynı veride karşılaştırır. Koda dokununca tekrar çalıştır.

## Python botundan farkları
- Testlerde işe yaramayıp kapatılan özellikler (siyasi fren, fırsat modu, akademik faktörler) yok.
- Hisselerin %70'inden azının fiyatı gelirse işlem yapmaz.
- Hesapta tanımadığı pozisyon varsa ilk çalışmada emir göndermez.
- `BRK-B` gibi sembolleri Alpaca'nın yazımına (`BRK.B`) çevirir.

## Dosyalar
`trader.rs` günlük akış · `gosterge.rs` göstergeler · `secim.rs` trade/uzun/potansiyel seçimi · `dusus.rs` düşüşte alım ·
`model.rs` LightGBM okuyucu · `olaylar.rs` siyasi olaylar · `haber.rs` yapay zekâ ile haber okuma · `temel.rs` bilanço · `yonetici.rs` Form 4 ·
`yahoo.rs` fiyat · `alpaca.rs` emir · `veri.rs` dosyalar · `ist.rs` istatistik · `ayar.rs` ayarlar (tatiller her yıl eklenmeli)

Yatırım tavsiyesi değildir. Geçmiş test sonuçları geleceği garanti etmez.
