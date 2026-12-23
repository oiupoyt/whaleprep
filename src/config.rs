use std::net::IpAddr;
use std::path::PathBuf;

use anyhow::{Context, bail, ensure};
use reqwest::Url;

#[derive(Clone)]
pub struct Config {
    pub addr: String,
    pub app_db: PathBuf,
    pub bank_db: PathBuf,
    pub static_dir: PathBuf,
    /// Scheme, host and port that browsers use to reach the site, without a trailing slash.
    pub origin: String,
    pub google_id: Option<String>,
    pub google_secret: Option<String>,
    pub test_login: bool,
    /// Page-count site that pages may load from, if any.
    pub stats_origin: Option<String>,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::read(|name| std::env::var(name).ok())
    }

    fn read(var: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let var = |name| var(name).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let addr = var("WHALEPREP_ADDR").unwrap_or_else(|| "127.0.0.1:8080".into());
        let origin = match var("WHALEPREP_ORIGIN") {
            Some(origin) => origin,
            None if is_loopback(host(&addr)) => format!("http://{addr}"),
            None => bail!("set WHALEPREP_ORIGIN to the site's public address, because {addr} is not a loopback address"),
        };
        let test_login = match var("WHALEPREP_TEST_LOGIN").as_deref() {
            None | Some("0") => false,
            Some("1") => true,
            Some(other) => bail!("WHALEPREP_TEST_LOGIN must be 0 or 1, not {other}"),
        };
        Ok(Self {
            origin: clean_origin("WHALEPREP_ORIGIN", &origin)?,
            stats_origin: var("WHALEPREP_STATS_ORIGIN").map(|raw| clean_origin("WHALEPREP_STATS_ORIGIN", &raw)).transpose()?,
            app_db: var("WHALEPREP_DB").unwrap_or_else(|| "app.db".into()).into(),
            bank_db: var("WHALEPREP_BANK").unwrap_or_else(|| "bank.db".into()).into(),
            static_dir: var("WHALEPREP_STATIC").unwrap_or_else(|| "static".into()).into(),
            google_id: var("GOOGLE_CLIENT_ID"),
            google_secret: var("GOOGLE_CLIENT_SECRET"),
            test_login,
            addr,
        })
    }

    /// Refuses settings that would be unsafe to run with.
    pub fn check(&self) -> anyhow::Result<()> {
        if self.test_login {
            ensure!(is_loopback(host(&self.addr)), "test login is only for a loopback address, not {}", self.addr);
            // A tunnel can make a loopback address public, so the origin must be local too.
            ensure!(self.is_local(), "test login is not allowed with the public origin {}", self.origin);
        }
        Ok(())
    }

    /// Whether browsers reach the site on this machine. The live site also listens on loopback,
    /// behind a tunnel, so `addr` cannot tell.
    pub fn is_local(&self) -> bool {
        Url::parse(&self.origin).is_ok_and(|origin| origin.host_str().is_some_and(is_loopback))
    }
}

/// Gives the address exactly as browsers write it in an `Origin` header.
fn clean_origin(name: &str, raw: &str) -> anyhow::Result<String> {
    let url = Url::parse(raw).with_context(|| format!("{name} is not a web address: {raw}"))?;
    ensure!(matches!(url.scheme(), "http" | "https"), "{name} must start with http:// or https://");
    ensure!(url.path() == "/" && url.query().is_none(), "{name} must not contain a path");
    Ok(url.origin().ascii_serialization())
}

pub(crate) fn host(addr: &str) -> &str {
    addr.rsplit_once(':').map_or(addr, |(host, _)| host)
}

pub(crate) fn is_loopback(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(vars: &[(&str, &str)]) -> anyhow::Result<Config> {
        Config::read(|name| vars.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string()))
    }

    fn with_test_login(addr: &str, origin: &str) -> anyhow::Result<()> {
        read(&[("WHALEPREP_ADDR", addr), ("WHALEPREP_ORIGIN", origin), ("WHALEPREP_TEST_LOGIN", "1")])?.check()
    }

    #[test]
    fn defaults_suit_a_local_run() {
        let c = read(&[]).unwrap();
        assert_eq!((c.addr.as_str(), c.origin.as_str()), ("127.0.0.1:8080", "http://127.0.0.1:8080"));
        assert_eq!((c.app_db, c.bank_db, c.static_dir), ("app.db".into(), "bank.db".into(), "static".into()));
        assert!(c.google_id.is_none() && c.google_secret.is_none() && !c.test_login);
    }

    #[test]
    fn blank_values_count_as_unset() {
        let c = read(&[("GOOGLE_CLIENT_ID", ""), ("GOOGLE_CLIENT_SECRET", " "), ("WHALEPREP_TEST_LOGIN", "")]).unwrap();
        assert!(c.google_id.is_none() && c.google_secret.is_none() && !c.test_login);
    }

    #[test]
    fn origin_loses_its_trailing_slash() {
        assert_eq!(read(&[("WHALEPREP_ORIGIN", "https://prep.example/")]).unwrap().origin, "https://prep.example");
    }

    #[test]
    fn origin_must_be_a_web_address_without_a_path() {
        for bad in ["prep.example", "https://", "https://prep.example/app", "ftp://prep.example"] {
            assert!(read(&[("WHALEPREP_ORIGIN", bad)]).is_err(), "{bad}");
        }
    }

    #[test]
    fn stats_are_off_unless_set() {
        assert!(read(&[]).unwrap().stats_origin.is_none());
        let c = read(&[("WHALEPREP_STATS_ORIGIN", "https://stats.example/")]).unwrap();
        assert_eq!(c.stats_origin.as_deref(), Some("https://stats.example"));
        let err = read(&[("WHALEPREP_STATS_ORIGIN", "stats.example")]).err().unwrap();
        assert!(err.to_string().contains("WHALEPREP_STATS_ORIGIN"), "{err}");
    }

    #[test]
    fn a_public_address_needs_an_origin() {
        assert!(read(&[("WHALEPREP_ADDR", "0.0.0.0:8080")]).is_err());
        assert!(read(&[("WHALEPREP_ADDR", "0.0.0.0:8080"), ("WHALEPREP_ORIGIN", "https://prep.example")]).is_ok());
    }

    #[test]
    fn test_login_switch_must_be_clear() {
        assert!(read(&[("WHALEPREP_TEST_LOGIN", "1")]).unwrap().test_login);
        assert!(!read(&[("WHALEPREP_TEST_LOGIN", "0")]).unwrap().test_login);
        assert!(read(&[("WHALEPREP_TEST_LOGIN", "maybe")]).is_err());
    }

    #[test]
    fn test_login_works_only_on_this_machine() {
        for addr in ["127.0.0.1:80", "[::1]:80", "localhost:80"] {
            assert!(with_test_login(addr, &format!("http://{addr}")).is_ok(), "{addr}");
        }
        for addr in ["0.0.0.0:80", "[::]:80", "192.168.1.4:80", "localhost.evil.example:80"] {
            assert!(with_test_login(addr, "http://127.0.0.1:80").is_err(), "{addr}");
        }
    }

    /// A tunnel puts a loopback server on the public internet.
    #[test]
    fn test_login_is_refused_behind_a_public_origin() {
        assert!(with_test_login("127.0.0.1:80", "https://whaleprep.oiupoyt.space").is_err());
    }
}
