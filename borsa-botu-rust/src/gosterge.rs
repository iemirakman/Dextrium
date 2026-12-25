//! Son günün göstergeleri: trade modeli ve uzun vade/potansiyel cepleri için.
use crate::{ayar::SEKTORLER, ist::*, olaylar::{self, Olay, Siyasi}, tablo::Tablo, temel::Temel,
            veri::{hizala, takvim, Fiyatlar, Gun, Piyasa, Seri, hizala_v}, yonetici::Yonetici};
use std::collections::HashMap;

/// Piyasanın genel durumu (tüm hisseler için aynı).
pub struct Rejim {
    pub siyasi: Siyasi,
    pub spy_ret20: f64,
    pub spy_ustu200: f64,
    pub vix: f64,
    pub vix_deg5: f64,
    pub vix_z: f64,
}
pub fn rejim(p: &Piyasa, epu: &[(Gun, f64)], ol: &[Olay]) -> Rejim {
    let v = once(&p.vix, 0);
    Rejim {
        siyasi: olaylar::siyasi(&p.gun, epu, ol),
        spy_ret20: getiri(&p.spy, 20),
        spy_ustu200: (once(&p.spy, 0) > ort(&p.spy, 200, 200)) as u8 as f64,
        vix: v,
        vix_deg5: getiri(&p.vix, 5),
        vix_z: (v - ort(&p.vix, 252, 252)) / std(&p.vix, 252, 252),
    }
}

const HISSE_AD: [&str; 22] = [
    "close", "ret_1", "ret_5", "ret_20", "ret_60", "ret_120", "mom_12_1", "vol_20", "vol_ratio", "rsi_14", "rsi_2",
    "macd_hist", "px_sma20", "px_sma50", "px_sma200", "sma50_200", "boll_b", "atr_pct", "vol_z", "dollar_vol",
    "dist_52w_high", "dist_52w_low",
];
fn hisse(s: &Seri) -> [f64; 22] {
    let (c, v) = (&s.kapanis, &s.hacim);
    let p = once(c, 0);
    let lr = log_fark(c);
    let cv: Vec<f64> = c.iter().zip(v).map(|(a, b)| a * b).collect();
    let tr: Vec<f64> = (0..c.len()).map(|i| {
        let a = s.yuksek[i] - s.dusuk[i];
        if i == 0 { a } else { a.max((s.yuksek[i] - c[i - 1]).abs()).max((s.dusuk[i] - c[i - 1]).abs()) }
    }).collect();
    let (s20, s50, s200, sd) = (ort(c, 20, 20), ort(c, 50, 50), ort(c, 200, 200), std(c, 20, 20));
    let vol = std(&lr, 20, 20);
    [p, getiri(c, 1), getiri(c, 5), getiri(c, 20), getiri(c, 60), getiri(c, 120), once(c, 21) / once(c, 252) - 1.0,
     vol * 252f64.sqrt(), vol / std(&lr, 120, 120), rsi(c, 14), rsi(c, 2), macd_fark(c) / p, p / s20 - 1.0, p / s50 - 1.0,
     p / s200 - 1.0, s50 / s200 - 1.0, (p - (s20 - 2.0 * sd)) / (4.0 * sd), ort(&tr, 14, 14) / p,
     (once(v, 0) - ort(v, 20, 20)) / std(v, 20, 20), ort(&cv, 20, 20).ln_1p(), p / enb(c, 252, 252) - 1.0,
     p / enk(c, 252, 252) - 1.0]
}
fn topla<const N: usize>(t: &mut Tablo, ad: [&str; N], satir: Vec<[f64; N]>) {
    for (j, a) in ad.iter().enumerate() {
        t.koy32(a, satir.iter().map(|s| s[j]).collect());
    }
}
fn son_gundekiler(f: &Fiyatlar, son: Gun) -> Vec<(&String, &Seri)> {
    f.iter().filter(|(_, s)| s.gun.last() == Some(&son)).collect()
}

pub fn trade(f: &Fiyatlar, p: &Piyasa, r: &Rejim, epu: &[(Gun, f64)], ol: &[Olay], sektor: &HashMap<String, String>,
             temel: &Temel, yon: &Yonetici) -> Tablo {
    let tk = takvim(f.values());
    let son = *tk.last().expect("fiyat verisi boş");
    let h = son_gundekiler(f, son);
    let mut t = Tablo::yeni(son, h.iter().map(|x| x.0.clone()).collect());
    let n = t.len();
    topla(&mut t, HISSE_AD, h.iter().map(|x| hisse(x.1)).collect());

    let spy = hizala_v(&p.gun, &p.spy, &tk);
    let spr = getiriler(&spy);
    let sy = olaylar::siyasi(&tk, epu, ol);
    let de = olaylar::epu_fark(&tk, epu);
    let satir: Vec<[f64; 3]> = h.iter().map(|x| {
        let c = hizala(x.1, &tk);
        let g = getiriler(&c);
        [beta(&g, &spr, 120, 60, 0), if epu.is_empty() { 0.0 } else { beta(&getiriler(&doldur(&c)), &de, 504, 120, 1) * 100.0 },
         olaylar::tepki(&c, &spy, &tk, ol, &sy.tur)]
    }).collect();
    topla(&mut t, ["beta_120", "epu_beta", "react_now"], satir);

    // piyasa verisi aynı güne ait değilse kullanılmaz
    let ayni = p.gun.last() == Some(&son);
    let s = &r.siyasi;
    let mut sabit = vec![
        ("spy_ret_20", r.spy_ret20), ("spy_above_200", r.spy_ustu200), ("vix_level", r.vix), ("vix_chg5", r.vix_deg5),
        ("vix_z", r.vix_z), ("epu_z", once(&s.epu_z, 0)), ("epu_chg20", s.epu_degisim), ("ev_pressure", once(&s.baski, 0)),
        ("ev_intensity", s.yogunluk),
    ];
    let ad: Vec<String> = olaylar::TURLER.iter().map(|x| format!("ev_{x}")).collect();
    sabit.extend(ad.iter().zip(s.tur).map(|(a, v)| (a.as_str(), v)));
    for (a, v) in sabit {
        t.koy32(a, vec![if ayni { v } else { f64::NAN }; n]);
    }
    let carp = |t: &Tablo, a: &str, b: &str| t.al(a).iter().zip(t.al(b)).map(|(x, y)| x * y).collect::<Vec<_>>();
    let (a, b) = (carp(&t, "epu_beta", "epu_z"), carp(&t, "ev_pressure", "epu_beta"));
    t.koy("epu_beta_x_z", a);
    t.koy("ev_pressure_x_beta", b);

    let sk: Vec<&str> = t.hisse.iter().map(|x| sektor.get(x).map(|s| s.as_str()).filter(|s| !s.is_empty()).unwrap_or("Bilinmiyor")).collect();
    let mut grup: HashMap<&str, Vec<usize>> = HashMap::new();
    sk.iter().enumerate().for_each(|(i, s)| grup.entry(s).or_default().push(i));
    let grupla = |v: &[f64], f: fn(&[f64], usize, usize) -> f64| -> Vec<f64> {
        let mut out = vec![f64::NAN; n];
        for ix in grup.values() {
            let g: Vec<f64> = ix.iter().map(|&i| v[i]).collect();
            let d = f(&g, g.len(), 1);
            ix.iter().for_each(|&i| out[i] = d);
        }
        out
    };
    let tepki_ort = grupla(t.al("react_now"), ort);
    let sektor_med = grupla(t.al("ret_20"), medyan);
    let kod = sk.iter().map(|s| SEKTORLER.iter().position(|x| x == s).map_or(-1.0, |i| i as f64)).collect();
    t.koy("sector_react_now", tepki_ort);
    t.koy("ret_20_vs_sector", t.al("ret_20").iter().zip(&sektor_med).map(|(a, b)| a - b).collect());
    t.koy("beta_vs_spy", t.al("ret_20").iter().zip(t.al("spy_ret_20")).map(|(a, b)| a - b).collect());
    t.koy("sector_code", kod);

    temel.ekle(&mut t);
    yon.ekle(&mut t);
    for a in ["earn_yield", "sales_yield", "roe", "rev_growth", "fscore", "ret_20", "ret_60", "mom_12_1", "vol_20", "rsi_14",
              "dist_52w_high", "dollar_vol"] {
        let v = t.sira(a, true);
        t.koy(&format!("{a}_rank"), v);
    }
    t.suz(|i| !t.d("ret_120", i).is_nan())
}

/// Uzun vade ve potansiyel cepleri için göstergeler.
pub fn uzun(f: &Fiyatlar, p: &Piyasa, temel: &Temel, yon: &Yonetici) -> Tablo {
    let son = f.values().filter_map(|s| s.gun.last()).max().copied().expect("fiyat verisi boş");
    let kisa: Fiyatlar = f.iter().map(|(t, s)| (t.clone(), s.sonrasi(son - 420))).collect();
    let tk = takvim(kisa.values());
    let h = son_gundekiler(&kisa, son);
    let mut t = Tablo::yeni(son, h.iter().map(|x| x.0.clone()).collect());
    let spr = getiriler(&hizala_v(&p.gun, &p.spy, &tk));
    let satir = h.iter().map(|x| {
        let c = &x.1.kapanis;
        let b = once(c, 0);
        let cv: Vec<f64> = c.iter().zip(&x.1.hacim).map(|(a, b)| a * b).collect();
        let s200 = ort(c, 200, 200);
        [b, once(c, 21) / once(c, 252) - 1.0, once(c, 5) / once(c, 126) - 1.0, std(&log_fark(c), 60, 60) * 252f64.sqrt(),
         medyan(&cv, 60, 60), b / s200 - 1.0, ort(c, 50, 50) / s200 - 1.0, b / enb(c, 252, 252) - 1.0,
         beta(&getiriler(&hizala(x.1, &tk)), &spr, 250, 120, 0)]
    }).collect();
    topla(&mut t, ["close", "mom_12_1", "mom_6", "vol_60", "dv", "px_sma200", "sma50_200", "dd_1y", "beta"], satir);
    temel.ekle(&mut t);
    let once3ay = t.hisse.iter().map(|x| temel.satis_buyume(x, son - 91)).collect();
    t.koy("rev_growth_3m_ago", once3ay);
    yon.ekle(&mut t);
    t
}
