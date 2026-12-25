//! Dosyalar: parquet / csv okuma-yazma, hisse serileri, piyasa verisi.
use anyhow::{Context, Result};
use arrow_array::{cast::AsArray, types::{Date32Type, Float64Type}, Array, ArrayRef, Date32Array, Float64Array,
                  LargeStringArray, RecordBatch};
use arrow_cast::cast;
use arrow_schema::DataType;
use chrono::{Datelike, NaiveDate};
use parquet::arrow::{arrow_reader::ParquetRecordBatchReaderBuilder, ArrowWriter, ProjectionMask};
use parquet::{basic::Compression, file::properties::WriterProperties};
use std::collections::{BTreeMap, HashMap};
use std::{fs::File, path::{Path, PathBuf}, sync::Arc};

/// Gün = 1970-01-01'den beri geçen gün sayısı.
pub type Gun = i32;
const CE: i32 = 719_163;
pub fn gun(d: NaiveDate) -> Gun {
    d.num_days_from_ce() - CE
}
pub fn tarih(g: Gun) -> NaiveDate {
    NaiveDate::from_num_days_from_ce_opt(g + CE).unwrap()
}
pub fn gun_oku(s: &str) -> Option<Gun> {
    NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok().map(gun)
}
pub fn yol(ad: &str) -> PathBuf {
    Path::new("data").join(ad)
}

#[derive(Default, Clone)]
pub struct Seri {
    pub gun: Vec<Gun>,
    pub yuksek: Vec<f64>,
    pub dusuk: Vec<f64>,
    pub kapanis: Vec<f64>,
    pub hacim: Vec<f64>,
}
pub type Bar = (Gun, f64, f64, f64, f64); // gün, yüksek, düşük, kapanış, hacim
impl Seri {
    fn ekle(&mut self, b: Bar) {
        self.gun.push(b.0);
        self.yuksek.push(b.1);
        self.dusuk.push(b.2);
        self.kapanis.push(b.3);
        self.hacim.push(b.4);
    }
    /// Yeni günleri ekler; aynı gün varsa yenisi geçerli olur.
    pub fn birlestir(&mut self, yeni: &[Bar]) {
        let mut m: BTreeMap<Gun, Bar> = (0..self.gun.len())
            .map(|i| (self.gun[i], (self.gun[i], self.yuksek[i], self.dusuk[i], self.kapanis[i], self.hacim[i]))).collect();
        m.extend(yeni.iter().map(|b| (b.0, *b)));
        *self = Seri::default();
        m.into_values().for_each(|b| self.ekle(b));
    }
    pub fn sonrasi(&self, g: Gun) -> Seri {
        let i = self.gun.partition_point(|&x| x < g);
        Seri { gun: self.gun[i..].to_vec(), yuksek: self.yuksek[i..].to_vec(), dusuk: self.dusuk[i..].to_vec(),
               kapanis: self.kapanis[i..].to_vec(), hacim: self.hacim[i..].to_vec() }
    }
}
pub type Fiyatlar = BTreeMap<String, Seri>;

/// Parquet'ten istenen sütunları okur; her satır grubu için `f` çağrılır.
pub fn parquet_oku(p: &Path, sutun: &[(&str, DataType)], mut f: impl FnMut(&[ArrayRef])) -> Result<()> {
    let b = ParquetRecordBatchReaderBuilder::try_new(File::open(p).with_context(|| format!("{} yok", p.display()))?)
        .with_context(|| format!("{} okunamadı", p.display()))?;
    let maske = ProjectionMask::columns(b.parquet_schema(), sutun.iter().map(|s| s.0));
    for rb in b.with_projection(maske).with_batch_size(65536).build()? {
        let rb = rb?;
        let v: Result<Vec<ArrayRef>> = sutun.iter().map(|(ad, t)| {
            let a = rb.column_by_name(ad).with_context(|| format!("{}: {ad} sütunu yok", p.display()))?;
            Ok(cast(a, t)?)
        }).collect();
        f(&v?);
    }
    Ok(())
}
pub fn sayi(a: &ArrayRef, i: usize) -> f64 {
    let a = a.as_primitive::<Float64Type>();
    if a.is_null(i) { f64::NAN } else { a.value(i) }
}
pub fn gunu(a: &ArrayRef, i: usize) -> Option<Gun> {
    let a = a.as_primitive::<Date32Type>();
    (!a.is_null(i)).then(|| a.value(i))
}
pub fn yazi(a: &ArrayRef, i: usize) -> &str {
    a.as_string::<i64>().value(i)
}

pub fn fiyat_oku(p: &Path) -> Result<Fiyatlar> {
    use DataType::*;
    let mut m: HashMap<String, Seri> = HashMap::new();
    let c = [("date", Date32), ("ticker", LargeUtf8), ("high", Float64), ("low", Float64), ("close", Float64), ("volume", Float64)];
    parquet_oku(p, &c, |k| {
        for i in 0..k[0].len() {
            let (t, Some(g)) = (yazi(&k[1], i), gunu(&k[0], i)) else { continue };
            if !m.contains_key(t) {
                m.insert(t.to_string(), Seri::default());
            }
            m.get_mut(t).unwrap().ekle((g, sayi(&k[2], i), sayi(&k[3], i), sayi(&k[4], i), sayi(&k[5], i)));
        }
    })?;
    Ok(m.into_iter().map(|(t, s)| {
        if s.gun.windows(2).all(|w| w[0] < w[1]) {
            return (t, s);
        }
        let v: Vec<Bar> = (0..s.gun.len()).map(|i| (s.gun[i], s.yuksek[i], s.dusuk[i], s.kapanis[i], s.hacim[i])).collect();
        let mut y = Seri::default();
        y.birlestir(&v);
        (t, y)
    }).collect())
}

/// Önce geçici dosyaya yazar, sonra adını değiştirir: yarıda kesilirse eski veri bozulmaz.
fn parquet_yaz(p: &Path, parcalar: impl Iterator<Item = Result<RecordBatch>>) -> Result<()> {
    let gecici = p.with_extension("tmp");
    let ozellik = WriterProperties::builder().set_compression(Compression::SNAPPY).build();
    let mut w: Option<ArrowWriter<File>> = None;
    for rb in parcalar {
        let rb = rb?;
        if w.is_none() {
            w = Some(ArrowWriter::try_new(File::create(&gecici)?, rb.schema(), Some(ozellik.clone()))?);
        }
        w.as_mut().unwrap().write(&rb)?;
    }
    if let Some(w) = w {
        w.close()?;
        std::fs::rename(&gecici, p)?;
    }
    Ok(())
}
pub fn fiyat_yaz(p: &Path, f: &Fiyatlar) -> Result<()> {
    let ts = DataType::Timestamp(arrow_schema::TimeUnit::Microsecond, None);
    parquet_yaz(p, f.iter().filter(|(_, s)| !s.gun.is_empty()).map(|(t, s)| {
        let fl = |v: &Vec<f64>| Arc::new(Float64Array::from(v.clone())) as ArrayRef;
        let d: ArrayRef = Arc::new(Date32Array::from(s.gun.clone()));
        Ok(RecordBatch::try_from_iter([
            ("date", cast(&d, &ts)?),
            ("ticker", Arc::new(LargeStringArray::from(vec![t.as_str(); s.gun.len()])) as ArrayRef),
            ("high", fl(&s.yuksek)), ("low", fl(&s.dusuk)), ("close", fl(&s.kapanis)), ("volume", fl(&s.hacim)),
        ])?)
    }))
}
pub fn epu_yaz(p: &Path, e: &[(Gun, f64)]) -> Result<()> {
    let ts = DataType::Timestamp(arrow_schema::TimeUnit::Microsecond, None);
    let d: ArrayRef = Arc::new(Date32Array::from(e.iter().map(|x| x.0).collect::<Vec<_>>()));
    let v: ArrayRef = Arc::new(Float64Array::from(e.iter().map(|x| x.1).collect::<Vec<_>>()));
    parquet_yaz(p, std::iter::once(Ok(RecordBatch::try_from_iter([("date", cast(&d, &ts)?), ("epu", v)])?)))
}
pub fn epu_oku() -> Result<Vec<(Gun, f64)>> {
    let mut m = BTreeMap::new();
    if yol("epu.parquet").exists() {
        parquet_oku(&yol("epu.parquet"), &[("date", DataType::Date32), ("epu", DataType::Float64)], |k| {
            for i in 0..k[0].len() {
                if let Some(g) = gunu(&k[0], i) {
                    m.insert(g, sayi(&k[1], i));
                }
            }
        })?;
    }
    Ok(m.into_iter().collect())
}

/// S&P 500 ve VIX (S&P'nin işlem gördüğü günler).
pub struct Piyasa {
    pub gun: Vec<Gun>,
    pub spy: Vec<f64>,
    pub vix: Vec<f64>,
}
/// Piyasa dosyası hisse fiyatlarından yeni olabilir (her gün güncellenir): fiyatların son gününden sonrası alınmaz.
pub fn piyasa_oku(fiyat: &Fiyatlar) -> Result<Piyasa> {
    let son = fiyat.values().filter_map(|s| s.gun.last()).max().copied().context("fiyat verisi boş")?;
    let f = fiyat_oku(&yol("market.parquet"))?;
    let spy = f.get("SPY").context("market.parquet içinde SPY yok")?;
    let vix = f.get("^VIX").context("market.parquet içinde ^VIX yok")?;
    let i: Vec<usize> = (0..spy.gun.len()).filter(|&i| !spy.kapanis[i].is_nan() && spy.gun[i] <= son).collect();
    Ok(Piyasa {
        gun: i.iter().map(|&i| spy.gun[i]).collect(),
        spy: i.iter().map(|&i| spy.kapanis[i]).collect(),
        vix: hizala(vix, &i.iter().map(|&i| spy.gun[i]).collect::<Vec<_>>()),
    })
}
/// Serinin kapanışlarını verilen takvime oturtur; işlem olmayan gün NaN.
pub fn hizala(s: &Seri, takvim: &[Gun]) -> Vec<f64> {
    hizala_v(&s.gun, &s.kapanis, takvim)
}
pub fn hizala_v(g: &[Gun], v: &[f64], takvim: &[Gun]) -> Vec<f64> {
    let mut j = 0;
    takvim.iter().map(|t| {
        while j < g.len() && g[j] < *t {
            j += 1;
        }
        if j < g.len() && g[j] == *t { v[j] } else { f64::NAN }
    }).collect()
}
pub fn takvim<'a>(f: impl Iterator<Item = &'a Seri>) -> Vec<Gun> {
    let s: std::collections::BTreeSet<Gun> = f.flat_map(|s| s.gun.iter().copied()).collect();
    s.into_iter().collect()
}

pub fn csv_oku(ad: &str) -> Result<Vec<HashMap<String, String>>> {
    if !yol(ad).exists() {
        return Ok(vec![]);
    }
    let mut r = csv::Reader::from_path(yol(ad))?;
    Ok(r.deserialize().collect::<Result<_, _>>()?)
}
/// Hisse → sektör: S&P 500 için resmi sektör, diğerleri için SEC kodundan çevrilen.
pub fn sektorler() -> Result<HashMap<String, String>> {
    let mut m = HashMap::new();
    for ad in ["sektorler.csv", "sp500.csv"] {
        for r in csv_oku(ad)? {
            m.insert(r["ticker"].clone(), r["sector"].clone());
        }
    }
    Ok(m)
}
pub fn evren() -> Result<Vec<String>> {
    let mut s = std::collections::BTreeSet::new();
    for ad in ["likit_hisseler.csv", "sp500.csv"] {
        s.extend(csv_oku(ad)?.into_iter().map(|r| r["ticker"].clone()));
    }
    Ok(s.into_iter().collect())
}
