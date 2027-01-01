use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Station {
    pub name: String,
    pub ip: Ipv4Addr,
    #[serde(default = "port")]
    pub port: u16,
    #[serde(default = "limit")]
    pub max: u16,
    #[serde(default)]
    pub count_disconnected: bool,
    #[serde(default)]
    pub note: String,
}
fn limit() -> u16 {
    2
}
fn port() -> u16 {
    3389
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct User {
    pub name: String,
    pub start: i64,
    pub state: i32,
}
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Sample {
    pub users: Vec<User>,
    pub error: String,
    pub offline: bool,
    pub at: u64,
}
impl Sample {
    pub fn state(&self, host: &Station) -> &'static str {
        if self.offline {
            return "离线";
        }
        if !self.error.is_empty() || self.at == 0 {
            return "查询异常";
        }
        let occupied = self
            .users
            .iter()
            .filter(|u| u.state == 0 || (host.count_disconnected && u.state == 4))
            .count();
        if occupied >= host.max as usize {
            return "已满";
        }
        if self.users.iter().any(|u| !matches!(u.state, 0 | 4)) {
            return "待确认";
        }
        if occupied == 0 {
            "空闲"
        } else {
            "可用"
        }
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub hosts: Vec<Station>,
    pub seconds: u32,
    pub theme: String,
    pub layout: String,
    pub startup: bool,
    pub minimize: bool,
    pub hide: bool,
    pub all: bool,
    pub once: bool,
    pub watch: Vec<Ipv4Addr>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            hosts: vec![],
            seconds: 10,
            theme: "system".into(),
            layout: "card".into(),
            startup: false,
            minimize: true,
            hide: true,
            all: false,
            once: true,
            watch: vec![],
        }
    }
}
impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=3600).contains(&self.seconds)
            || !matches!(self.theme.as_str(), "system" | "light" | "dark")
            || !matches!(self.layout.as_str(), "card" | "list")
        {
            return Err("设置无效".into());
        }
        for (i, h) in self.hosts.iter().enumerate() {
            if !h.ip.is_private()
                || h.port == 0
                || h.max == 0
                || h.name.trim().is_empty()
                || h.name.len() > 200
                || h.note.len() > 512
                || self.hosts[..i].iter().any(|v| v.ip == h.ip)
            {
                return Err(format!(
                    "请检查名称、内网 IPv4、重复地址、端口及人数上限 ({})",
                    h.ip
                ));
            }
        }
        Ok(())
    }
    pub fn notify(&mut self, h: &Station, before: &str, after: &str) -> bool {
        if before != "已满"
            || !matches!(after, "空闲" | "可用")
            || !(self.all || self.watch.contains(&h.ip))
        {
            return false;
        }
        if self.once {
            self.all = false;
            self.watch.retain(|ip| *ip != h.ip)
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Config {
        serde_json::from_str(r#"{"hosts":[{"name":"WS","ip":"192.168.1.3"}]}"#).unwrap()
    }
    #[test]
    fn defaults() {
        let c = example();
        assert_eq!((c.seconds, c.hosts[0].max, c.hosts[0].port), (10, 2, 3389));
        assert!(c.validate().is_ok())
    }
    #[test]
    fn reject_duplicates() {
        let mut c = example();
        c.hosts.push(c.hosts[0].clone());
        assert!(c.validate().is_err())
    }
    #[test]
    fn states() {
        let mut c = example();
        let mut h = c.hosts[0].clone();
        assert!(!h.count_disconnected);
        h.max = 3;
        let mut s = Sample::default();
        assert_eq!(s.state(&h), "查询异常");
        s.at = 1;
        assert_eq!(s.state(&h), "空闲");
        s.users = vec![
            User {
                name: "test".into(),
                state: 4,
                start: 0
            };
            4
        ];
        assert_eq!(s.state(&h), "空闲");
        c.all = true;
        assert!(c.notify(&h, "已满", s.state(&h)));
        for n in 0..3 {
            s.users[n].state = 0;
            assert_eq!(s.state(&h), if n == 2 { "已满" } else { "可用" });
        }
        for u in &mut s.users {
            u.state = 4
        }
        h.count_disconnected = true;
        assert_eq!(s.state(&h), "已满");
        s.users.truncate(1);
        assert_eq!(s.state(&h), "可用");
        s.users[0].state = 2;
        assert_eq!(s.state(&h), "待确认");
        s.error = "denied".into();
        assert_eq!(s.state(&h), "查询异常");
        s.offline = true;
        assert_eq!(s.state(&h), "离线");
    }
    #[test]
    fn alerts() {
        let mut c = example();
        let h = c.hosts[0].clone();
        c.all = true;
        assert!(!c.notify(&h, "已满", "待确认"));
        assert!(c.notify(&h, "已满", "可用"));
        assert!(!c.notify(&h, "已满", "空闲"));
        c.once = false;
        c.watch.push(h.ip);
        for _ in 0..2 {
            assert!(c.notify(&h, "已满", "空闲"))
        }
    }
}

/// Compare published tags, including prereleases. Never treat a source commit as an installer.
pub fn release_status(data: &[u8]) -> Result<String, String> {
    use semver::Version;
    let list: Vec<serde_json::Value> =
        serde_json::from_slice(data).map_err(|_| "GitHub 返回的数据无法解析")?;
    let current = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
    let latest = list
        .iter()
        .filter(|v| v["draft"] == false)
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?;
            let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
            let zip = r["assets"].as_array().is_some_and(|a| {
                a.iter().any(|x| {
                    x["name"]
                        .as_str()
                        .is_some_and(|s| s.to_ascii_lowercase().ends_with("win64.zip"))
                })
            });
            Some((version, zip))
        })
        .max_by(|a, b| a.0.cmp_precedence(&b.0));
    Ok(match latest {
        None => "未找到可识别的发行版（含测试版）。可以查看仓库中的源码版本。".into(),
        Some((v, zip)) if v.cmp_precedence(&current).is_gt() => format!(
            "发现新版本 v{v}。{}",
            if zip {
                "请前往发行版下载 Windows 安装包。"
            } else {
                "请查看发行版，暂未检测到 win64.zip 附件。"
            }
        ),
        Some((v, _)) if v.cmp_precedence(&current).is_eq() => format!("已是最新发行版 v{v}。"),
        Some((v, _)) => format!("当前版本高于最新发行版 v{v}。"),
    })
}
#[test]
fn release_checks() {
    assert!(release_status(b"[]").unwrap().contains("未找到"));
    assert!(release_status(b"{}").is_err());
    let v = serde_json::json!([{"draft":false,"tag_name":"v1.0.0-beta.10","assets":[{"name":"SimDesk-win64.zip"}]},{"draft":false,"tag_name":"1.0.0-beta.9"},{"draft":true,"tag_name":"v3.0.0"}]);
    let result = release_status(v.to_string().as_bytes()).unwrap();
    assert!(result.contains("beta.10") && result.contains("下载"));
    let v = serde_json::json!([{"draft":false,"tag_name":env!("CARGO_PKG_VERSION")}]);
    assert!(release_status(v.to_string().as_bytes())
        .unwrap()
        .contains("已是最新"));
}

pub fn update_error(
    code: u32,
    remaining: Option<u64>,
    retry: Option<u64>,
    reset: Option<u64>,
    now: u64,
) -> String {
    let cause = if remaining == Some(0) {
        "GitHub API 请求额度已用完"
    } else if code == 429 || retry.is_some() {
        "请求受到限流"
    } else {
        "访问被拒，未确认是否限流"
    };
    let delay = retry.or_else(|| {
        if remaining == Some(0) {
            reset.and_then(|t| t.checked_sub(now))
        } else {
            None
        }
    });
    match delay {
        Some(seconds) => format!(
            "HTTP {code} · {cause}，约 {} 分钟后重试",
            seconds.div_ceil(60).max(1)
        ),
        None => format!("HTTP {code} · {cause}"),
    }
}
#[test]
fn update_errors() {
    assert!(update_error(403, None, None, None, 0).contains("访问被拒"));
    assert!(update_error(403, Some(0), None, Some(500), 370).contains("3 分钟"));
    assert!(update_error(429, None, Some(80), None, 0).contains("2 分钟"));
    assert!(update_error(403, Some(3), None, Some(500), 370).contains("未确认"));
}
