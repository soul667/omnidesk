use anyhow::{anyhow, Result};
use parking_lot::RwLock;
use qrcodegen::{QrCode, QrCodeEcc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
pub const DEFAULT_INITIAL_PASSWORD: &str = "omnidesk2026";

// ---------------------------------------------------------------------------
// Minimal Pure-Rust SHA-1 + HMAC-SHA1 + RFC 6238 TOTP
// ---------------------------------------------------------------------------

fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xEFCDAB89;
    let mut h2: u32 = 0x98BADCFE;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xC3D2E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            let o = i * 4;
            w[i] = u32::from_be_bytes([chunk[o], chunk[o + 1], chunk[o + 2], chunk[o + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha1_digest(key);
        k_block[..20].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5Cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }

    let mut inner = Vec::with_capacity(64 + message.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(message);
    let inner_hash = sha1_digest(&inner);

    let mut outer = [0u8; 84];
    outer[..64].copy_from_slice(&opad);
    outer[64..].copy_from_slice(&inner_hash);
    sha1_digest(&outer)
}

fn hash_password_hex(salt: &str, password: &str) -> String {
    let mac = hmac_sha1(salt.as_bytes(), password.as_bytes());
    let mut s = String::with_capacity(40);
    for b in mac {
        use std::fmt::Write;
        let _ = write!(s, "{:02x}", b);
    }
    s
}

pub fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() * 8).div_ceil(5));
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    for &b in bytes {
        buffer = (buffer << 8) | (b as u32);
        bits_left += 8;
        while bits_left >= 5 {
            bits_left -= 5;
            let idx = ((buffer >> bits_left) & 0x1F) as usize;
            out.push(BASE32_ALPHABET[idx] as char);
        }
    }
    if bits_left > 0 {
        let idx = ((buffer << (5 - bits_left)) & 0x1F) as usize;
        out.push(BASE32_ALPHABET[idx] as char);
    }
    out
}

pub fn base32_decode(input: &str) -> Result<Vec<u8>> {
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    let mut out = Vec::with_capacity(input.len() * 5 / 8);

    for ch in input.chars() {
        if ch == '=' || ch == ' ' || ch == '-' {
            continue;
        }
        let val: u32 = match ch.to_ascii_uppercase() {
            'A'..='Z' => (ch.to_ascii_uppercase() as u32) - ('A' as u32),
            '2'..='7' => (ch as u32) - ('2' as u32) + 26,
            _ => return Err(anyhow!("invalid Base32 character '{}'", ch)),
        };
        buffer = (buffer << 5) | val;
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xFF) as u8);
        }
    }
    Ok(out)
}

pub fn totp_at_unix(secret_raw: &[u8], unix_secs: u64, period: u64) -> u32 {
    let counter = unix_secs / period.max(1);
    let mac = hmac_sha1(secret_raw, &counter.to_be_bytes());
    let offset = (mac[19] & 0x0F) as usize;
    let binary = ((mac[offset] as u32 & 0x7F) << 24)
        | ((mac[offset + 1] as u32) << 16)
        | ((mac[offset + 2] as u32) << 8)
        | (mac[offset + 3] as u32);
    binary % 1_000_000
}

pub fn verify_totp_code(secret_base32: &str, code_str: &str, unix_secs: u64) -> bool {
    let digits: String = code_str.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 6 {
        return false;
    }
    let Ok(user_code) = digits.parse::<u32>() else {
        return false;
    };
    let Ok(secret_raw) = base32_decode(secret_base32) else {
        return false;
    };
    if secret_raw.is_empty() {
        return false;
    }

    for skew in [-30i64, 0, 30] {
        let ts = (unix_secs as i64).saturating_add(skew).max(0) as u64;
        if totp_at_unix(&secret_raw, ts, 30) == user_code {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone)]
pub enum IpCidrRule {
    V4 { net: u32, mask: u32 },
    V6 { net: u128, mask: u128 },
}

impl IpCidrRule {
    pub fn parse(spec: &str) -> Result<Self> {
        let s = spec.trim();
        let (ip_part, prefix_opt) = match s.split_once('/') {
            Some((ip_s, p_s)) => (ip_s.trim(), Some(p_s.trim().parse::<u8>()?)),
            None => (s, None),
        };
        let addr: IpAddr = ip_part
            .parse()
            .map_err(|_| anyhow!("invalid IP address '{}'", ip_part))?;

        match canonical_ip(addr) {
            IpAddr::V4(v4) => {
                let prefix = prefix_opt.unwrap_or(32);
                if prefix > 32 {
                    return Err(anyhow!("IPv4 prefix /{} > 32", prefix));
                }
                let mask = if prefix == 0 {
                    0
                } else {
                    u32::MAX << (32 - prefix)
                };
                Ok(Self::V4 {
                    net: u32::from(v4) & mask,
                    mask,
                })
            }
            IpAddr::V6(v6) => {
                let prefix = prefix_opt.unwrap_or(128);
                if prefix > 128 {
                    return Err(anyhow!("IPv6 prefix /{} > 128", prefix));
                }
                let mask = if prefix == 0 {
                    0
                } else {
                    u128::MAX << (128 - prefix)
                };
                Ok(Self::V6 {
                    net: u128::from(v6) & mask,
                    mask,
                })
            }
        }
    }

    #[inline]
    pub fn matches(&self, addr: IpAddr) -> bool {
        match (self, canonical_ip(addr)) {
            (Self::V4 { net, mask }, IpAddr::V4(v4)) => (u32::from(v4) & *mask) == *net,
            (Self::V6 { net, mask }, IpAddr::V6(v6)) => (u128::from(v6) & *mask) == *net,
            _ => false,
        }
    }
}

#[inline]
pub fn canonical_ip(addr: IpAddr) -> IpAddr {
    match addr {
        IpAddr::V6(v6) => {
            if let Some(mapped_v4) = v6.to_ipv4_mapped() {
                IpAddr::V4(mapped_v4)
            } else {
                IpAddr::V6(v6)
            }
        }
        v4 => v4,
    }
}

#[inline]
pub fn is_loopback_ip(addr: IpAddr) -> bool {
    match canonical_ip(addr) {
        IpAddr::V4(v4) => v4.is_loopback() || v4 == Ipv4Addr::LOCALHOST,
        IpAddr::V6(v6) => v6.is_loopback() || v6 == Ipv6Addr::LOCALHOST,
    }
}

pub fn render_qr_svg(text: &str, dark_color: &str, bg_color: &str) -> Result<String> {
    let qr = QrCode::encode_text(text, QrCodeEcc::Medium)
        .map_err(|e| anyhow!("QR encode failed: {e:?}"))?;
    let size = qr.size();
    let border = 2;
    let dim = size + border * 2;

    let mut path_data = String::with_capacity((size * size * 8) as usize);
    for y in 0..size {
        for x in 0..size {
            if qr.get_module(x, y) {
                use std::fmt::Write;
                let _ = write!(path_data, "M{},{}h1v1h-1z ", x + border, y + border);
            }
        }
    }

    Ok(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {dim} {dim}" shape-rendering="crispEdges"><rect width="100%" height="100%" rx="2" fill="{bg_color}"/><path d="{path_data}" fill="{dark_color}"/></svg>"#
    ))
}

fn infer_platform_tag(ua: &str, is_local: bool) -> String {
    if is_local {
        return "Localhost".into();
    }
    let u = ua.to_ascii_lowercase();
    if u.contains("iphone") {
        "iPhone".into()
    } else if u.contains("ipad") {
        "iPad".into()
    } else if u.contains("android") {
        "Android".into()
    } else if u.contains("macintosh") || u.contains("mac os") {
        "macOS".into()
    } else if u.contains("windows") {
        "Windows".into()
    } else if u.contains("linux") {
        "Linux".into()
    } else {
        "Web Client".into()
    }
}

// ---------------------------------------------------------------------------
// Trusted Device IP Whitelist & Password + 2FA Login Auto-Enrollment
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrustedDeviceIp {
    pub ip: String,
    pub platform_tag: String,
    pub auth_method: String,
    pub first_seen_unix: u64,
    pub last_seen_unix: u64,
    pub connect_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityConfig {
    pub totp_enabled: bool,
    pub require_auth_on_loopback: bool,
    pub password_salt: String,
    pub password_hash: String,
    pub is_default_password: bool,
    pub totp_secret_base32: String,
    pub account_name: String,
    #[serde(default)]
    pub trusted_devices: Vec<TrustedDeviceIp>,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        let salt = generate_random_hex_token(12);
        let hash = hash_password_hex(&salt, DEFAULT_INITIAL_PASSWORD);
        let now = now_unix();
        Self {
            totp_enabled: true,
            require_auth_on_loopback: false,
            password_salt: salt,
            password_hash: hash,
            is_default_password: true,
            totp_secret_base32: generate_random_base32_secret(),
            account_name: "OmniDesk-Workstation".into(),
            trusted_devices: vec![TrustedDeviceIp {
                ip: "127.0.0.1".into(),
                platform_tag: "Localhost".into(),
                auth_method: "本机回环".into(),
                first_seen_unix: now,
                last_seen_unix: now,
                connect_count: 1,
            }],
        }
    }
}

pub struct SecurityGuard {
    config_path: PathBuf,
    config: RwLock<SecurityConfig>,
    online_stream_ips: RwLock<HashMap<String, usize>>,
    stranger_ips_seen: RwLock<HashMap<String, u64>>,
    failed_attempts: RwLock<HashMap<IpAddr, (u32, u64)>>,
}

pub struct OnlineStreamGuard {
    guard: Arc<SecurityGuard>,
    ip: String,
}

impl Drop for OnlineStreamGuard {
    fn drop(&mut self) {
        let mut map = self.guard.online_stream_ips.write();
        if let Some(cnt) = map.get_mut(&self.ip) {
            *cnt = cnt.saturating_sub(1);
            if *cnt == 0 {
                map.remove(&self.ip);
            }
        }
    }
}

impl SecurityGuard {
    pub fn load_or_create(path: impl AsRef<Path>) -> Result<Arc<Self>> {
        let config_path = path.as_ref().to_path_buf();
        // A restart must never replace existing credentials or silently reset a broken file.
        let cfg = match std::fs::read(&config_path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                use std::io::Write;
                let cfg = SecurityConfig::default();
                let mut opts = std::fs::OpenOptions::new();
                opts.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    opts.mode(0o600);
                }
                opts.open(&config_path)?
                    .write_all(&serde_json::to_vec_pretty(&cfg)?)?;
                cfg
            }
            Err(err) => return Err(err.into()),
        };

        let guard = Arc::new(Self {
            config_path,
            config: RwLock::new(cfg),
            online_stream_ips: RwLock::new(HashMap::new()),
            stranger_ips_seen: RwLock::new(HashMap::new()),
            failed_attempts: RwLock::new(HashMap::new()),
        });
        Ok(guard)
    }

    pub fn persist(&self) -> Result<()> {
        let json = serde_json::to_string_pretty(&*self.config.read())?;
        std::fs::write(&self.config_path, json)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                std::fs::set_permissions(&self.config_path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub fn config_snapshot(&self) -> SecurityConfig {
        self.config.read().clone()
    }

    /// Checks whether `peer_ip` is already a trusted whitelisted device IP.
    /// Once an IP passes Password + 2FA once, it is permanently whitelisted and enters directly.
    pub fn is_ip_trusted(&self, peer_ip: IpAddr) -> bool {
        let ip = canonical_ip(peer_ip);
        let ip_s = ip.to_string();

        {
            let cfg = self.config.read();
            if is_loopback_ip(ip) && !cfg.require_auth_on_loopback {
                return true;
            }
            let matched = cfg.trusted_devices.iter().any(|d| {
                d.ip == ip_s
                    || IpCidrRule::parse(&d.ip)
                        .map(|r| r.matches(ip))
                        .unwrap_or(false)
            });
            if matched {
                return true;
            }
        }

        self.stranger_ips_seen.write().insert(ip_s, now_unix());
        false
    }

    /// Authenticates an unfamiliar IP using Admin Password + 6-Digit 2FA TOTP,
    /// then permanently registers that IP into `trusted_devices` so future connections never need to re-enter!
    pub fn authenticate_and_whitelist_ip(
        &self,
        peer_ip: IpAddr,
        password: &str,
        totp_code: &str,
        user_agent: &str,
    ) -> Result<TrustedDeviceIp> {
        let ip = canonical_ip(peer_ip);
        let now = now_unix();

        {
            let mut fails = self.failed_attempts.write();
            if let Some((count, window_start)) = fails.get_mut(&ip) {
                if now.saturating_sub(*window_start) > 60 {
                    *count = 0;
                    *window_start = now;
                } else if *count >= 5 {
                    let wait = 60u64.saturating_sub(now.saturating_sub(*window_start));
                    return Err(anyhow!("尝试次数过多，请等待 {} 秒后再试", wait));
                }
            }
        }

        let (expected_hash, salt, totp_en, secret) = {
            let cfg = self.config.read();
            (
                cfg.password_hash.clone(),
                cfg.password_salt.clone(),
                cfg.totp_enabled,
                cfg.totp_secret_base32.clone(),
            )
        };

        let candidate_hash = hash_password_hex(&salt, password.trim());
        if candidate_hash != expected_hash {
            let mut fails = self.failed_attempts.write();
            let entry = fails.entry(ip).or_insert((0, now));
            entry.0 += 1;
            return Err(anyhow!("管理员密码不正确"));
        }

        if totp_en && !verify_totp_code(&secret, totp_code, now) {
            let mut fails = self.failed_attempts.write();
            let entry = fails.entry(ip).or_insert((0, now));
            entry.0 += 1;
            return Err(anyhow!("6 位动态 2FA 验证码不正确或已过期"));
        }

        self.failed_attempts.write().remove(&ip);
        let ip_s = ip.to_string();
        self.stranger_ips_seen.write().remove(&ip_s);

        let record = self.upsert_device_record(&ip_s, user_agent, "密码+2FA登录")?;
        Ok(record)
    }

    pub fn upsert_device_record(
        &self,
        ip_s: &str,
        user_agent: &str,
        method: &str,
    ) -> Result<TrustedDeviceIp> {
        let now = now_unix();
        let is_local = ip_s == "127.0.0.1" || ip_s == "::1";
        let tag = infer_platform_tag(user_agent, is_local);

        let out = {
            let mut cfg = self.config.write();
            if let Some(existing) = cfg.trusted_devices.iter_mut().find(|d| d.ip == ip_s) {
                existing.last_seen_unix = now;
                existing.connect_count += 1;
                if !user_agent.is_empty() && existing.platform_tag == "Web Client" {
                    existing.platform_tag = tag;
                }
                existing.clone()
            } else {
                let dev = TrustedDeviceIp {
                    ip: ip_s.to_string(),
                    platform_tag: tag,
                    auth_method: method.to_string(),
                    first_seen_unix: now,
                    last_seen_unix: now,
                    connect_count: 1,
                };
                cfg.trusted_devices.push(dev.clone());
                dev
            }
        };
        self.persist()?;
        Ok(out)
    }

    pub fn mark_stream_active(self: &Arc<Self>, peer_ip: IpAddr, ua: &str) -> OnlineStreamGuard {
        let ip_s = canonical_ip(peer_ip).to_string();
        let _ = self.upsert_device_record(&ip_s, ua, "本机回环");
        *self
            .online_stream_ips
            .write()
            .entry(ip_s.clone())
            .or_insert(0) += 1;
        OnlineStreamGuard {
            guard: self.clone(),
            ip: ip_s,
        }
    }

    pub fn online_ips_set(&self) -> HashSet<String> {
        self.online_stream_ips.read().keys().cloned().collect()
    }

    pub fn pending_stranger_ips(&self) -> Vec<(String, u64)> {
        let mut v: Vec<(String, u64)> = self
            .stranger_ips_seen
            .read()
            .iter()
            .map(|(k, ts)| (k.clone(), *ts))
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v
    }

    pub fn manual_add_ip(&self, ip_or_cidr: &str) -> Result<()> {
        let _ = IpCidrRule::parse(ip_or_cidr)?;
        let trimmed = ip_or_cidr.trim();
        self.stranger_ips_seen.write().remove(trimmed);
        let _ = self.upsert_device_record(trimmed, "", "管理员手动加白")?;
        Ok(())
    }

    pub fn remove_trusted_ip(&self, ip_s: &str) -> Result<()> {
        let trimmed = ip_s.trim();
        if (trimmed == "127.0.0.1" || trimmed == "::1")
            && !self.config.read().require_auth_on_loopback
        {
            return Err(anyhow!("本机回环免认证开启时无需移除 127.0.0.1"));
        }
        self.config
            .write()
            .trusted_devices
            .retain(|d| d.ip != trimmed);
        self.persist()
    }

    pub fn update_password(&self, new_password: &str) -> Result<()> {
        let trimmed = new_password.trim();
        if trimmed.len() < 4 {
            return Err(anyhow!("密码长度至少需要 4 位"));
        }
        let salt = generate_random_hex_token(12);
        let hash = hash_password_hex(&salt, trimmed);
        {
            let mut cfg = self.config.write();
            cfg.password_salt = salt;
            cfg.password_hash = hash;
            cfg.is_default_password = trimmed == DEFAULT_INITIAL_PASSWORD;
        }
        self.persist()
    }

    pub fn update_flags(
        &self,
        totp_enabled: Option<bool>,
        require_auth_on_loopback: Option<bool>,
    ) -> Result<()> {
        {
            let mut cfg = self.config.write();
            if let Some(v) = totp_enabled {
                cfg.totp_enabled = v;
            }
            if let Some(v) = require_auth_on_loopback {
                cfg.require_auth_on_loopback = v;
            }
        }
        self.persist()
    }

    pub fn rotate_totp_secret(&self) -> Result<String> {
        let new_sec = generate_random_base32_secret();
        self.config.write().totp_secret_base32 = new_sec.clone();
        self.persist()?;
        Ok(new_sec)
    }

    pub fn otpauth_uri(&self) -> String {
        let cfg = self.config.read();
        format!(
            "otpauth://totp/OmniDesk:{}?secret={}&issuer=OmniDesk&algorithm=SHA1&digits=6&period=30",
            cfg.account_name, cfg.totp_secret_base32
        )
    }

    pub fn current_totp_code(&self) -> Option<String> {
        let sec = base32_decode(&self.config.read().totp_secret_base32).ok()?;
        Some(format!("{:06}", totp_at_unix(&sec, now_unix(), 30)))
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn os_random_bytes(out: &mut [u8]) {
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(out).is_ok() {
                return;
            }
        }
    }
    let mut state = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E3779B97F4A7C15)
        ^ (out.as_ptr() as usize as u64);
    for b in out.iter_mut() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *b = (state & 0xFF) as u8;
    }
}

pub fn generate_random_base32_secret() -> String {
    let mut raw = [0u8; 20];
    os_random_bytes(&mut raw);
    base32_encode(&raw)
}

pub fn generate_random_hex_token(n_bytes: usize) -> String {
    let mut raw = vec![0u8; n_bytes];
    os_random_bytes(&mut raw);
    let mut s = String::with_capacity(n_bytes * 2);
    for b in raw {
        use std::fmt::Write;
        let _ = write!(s, "{:02x}", b);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rfc6238_totp_official_test_vector() {
        let seed = b"12345678901234567890";
        let b32 = base32_encode(seed);
        assert_eq!(b32, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(totp_at_unix(seed, 59, 30), 287082);
        assert_eq!(totp_at_unix(seed, 1_111_111_109, 30), 81804);
        assert!(verify_totp_code(&b32, "081804", 1_111_111_109));
    }

    #[test]
    fn test_stranger_ip_login_auto_whitelists() {
        let tmp = std::env::temp_dir().join("omnidesk_test_sec_v2.json");
        let _ = std::fs::remove_file(&tmp);
        let guard = SecurityGuard::load_or_create(&tmp).unwrap();

        let stranger: IpAddr = "10.25.130.77".parse().unwrap();
        assert!(!guard.is_ip_trusted(stranger));

        let code = guard.current_totp_code().unwrap();
        guard
            .authenticate_and_whitelist_ip(
                stranger,
                DEFAULT_INITIAL_PASSWORD,
                &code,
                "Mozilla/5.0 (Linux; Android 15)",
            )
            .unwrap();

        // Once logged in with Password + 2FA, future checks pass immediately without re-entering!
        assert!(guard.is_ip_trusted(stranger));
        let mut saved = std::fs::read(&tmp).unwrap();
        saved.extend_from_slice(b"\n\n");
        std::fs::write(&tmp, &saved).unwrap();
        assert!(SecurityGuard::load_or_create(&tmp)
            .unwrap()
            .is_ip_trusted(stranger));
        assert_eq!(std::fs::read(&tmp).unwrap(), saved);
        std::fs::write(&tmp, b"{").unwrap();
        assert!(SecurityGuard::load_or_create(&tmp).is_err());
        assert_eq!(std::fs::read(&tmp).unwrap(), b"{");
        let _ = std::fs::remove_file(&tmp);
    }
}
