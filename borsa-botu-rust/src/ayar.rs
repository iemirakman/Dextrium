//! Botun ayarları. Değerler Python botundaki config.py ile aynı.
//! Python'da testte işe yaramayıp kapatılanlar (siyasi fren, fırsat modu, akademik faktörler) taşınmadı.

pub const YIL: i64 = 15;
pub const TRADE_MIN_HACIM: f64 = 5e6;
pub const YONETICI_BONUS: f64 = 0.03;
pub const CANLI_YONETICI_SN: u64 = 120;
pub const CANLI_YONETICI_BILDIRIM: usize = 12;

// Para bölüşümü
pub const TRADE_PAY: f64 = 0.35;
pub const UZUN_PAY: f64 = 0.35;
pub const DUSUS_PAY: f64 = 0.15;
pub const POT_PAY: f64 = 0.15;

// Trade cebi
pub const TRADE_N: usize = 20;
pub const TRADE_GUN: i64 = 5;
pub const TRADE_STOP: f64 = 0.08;
pub const TRADE_MAX_BETA: f64 = 1.1;
pub const MAX_POZISYON: f64 = 0.08;
pub const MIN_ISLEM_USD: f64 = 25.0;
pub const SAPMA: f64 = 0.20;

// Uzun vade cebi
pub const UZUN_N: usize = 25;
pub const UZUN_GUN: i64 = 21;
pub const UZUN_STOP: f64 = 0.20;
pub const MIN_FIYAT: f64 = 5.0;
pub const UZUN_MIN_HACIM: f64 = 20e6;

// Potansiyel cebi
pub const POT_N: usize = 15;
pub const POT_MIN_DEGER: f64 = 3e8;
pub const POT_MAX_DEGER: f64 = 2e10;
pub const POT_MIN_BUYUME: f64 = 0.25;
pub const POT_STOP: f64 = 0.20;

// Düşüşte alım cebi ("siki" kural + kademeli alım)
pub const DUSUS_N: usize = 10;
pub const DUSUS_MIN_KAZANC: f64 = 10.0;
pub const DUSUS_MIN_R2: f64 = 0.80;
pub const DUSUS_MIN: f64 = 0.20;
pub const DUSUS_MAX: f64 = 0.50;
pub const DUSUS_TREND: f64 = 0.35;
pub const DERIN_R2: f64 = 0.90;
pub const DERIN_BUYUME: f64 = 0.15;
pub const DERIN_ROE: f64 = 0.15;
pub const DERIN_MAX_BORC: f64 = 2.0;
pub const SIKI_BUYUME: f64 = 0.10;
pub const DUSUS_STOP: f64 = 0.25;
pub const DUSUS_TAKIP: f64 = 0.12;
pub const DUSUS_MAX_GUN: i32 = 540;
pub const KADEME_MAX: f64 = 0.05;

pub const GUNLUK_SIGORTA: f64 = 0.05;
/// Fiyat güncellemesinde hisselerin en az bu kadarı gelmezse o gün işlem yapılmaz.
pub const MIN_GUNCEL_ORAN: f64 = 0.70;

/// Çalışma saati (New York)
pub const SAAT: (u32, u32) = (10, 0);

/// ABD borsası tatilleri: her yıl eklenmeli.
pub const TATILLER: &[&str] = &[
    "2026-12-25", "2027-01-01", "2027-01-18", "2027-02-15", "2027-03-26", "2027-05-31",
    "2027-06-18", "2027-07-05", "2027-09-06", "2027-11-25", "2027-12-24",
];

pub const SEKTORLER: &[&str] = &[
    "Communication Services", "Consumer Discretionary", "Consumer Staples", "Energy", "Financials",
    "Health Care", "Industrials", "Information Technology", "Materials", "Real Estate", "Utilities",
    "Bilinmiyor",
];

/// Aynı şirketin farklı hisse sınıfları: sadece biri alınır.
pub const AYNI_SIRKET: &[&[&str]] = &[
    &["GOOG", "GOOGL"], &["FOX", "FOXA"], &["NWS", "NWSA"], &["BRK-A", "BRK-B"], &["UA", "UAA"],
    &["LEN", "LEN-B"], &["HEI", "HEI-A"], &["BF-A", "BF-B"], &["Z", "ZG"],
];
