//! HTTP istekleri. Test için adresler yalnızca bu bilgisayardaki sahte sunucuya yönlendirilebilir.
use anyhow::Result;
use std::{sync::OnceLock, time::Duration};

pub fn istemci() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).try_proxy_from_env(true).build())
}
pub fn adres(u: &str) -> String {
    match std::env::var("BOT_TEST_SUNUCU") {
        Ok(t) if t.starts_with("http://127.0.0.1:") => format!("{t}/{}", u.trim_start_matches("https://")),
        _ => u.to_string(),
    }
}
pub fn metin(url: &str, ua: &str, sn: u64) -> Result<String> {
    Ok(istemci().get(&adres(url)).set("User-Agent", ua).timeout(Duration::from_secs(sn)).call()?.into_string()?)
}
/// Hata internet / sunucu kaynaklı mı? (öyleyse 5 dk sonra tekrar denenir)
pub fn baglanti_hatasi(e: &anyhow::Error) -> bool {
    e.chain().any(|c| match c.downcast_ref::<ureq::Error>() {
        Some(ureq::Error::Status(k, _)) => *k == 429 || *k >= 500,
        Some(ureq::Error::Transport(_)) => true,
        None => c.downcast_ref::<std::io::Error>().is_some_and(|i| i.kind() != std::io::ErrorKind::NotFound),
    })
}
