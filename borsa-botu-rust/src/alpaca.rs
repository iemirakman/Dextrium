//! Alpaca bağlantısı. Bu sürüm SADECE sanal (paper) hesapla çalışır; gerçek hesap adresi kodda yok.
use crate::ag;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::time::Duration;

const HESAP: &str = "https://paper-api.alpaca.markets/v2";
const VERI: &str = "https://data.alpaca.markets/v1beta1";

pub struct Alpaca {
    anahtar: String,
    gizli: String,
}
pub struct Pozisyon {
    pub hisse: String,
    pub deger: f64,
    pub kar: f64,
}
/// Yahoo "BRK-B" yazar, Alpaca "BRK.B".
fn alpaca_ad(t: &str) -> String {
    t.replace('-', ".")
}
fn sayi(v: &Value, k: &str) -> Result<f64> {
    v[k].as_str().and_then(|s| s.parse().ok()).or(v[k].as_f64()).with_context(|| format!("Alpaca cevabında {k} yok"))
}
impl Alpaca {
    pub fn yeni() -> Result<Alpaca> {
        let al = |k: &str| std::env::var(k).unwrap_or_default().trim().to_string();
        let a = Alpaca { anahtar: al("ALPACA_API_KEY"), gizli: al("ALPACA_SECRET_KEY") };
        if a.anahtar.is_empty() || a.gizli.is_empty() {
            bail!(".env dosyasında ALPACA_API_KEY / ALPACA_SECRET_KEY yok");
        }
        Ok(a)
    }
    fn istek(&self, yontem: &str, url: &str) -> ureq::Request {
        ag::istemci().request(yontem, &ag::adres(url)).timeout(Duration::from_secs(30))
            .set("APCA-API-KEY-ID", &self.anahtar).set("APCA-API-SECRET-KEY", &self.gizli)
    }
    fn al(&self, yol: &str) -> Result<Value> {
        Ok(self.istek("GET", &format!("{HESAP}/{yol}")).call()?.into_json()?)
    }
    pub fn acik_mi(&self) -> Result<(bool, String)> {
        let v = self.al("clock")?;
        Ok((v["is_open"].as_bool().context("piyasa saati okunamadı")?, v["next_open"].as_str().unwrap_or("?").into()))
    }
    /// (bugünkü değer, dünkü kapanış değeri)
    pub fn hesap(&self) -> Result<(f64, f64)> {
        let v = self.al("account")?;
        Ok((sayi(&v, "equity")?, sayi(&v, "last_equity")?))
    }
    pub fn pozisyonlar(&self) -> Result<Vec<Pozisyon>> {
        self.al("positions")?.as_array().context("pozisyonlar okunamadı")?.iter().map(|p| Ok(Pozisyon {
            hisse: p["symbol"].as_str().context("symbol yok")?.replace('.', "-"),
            deger: sayi(p, "market_value")?,
            kar: sayi(p, "unrealized_plpc")?,
        })).collect()
    }
    fn sonuc(r: std::result::Result<ureq::Response, ureq::Error>) -> Result<()> {
        match r {
            Ok(_) => Ok(()),
            Err(ureq::Error::Status(k, c)) => {
                let m: Value = c.into_json().unwrap_or_default();
                bail!("{k}: {}", m["message"].as_str().unwrap_or("reddedildi"))
            }
            Err(e) => Err(e.into()),
        }
    }
    pub fn kapat(&self, t: &str) -> Result<()> {
        Self::sonuc(self.istek("DELETE", &format!("{HESAP}/positions/{}", alpaca_ad(t))).call())
    }
    pub fn hepsini_kapat(&self) -> Result<()> {
        Self::sonuc(self.istek("DELETE", &format!("{HESAP}/positions?cancel_orders=true")).call())
    }
    pub fn emir(&self, t: &str, usd: f64, al: bool) -> Result<()> {
        Self::sonuc(self.istek("POST", &format!("{HESAP}/orders")).send_json(json!({
            "symbol": alpaca_ad(t), "notional": format!("{usd:.2}"), "side": if al { "buy" } else { "sell" },
            "type": "market", "time_in_force": "day"
        })))
    }
    /// (başlık, özet) listesi, yeniden eskiye.
    pub fn haberler(&self, hisse: Option<&str>, saat: i64, sinir: usize) -> Result<Vec<(String, String)>> {
        let bas = (chrono::Utc::now() - chrono::Duration::hours(saat)).format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let mut r = self.istek("GET", &format!("{VERI}/news")).query("start", &bas).query("limit", &sinir.to_string())
            .query("sort", "desc");
        if let Some(h) = hisse {
            r = r.query("symbols", &alpaca_ad(h));
        }
        let v: Value = r.call()?.into_json()?;
        let y = |n: &Value, k: &str| n[k].as_str().unwrap_or("").to_string();
        Ok(v["news"].as_array().map(|a| a.iter().map(|n| (y(n, "headline"), y(n, "summary"))).collect()).unwrap_or_default())
    }
}
