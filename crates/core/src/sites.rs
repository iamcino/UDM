//! What the person set for one site: a folder, a number of connections and a
//! login. Also the login and address of UDM's own proxy.
//!
//! Passwords are stored only sealed with DPAPI for the current Windows user
//! ([`crate::request_context`] has the same policy) and never logged.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::{Error, Result};

/// The most sites a settings file may hold.
pub const MAX_SITES: usize = 200;

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SiteRule {
    /// `example.com`, or `nas.local:5001` to mean that port only.
    pub site: String,
    /// Empty: the usual folder.
    pub folder: String,
    /// 0: the usual number.
    pub connections: u32,
    /// Empty: no login.
    pub user: String,
    /// The password, sealed. Never the password itself.
    pub password_sealed: String,
}

impl std::fmt::Debug for SiteRule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SiteRule")
            .field("site", &self.site)
            .field("folder", &self.folder)
            .field("connections", &self.connections)
            .field("login", &!self.user.is_empty())
            .finish()
    }
}

/// What the person typed for a site, as `host` or `host:port`. A pasted link
/// works too.
pub fn parse_site(text: &str) -> Result<String> {
    let bad = || Error::Other(format!("`{}` is not a site address", text.trim()));
    let text = text.trim();
    let with_scheme = if text.contains("://") {
        text.to_string()
    } else {
        format!("http://{text}")
    };
    let url = Url::parse(&with_scheme).map_err(|_| bad())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(bad());
    }
    let host = url.host_str().filter(|h| !h.is_empty()).ok_or_else(bad)?;
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    // `Url` drops the port its scheme implies, so a plain host has none.
    Ok(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    })
}

fn split(site: &str) -> (&str, Option<u16>) {
    // An IPv6 address keeps its brackets, so the last colon outside them is
    // the port.
    match site.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, port.parse().ok()),
        _ => (site, None),
    }
}

impl SiteRule {
    /// 0 when it does not apply, else larger for the closer match.
    fn closeness(&self, host: &str, port: Option<u16>) -> usize {
        let (site, site_port) = split(&self.site);
        if site.is_empty() || (site_port.is_some() && site_port != port) {
            return 0;
        }
        let below = host
            .strip_suffix(site)
            .is_some_and(|rest| rest.ends_with('.'))
            && host.parse::<std::net::IpAddr>().is_err();
        if host == site || below {
            site.len() * 4 + usize::from(host == site) * 2 + usize::from(site_port.is_some())
        } else {
            0
        }
    }
}

/// The rule for `url`: the closest site wins, subdomains included.
pub fn rule_for<'a>(rules: &'a [SiteRule], url: &str) -> Option<&'a SiteRule> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    let port = url.port_or_known_default();
    rules
        .iter()
        .map(|rule| (rule.closeness(&host, port), rule))
        .filter(|(close, _)| *close > 0)
        .max_by_key(|(close, _)| *close)
        .map(|(_, rule)| rule)
}

/// A name and password, ready to send.
#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    pub user: String,
    pub password: String,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Login(..)")
    }
}

/// The logins to send, each to its exact host only: a login is for the
/// address the person wrote, not for every machine below it.
#[derive(Clone, Debug, Default)]
pub struct Logins(Vec<(String, Login)>);

impl Logins {
    pub fn new(logins: impl IntoIterator<Item = (String, Login)>) -> Self {
        Logins(logins.into_iter().collect())
    }

    pub fn from_rules(rules: &[SiteRule]) -> Self {
        Self::new(rules.iter().filter(|r| !r.user.is_empty()).filter_map(|r| {
            let password = if r.password_sealed.is_empty() {
                String::new()
            } else {
                crate::request_context::unseal_text(&r.password_sealed)?
            };
            Some((
                r.site.clone(),
                Login {
                    user: r.user.clone(),
                    password,
                },
            ))
        }))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The `Authorization` value for `url`, if the person set a login there.
    pub fn basic_for(&self, url: &Url) -> Option<String> {
        let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
        let port = url.port_or_known_default();
        self.0
            .iter()
            .filter(|(site, _)| {
                let (name, wanted) = split(site);
                name == host && (wanted.is_none() || wanted == port)
            })
            .max_by_key(|(site, _)| split(site).1.is_some())
            .map(|(_, login)| {
                let pair = format!("{}:{}", login.user, login.password);
                format!("Basic {}", crate::capture_ws::base64(pair.as_bytes()))
            })
    }
}

/// UDM's own proxy, as the person typed it.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OwnProxy {
    /// Use this one instead of the one Windows uses.
    pub on: bool,
    /// `http://host:port` or `socks5://host:port`.
    pub address: String,
    pub user: String,
    pub password_sealed: String,
}

impl std::fmt::Debug for OwnProxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OwnProxy")
            .field("on", &self.on)
            .field("address", &self.address)
            .field("login", &!self.user.is_empty())
            .finish()
    }
}

/// `host:port` means an HTTP proxy. A login inside the address is refused:
/// it would be stored as plain text.
pub fn parse_proxy(text: &str) -> Result<String> {
    let bad = |why: &str| Error::Other(format!("`{}` {why}", text.trim()));
    let text = text.trim();
    let full = if text.contains("://") {
        text.to_string()
    } else {
        format!("http://{text}")
    };
    let url = Url::parse(&full).map_err(|_| bad("is not a proxy address"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::Other(
            "write the proxy login in its own fields, not in the address".into(),
        ));
    }
    let scheme = match url.scheme() {
        "http" => "http",
        "socks5" | "socks5h" | "socks" => "socks5",
        _ => return Err(bad("is not an http or socks5 proxy")),
    };
    let host = url
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| bad("is not a proxy address"))?;
    let port = url
        .port()
        .unwrap_or(if scheme == "http" { 80 } else { 1080 });
    Ok(format!("{scheme}://{host}:{port}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(site: &str) -> SiteRule {
        SiteRule {
            site: site.into(),
            ..SiteRule::default()
        }
    }

    #[test]
    fn a_site_is_a_host_with_an_optional_port() {
        for (typed, site) in [
            ("Example.com", "example.com"),
            (" https://example.com/a/b?c ", "example.com"),
            ("nas.local:5001", "nas.local:5001"),
            ("https://example.com:443/", "example.com"),
            ("203.0.113.5", "203.0.113.5"),
            ("[fe80::1]:8080", "[fe80::1]:8080"),
        ] {
            assert_eq!(parse_site(typed).unwrap(), site, "{typed}");
        }
        for bad in ["", "   ", "ftp://example.com", "a b", "http://"] {
            assert!(parse_site(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_closest_site_wins_and_lookalikes_do_not_match() {
        let rules = [
            rule("example.com"),
            rule("cdn.example.com"),
            rule("example.com:8443"),
        ];
        let site = |url: &str| rule_for(&rules, url).map(|r| r.site.as_str());
        assert_eq!(site("https://example.com/f"), Some("example.com"));
        assert_eq!(site("https://dl.example.com/f"), Some("example.com"));
        assert_eq!(site("https://a.cdn.example.com/f"), Some("cdn.example.com"));
        assert_eq!(site("https://example.com:8443/f"), Some("example.com:8443"));
        assert_eq!(site("https://notexample.com/f"), None);
        assert_eq!(site("https://example.com.evil.test/f"), None);
        assert_eq!(rule_for(&[rule("113.5")], "http://203.0.113.5/"), None);
    }

    #[test]
    fn a_login_goes_to_its_exact_host_only() {
        let logins = Logins::new([(
            "nas.local".to_string(),
            Login {
                user: "Aladdin".into(),
                password: "open sesame".into(),
            },
        )]);
        let basic = |url: &str| logins.basic_for(&Url::parse(url).unwrap());
        // The example pair of RFC 7617.
        assert_eq!(
            basic("http://nas.local/f").as_deref(),
            Some("Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ==")
        );
        assert!(basic("https://NAS.local:5001/f").is_some());
        assert_eq!(basic("http://a.nas.local/f"), None);
        assert_eq!(basic("http://nas.local.evil.test/f"), None);
        assert_eq!(format!("{logins:?}").contains("sesame"), false);
    }

    #[test]
    fn proxy_addresses() {
        assert_eq!(
            parse_proxy("203.0.113.1:3128").unwrap(),
            "http://203.0.113.1:3128"
        );
        assert_eq!(
            parse_proxy("socks5h://p.test").unwrap(),
            "socks5://p.test:1080"
        );
        assert!(parse_proxy("http://me:pw@p.test:1").is_err());
        assert!(parse_proxy("ftp://p.test").is_err());
        assert!(parse_proxy("").is_err());
    }
}
