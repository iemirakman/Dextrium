//! Kayan pencere istatistikleri. pandas ile aynı sonucu verecek şekilde yazıldı (NaN = veri yok).

fn son(x: &[f64], n: usize) -> &[f64] {
    &x[x.len().saturating_sub(n)..]
}
fn dolu(x: &[f64], n: usize, en_az: usize) -> Option<Vec<f64>> {
    let v: Vec<f64> = son(x, n).iter().copied().filter(|a| !a.is_nan()).collect();
    (v.len() >= en_az && !v.is_empty()).then_some(v)
}
/// Sondan `geri` gün önceki değer.
pub fn once(x: &[f64], geri: usize) -> f64 {
    if x.len() > geri { x[x.len() - 1 - geri] } else { f64::NAN }
}
/// n günlük getiri (son gün).
pub fn getiri(x: &[f64], n: usize) -> f64 {
    once(x, 0) / once(x, n) - 1.0
}
pub fn getiriler(x: &[f64]) -> Vec<f64> {
    (0..x.len()).map(|i| if i == 0 { f64::NAN } else { x[i] / x[i - 1] - 1.0 }).collect()
}
/// Eksik günleri önceki değerle doldurur. Model, eksik günleri böyle sayan pandas 2 ile eğitildi.
pub fn doldur(x: &[f64]) -> Vec<f64> {
    let mut v = x.to_vec();
    for i in 1..v.len() {
        if v[i].is_nan() {
            v[i] = v[i - 1];
        }
    }
    v
}
pub fn log_fark(x: &[f64]) -> Vec<f64> {
    (0..x.len()).map(|i| if i == 0 { f64::NAN } else { x[i].ln() - x[i - 1].ln() }).collect()
}
pub fn ort(x: &[f64], n: usize, en_az: usize) -> f64 {
    dolu(x, n, en_az).map_or(f64::NAN, |v| v.iter().sum::<f64>() / v.len() as f64)
}
pub fn var(x: &[f64], n: usize, en_az: usize, ddof: usize) -> f64 {
    dolu(x, n, en_az).map_or(f64::NAN, |v| {
        if v.len() <= ddof {
            return f64::NAN;
        }
        let m = v.iter().sum::<f64>() / v.len() as f64;
        v.iter().map(|a| (a - m).powi(2)).sum::<f64>() / (v.len() - ddof) as f64
    })
}
pub fn std(x: &[f64], n: usize, en_az: usize) -> f64 {
    var(x, n, en_az, 1).sqrt()
}
pub fn enb(x: &[f64], n: usize, en_az: usize) -> f64 {
    dolu(x, n, en_az).map_or(f64::NAN, |v| v.into_iter().fold(f64::MIN, f64::max))
}
pub fn enk(x: &[f64], n: usize, en_az: usize) -> f64 {
    dolu(x, n, en_az).map_or(f64::NAN, |v| v.into_iter().fold(f64::MAX, f64::min))
}
pub fn medyan(x: &[f64], n: usize, en_az: usize) -> f64 {
    dolu(x, n, en_az).map_or(f64::NAN, |mut v| {
        v.sort_by(f64::total_cmp);
        let k = v.len();
        if k % 2 == 1 { v[k / 2] } else { (v[k / 2 - 1] + v[k / 2]) / 2.0 }
    })
}
/// Hissenin piyasaya (ya da başka bir seriye) duyarlılığı.
pub fn beta(r: &[f64], p: &[f64], n: usize, en_az: usize, ddof: usize) -> f64 {
    let rp: Vec<f64> = r.iter().zip(p).map(|(a, b)| a * b).collect();
    (ort(&rp, n, en_az) - ort(r, n, en_az) * ort(p, n, en_az)) / var(p, n, en_az, ddof)
}
/// Son n günün sıra numarasıyla korelasyonu (yükselişin düzgünlüğü).
pub fn zaman_kor(x: &[f64], n: usize, en_az: usize) -> f64 {
    let v: Vec<(f64, f64)> = son(x, n).iter().enumerate()
        .filter(|(_, a)| !a.is_nan()).map(|(i, a)| (i as f64, *a)).collect();
    if v.len() < en_az || v.len() < 2 {
        return f64::NAN;
    }
    let k = v.len() as f64;
    let (mt, mx) = (v.iter().map(|a| a.0).sum::<f64>() / k, v.iter().map(|a| a.1).sum::<f64>() / k);
    let (mut stx, mut stt, mut sxx) = (0.0, 0.0, 0.0);
    for (t, a) in &v {
        stx += (t - mt) * (a - mx);
        stt += (t - mt).powi(2);
        sxx += (a - mx).powi(2);
    }
    stx / (stt * sxx).sqrt()
}
/// Üstel ortalama; pandas ewm(...).mean() ile aynı (ignore_na=False).
pub fn ewm(x: &[f64], alfa: f64, adjust: bool) -> Vec<f64> {
    let yeni = if adjust { 1.0 } else { alfa };
    let (mut a, mut eski) = (f64::NAN, 1.0);
    x.iter().map(|&v| {
        if a.is_nan() {
            a = v;
        } else {
            eski *= 1.0 - alfa;
            if !v.is_nan() {
                a = (eski * a + yeni * v) / (eski + yeni);
                eski = if adjust { eski + yeni } else { 1.0 };
            }
        }
        a
    }).collect()
}
pub fn rsi(c: &[f64], n: usize) -> f64 {
    let d: Vec<f64> = (0..c.len()).map(|i| if i == 0 { f64::NAN } else { c[i] - c[i - 1] }).collect();
    let f = |g: fn(f64) -> f64| -> f64 {
        let v: Vec<f64> = d.iter().map(|&a| if a.is_nan() { a } else { g(a) }).collect();
        ewm(&v, 1.0 / n as f64, false).last().copied().unwrap_or(f64::NAN)
    };
    let (yuk, dus) = (f(|a| a.max(0.0)), f(|a| (-a).max(0.0)));
    if dus == 0.0 { f64::NAN } else { 100.0 - 100.0 / (1.0 + yuk / dus) }
}
pub fn macd_fark(c: &[f64]) -> f64 {
    let a = |s: f64| 2.0 / (s + 1.0);
    let m: Vec<f64> = ewm(c, a(12.0), true).iter().zip(ewm(c, a(26.0), true)).map(|(x, y)| x - y).collect();
    once(&m, 0) - once(&ewm(&m, a(9.0), true), 0)
}
/// Yüzdelik sıra (0-1), eşitlere ortalama; NaN olanlar NaN kalır.
pub fn sira(x: &[f64], artan: bool) -> Vec<f64> {
    let mut ix: Vec<usize> = (0..x.len()).filter(|&i| !x[i].is_nan()).collect();
    ix.sort_by(|&a, &b| if artan { x[a].total_cmp(&x[b]) } else { x[b].total_cmp(&x[a]) });
    let n = ix.len() as f64;
    let mut out = vec![f64::NAN; x.len()];
    let mut i = 0;
    while i < ix.len() {
        let mut j = i;
        while j + 1 < ix.len() && x[ix[j + 1]] == x[ix[i]] {
            j += 1;
        }
        let r = (i + j) as f64 / 2.0 + 1.0;
        for &k in &ix[i..=j] {
            out[k] = r / n;
        }
        i = j + 1;
    }
    out
}

#[cfg(test)]
mod testler {
    use super::*;
    #[test]
    fn sira_esitlik() {
        let s = sira(&[3.0, 1.0, 1.0, f64::NAN], true);
        assert_eq!((s[0], s[1], s[2]), (1.0, 0.5, 0.5));
        assert!(s[3].is_nan());
    }
    #[test]
    fn eksik_veri_nan() {
        assert!(ort(&[1.0, f64::NAN], 2, 2).is_nan());
        assert_eq!(ort(&[1.0, f64::NAN, 3.0], 3, 2), 2.0);
    }
}
