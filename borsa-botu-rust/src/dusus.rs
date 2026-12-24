//! Düşüşte alım cebi: 5 yılda en az 11 kat, istikrarlı yükselmiş ama şimdi zirvesinden %20-50 düşmüş hisseler.
use crate::{ayar::*, gosterge::Rejim, ist::*, tablo::{azalan, Tablo}, temel::Temel,
            veri::{self, hizala, hizala_v, takvim, Fiyatlar, Piyasa}, yonetici::Yonetici};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const YIL5: usize = 1260;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Pozisyon {
    pub entry: f64,
    pub first: f64,
    pub w: f64,
    pub entry_date: String,
    pub target: f64,
    pub maxpx: f64,
    #[serde(default)]
    pub neden: String,
    #[serde(default)]
    pub tries: u32,
    #[serde(default)]
    pub done: bool,
}

/// Son günün göstergeleri. Yalnızca eldekiler ve 5 yıllık kazancı yeterli olanlar tabloya girer.
pub fn tablo(f: &Fiyatlar, p: &Piyasa, r: &Rejim, temel: &Temel, yon: &Yonetici, elde: &[String]) -> Tablo {
    let tk = takvim(f.values());
    let son = *tk.last().expect("fiyat verisi boş");
    let spy = doldur(&hizala_v(&p.gun, &p.spy, &tk));
    let spr = getiriler(&spy);
    let (mut ad, mut satir) = (vec![], vec![]);
    for (t, s) in f.iter().filter(|(_, s)| s.gun.last() == Some(&son)) {
        let c: Vec<f64> = hizala(s, &tk).into_iter().map(|a| a as f32 as f64).collect();
        let (px, zirve) = (once(&c, 0), enb(&c, 252, 200));
        let kazanc = zirve / once(&c, YIL5) - 1.0;
        if !(kazanc >= DUSUS_MIN_KAZANC || elde.contains(t)) {
            continue;
        }
        let kor = zaman_kor(&c.iter().map(|a| a.ln()).collect::<Vec<_>>(), YIL5, YIL5 * 9 / 10);
        let v = hizala_v(&s.gun, &s.hacim, &tk);
        let cv: Vec<f64> = c.iter().zip(&v).map(|(a, b)| a * b).collect();
        let b = beta(&getiriler(&c), &spr, 120, 60, 0);
        let b = if b.is_nan() { b } else { b.clamp(0.0, 3.0) };
        let cd = doldur(&c);
        let (s20, s50) = (ort(&c, 20, 20), ort(&c, 50, 50));
        let guc = [px > s50, s20 > s50, rsi(&c, 14) > 50.0, macd_fark(&c) > 0.0].iter().filter(|x| **x).count();
        ad.push(t.clone());
        satir.push([px, zirve, kazanc, if kor > 0.0 { kor * kor } else { 0.0 }, px / zirve - 1.0, medyan(&cv, 60, 60), s20, s50,
                    ort(&c, 200, 150), guc as f64, getiri(&cd, 10) - getiri(&spy, 10), getiri(&cd, 20) - getiri(&spy, 20),
                    getiri(&cd, 60) - b * getiri(&spy, 60)]);
    }
    let mut t = Tablo::yeni(son, ad);
    for (j, a) in ["close", "peak", "gain5y", "r2", "dd", "dv", "sma20", "sma50", "sma200", "trend_score", "rel10", "rel20",
                   "idio60"].iter().enumerate() {
        t.koy(a, satir.iter().map(|s: &[f64; 13]| s[j]).collect());
    }
    let siyasi = enk(&r.siyasi.baski, 30, 1) <= -0.3 || enb(&r.siyasi.epu_z, 30, 1) >= 2.0;
    let ayni = p.gun.last() == Some(&son);
    let n = t.len();
    t.koy("spy_above_200", vec![if ayni { r.spy_ustu200 } else { f64::NAN }; n]);
    t.koy("pol_neg30", vec![if ayni { siyasi as u8 as f64 } else { f64::NAN }; n]);
    temel.ekle(&mut t);
    yon.ekle(&mut t);
    t
}

/// Alım adayları (en iyisi başta) ve nedenleri. `sadece_temel`: yalnızca ilk filtre (haber bakılacakları bulmak için).
pub fn adaylar(t: &Tablo, haber: &HashMap<String, String>, sadece_temel: bool) -> (Tablo, Vec<String>) {
    let mut neden: Vec<String> = vec![];
    let mut sec = vec![];
    for i in 0..t.len() {
        let d = |a: &str| t.d(a, i);
        let dd = d("dd");
        let uygun = d("gain5y") >= DUSUS_MIN_KAZANC && d("r2") >= DUSUS_MIN_R2 && dd <= -DUSUS_MIN && dd >= -DUSUS_MAX
            && d("close") >= MIN_FIYAT && d("dv") >= UZUN_MIN_HACIM
            && !(d("rev_growth") < 0.0 || (d("profitable") == 0.0 && d("ni_growth") < -0.5));
        if !uygun {
            continue;
        }
        if sadece_temel {
            sec.push(i);
            neden.push(String::new());
            continue;
        }
        let sig = dd >= -DUSUS_TREND && d("close") > d("sma200");
        let derin = !sig && dd < -DUSUS_TREND && d("r2") >= DERIN_R2 && d("profitable") == 1.0 && d("rev_growth") >= DERIN_BUYUME
            && d("roe") >= DERIN_ROE && d("debt_equity") < DERIN_MAX_BORC;
        let donus = d("close") > d("sma20") && d("trend_score") >= 2.0;
        let guclu = d("close") > d("sma50") && d("trend_score") >= 3.0 && d("rel20") > 0.0 && d("profitable") == 1.0
            && d("rev_growth") >= SIKI_BUYUME;
        if !((sig || derin) && donus && (derin || guclu)) {
            continue;
        }
        let saglam = d("profitable") != 0.0 && d("rev_growth") > 0.0;
        let mut n = if derin { "derin düşüş, çok kaliteli şirket | ".to_string() } else { String::new() };
        if d("spy_above_200") == 1.0 {
            n += "yükselen piyasa + dönüş teyidi";
        } else {
            // ayı piyasasında ayrıca özel bir sebep şart
            let s = [
                ("siyasi kaynaklı düşüş, şirket sağlam", d("pol_neg30") == 1.0 && d("idio60") > -0.10 && saglam),
                ("güçlü bilanço tepkisi", d("days_since_report") <= 30.0 && d("rel10") > 0.05 && d("rev_growth") > 0.10),
                ("piyasaya rağmen yükseliyor", d("rel20") > 0.05 && d("idio60") > -0.10),
                ("şirkete özel olumlu haber", haber.contains_key(&t.hisse[i])),
                ("yöneticiler kendi hissesini alıyor", d("ins_buyers") >= 1.0),
            ];
            let Some(s) = s.iter().find(|x| x.1) else { continue };
            n += &format!("AYI PİYASASI: {}", s.0);
        }
        if d("ins_buyers") >= 1.0 {
            n += " + yönetici alımı";
        }
        sec.push(i);
        neden.push(n);
    }
    let a = t.sec(&sec);
    let (r2, kz, by) = (a.sira("r2", true), a.sira("gain5y", true), a.puan("rev_growth", true));
    let puan: Vec<f64> = (0..a.len()).map(|i| r2[i] + kz[i] + by[i] + 0.5 * (a.d("ins_buyers", i) >= 1.0) as u8 as f64
        + 0.5 * a.d("ins_cluster", i)).collect();
    let s = azalan(&puan);
    (a.sec(&s), s.iter().map(|&i| neden[i].clone()).collect())
}

/// Bugün satılması gerekiyorsa sebebi.
pub fn satis(p: &Pozisyon, t: &Tablo, i: usize) -> Option<String> {
    let px = t.d("close", i);
    if px.is_nan() {
        return None;
    }
    let k = px / p.entry - 1.0;
    let y = k * 100.0;
    let (guclu, zayif) = (t.d("trend_score", i) >= 3.0, t.d("trend_score", i) <= 1.0);
    if k <= -DUSUS_STOP {
        return Some(format!("zarar-kes ({y:.0}%)"));
    }
    if t.d("rev_growth", i) < -0.05 && t.d("profitable", i) == 0.0 {
        return Some("temel göstergeler bozuldu".into());
    }
    if px >= p.target {
        if guclu {
            return (px <= p.maxpx * (1.0 - DUSUS_TAKIP) || px < t.d("sma50", i))
                .then(|| format!("zirve sonrası yükseliş kırıldı (+{y:.0}%)"));
        }
        return Some(format!("eski zirveye ulaştı, yükseliş zayıf → kâr alındı (+{y:.0}%)"));
    }
    if px >= 0.95 * p.target && !guclu {
        return Some(format!("zirveye yakın, yükseliş zayıf → kâr alındı (+{y:.0}%)"));
    }
    if k >= 0.25 && zayif {
        return Some(format!("%25+ kârda, yükseliş zayıfladı (+{y:.0}%)"));
    }
    let gun = veri::gun_oku(&p.entry_date).map_or(0, |g| t.gun - g);
    (gun > DUSUS_MAX_GUN).then(|| format!("{DUSUS_MAX_GUN} gün içinde toparlanmadı ({y:+.0}%)"))
}
/// Kademeli alım: fiyat ilk alıştan en fazla %5 yukarıdaysa 1/3 daha eklenir.
pub fn kademe(p: &mut Pozisyon, px: f64) -> bool {
    if p.done || p.w >= 0.999 || px.is_nan() {
        return false;
    }
    p.tries += 1;
    if px > p.first * (1.0 + KADEME_MAX) {
        p.done = p.tries >= 2;
        return false;
    }
    let ek = (1.0f64 / 3.0).min(1.0 - p.w);
    p.entry = (p.entry * p.w + px * ek) / (p.w + ek);
    p.w += ek;
    true
}
