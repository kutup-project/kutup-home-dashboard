use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, bail};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default = "default_listen")]
    pub listen: SocketAddr,
    #[serde(default = "default_db")]
    pub db: PathBuf,
    #[serde(default = "default_title")]
    pub title: String,
    /// Built frontend (web/dist). When unset only the API is served.
    pub static_dir: Option<PathBuf>,
    #[serde(default = "default_interval")]
    pub check_interval_secs: u64,
    #[serde(default = "default_timeout")]
    pub check_timeout_secs: u64,
    #[serde(default = "default_retention")]
    pub retention_days: u32,
    #[serde(default, rename = "group")]
    pub groups: Vec<Group>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub name: String,
    #[serde(default, rename = "service")]
    pub services: Vec<Service>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub name: String,
    /// Link opened when the card is clicked.
    pub url: Option<String>,
    pub desc: Option<String>,
    /// "http" (default when url is set: GET url), "none", "tcp:host:port" or a full http(s) URL.
    pub check: Option<String>,
    /// Machine that is often off on purpose: shown grey ("off") instead of red when down.
    #[serde(default)]
    pub optional: bool,
    /// Accept invalid/self-signed TLS certificates for the check.
    #[serde(default)]
    pub insecure: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    Http(String),
    Tcp(String),
    None,
}

/// A service reduced to what the checker needs.
#[derive(Debug, Clone)]
pub struct Target {
    pub key: String,
    pub check: Check,
    pub insecure: bool,
}

impl Service {
    pub fn key(&self) -> String {
        slug(&self.name)
    }

    pub fn check(&self) -> anyhow::Result<Check> {
        Ok(match self.check.as_deref().map(str::trim) {
            None | Some("http") => match &self.url {
                Some(url) => Check::Http(url.clone()),
                None if self.check.is_some() => bail!("check = \"http\" needs a url"),
                None => Check::None,
            },
            Some("none") => Check::None,
            Some(s) if s.starts_with("http://") || s.starts_with("https://") => {
                Check::Http(s.to_string())
            }
            Some(s) if s.starts_with("tcp:") => {
                let addr = &s[4..];
                if !addr.contains(':') {
                    bail!("tcp check needs host:port, got {addr:?}");
                }
                Check::Tcp(addr.to_string())
            }
            Some(other) => {
                bail!("unknown check {other:?} (use http, none, tcp:host:port or a URL)")
            }
        })
    }
}

impl Config {
    pub fn interval(&self) -> Duration {
        Duration::from_secs(self.check_interval_secs)
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_secs(self.check_timeout_secs)
    }

    pub fn services(&self) -> impl Iterator<Item = &Service> {
        self.groups.iter().flat_map(|g| g.services.iter())
    }

    pub fn targets(&self) -> Vec<Target> {
        self.services()
            .filter_map(|s| match s.check() {
                Ok(Check::None) | Err(_) => None,
                Ok(check) => Some(Target {
                    key: s.key(),
                    check,
                    insecure: s.insecure,
                }),
            })
            .collect()
    }

    fn validate(&self) -> anyhow::Result<()> {
        if self.check_interval_secs < 10 {
            bail!("check_interval_secs must be >= 10");
        }
        if self.check_timeout_secs == 0 || self.check_timeout_secs >= self.check_interval_secs {
            bail!("check_timeout_secs must be > 0 and < check_interval_secs");
        }
        let mut seen = HashSet::new();
        for s in self.services() {
            let key = s.key();
            if key.is_empty() {
                bail!("service name {:?} gives an empty key", s.name);
            }
            if !seen.insert(key.clone()) {
                bail!("duplicate service key {key:?} (names must be unique)");
            }
            s.check().with_context(|| format!("service {:?}", s.name))?;
        }
        Ok(())
    }
}

pub fn parse(text: &str) -> anyhow::Result<Config> {
    let cfg: Config = toml::from_str(text)?;
    cfg.validate()?;
    Ok(cfg)
}

pub fn load(path: &Path) -> anyhow::Result<Config> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    parse(&text).with_context(|| format!("parsing {}", path.display()))
}

pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

fn default_listen() -> SocketAddr {
    ([127, 0, 0, 1], 8080).into()
}
fn default_db() -> PathBuf {
    "/var/lib/kutup-home/kutup-home.db".into()
}
fn default_title() -> String {
    "Home".into()
}
fn default_interval() -> u64 {
    60
}
fn default_timeout() -> u64 {
    5
}
fn default_retention() -> u32 {
    14
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_checks() {
        let cfg = parse(
            r#"
            [[group]]
            name = "Infra"
            [[group.service]]
            name = "server 2"
            url = "https://server2.example.com:8443"
            [[group.service]]
            name = "Git"
            check = "tcp:192.0.2.10:22"
            optional = true
            [[group.service]]
            name = "Registrar"
            url = "https://dash.example.net"
            check = "none"
            "#,
        )
        .unwrap();
        let s: Vec<_> = cfg.services().collect();
        assert_eq!(s[0].key(), "server-2");
        assert_eq!(
            s[0].check().unwrap(),
            Check::Http("https://server2.example.com:8443".into())
        );
        assert_eq!(s[1].check().unwrap(), Check::Tcp("192.0.2.10:22".into()));
        assert_eq!(s[2].check().unwrap(), Check::None);
        assert_eq!(cfg.targets().len(), 2);
    }

    #[test]
    fn rejects_duplicates_and_bad_checks() {
        let dup = "[[group]]\nname='a'\n[[group.service]]\nname='X'\n[[group.service]]\nname='x'\n";
        assert!(parse(dup).is_err());
        let bad = "[[group]]\nname='a'\n[[group.service]]\nname='X'\ncheck='ping'\n";
        assert!(parse(bad).is_err());
        let noport = "[[group]]\nname='a'\n[[group.service]]\nname='X'\ncheck='tcp:host'\n";
        assert!(parse(noport).is_err());
    }

    /// The shipped example must stay loadable as it is.
    #[test]
    fn example_config_loads() {
        let path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/config.example.toml"));
        let cfg = load(path).unwrap();
        assert_eq!(cfg.groups.len(), 3);
        assert_eq!(cfg.services().count(), 6);
        assert_eq!(cfg.targets().len(), 5, "\"Registrar\" has check = \"none\"");
        assert!(cfg.static_dir.is_some());
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Media Server"), "media-server");
        assert_eq!(slug("  NAS (backup) "), "nas-backup");
    }
}
