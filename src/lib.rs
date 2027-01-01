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
    pub fn state(&self, max: u16) -> &'static str {
        if self.offline {
            return "离线";
        }
        if !self.error.is_empty() || self.at == 0 {
            return "查询异常";
        }
        if self.users.iter().filter(|u| u.state == 0).count() >= max as usize {
            return "已满";
        }
        if self.users.iter().any(|u| u.state != 0) {
            return "待确认";
        }
        if self.users.is_empty() {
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
        let mut s = Sample::default();
        assert_eq!(s.state(2), "查询异常");
        s.at = 1;
        assert_eq!(s.state(2), "空闲");
        s.users.push(User {
            name: "u".into(),
            start: 0,
            state: 0,
        });
        assert_eq!(s.state(1), "已满");
        assert_eq!(s.state(2), "可用");
        s.users[0].state = 4;
        assert_eq!(s.state(2), "待确认");
        s.error = "denied".into();
        assert_eq!(s.state(2), "查询异常")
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
