//! Opt-in, one trusted local directory per display. Never use a global temp fallback.
use super::{level, Snapshot};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::PathBuf,
};

pub(super) struct Journal {
    pub(super) lock: File,
    dir: PathBuf,
    session: [String; 3],
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

// Accept only a complete, checksummed EDID (including extension blocks).
pub(super) fn edid(text: &str, name: &str) -> Option<String> {
    let mut lines = text.lines().skip_while(|l| {
        l.starts_with(char::is_whitespace) || l.split_whitespace().next() != Some(name)
    });
    lines.next()?;
    let mut hex = String::new();
    let mut reading = false;
    for line in lines.take_while(|l| l.starts_with(char::is_whitespace)) {
        let field = line.trim();
        if field == "EDID:" {
            if reading || !hex.is_empty() {
                return None;
            }
            reading = true;
        } else if reading && field.len() == 32 && field.bytes().all(|b| b.is_ascii_hexdigit()) {
            hex.push_str(field);
        } else {
            reading = false;
        }
    }
    let hex = hex.to_ascii_lowercase();
    valid_edid(&hex).then_some(hex)
}

fn valid_edid(hex: &str) -> bool {
    if !hex.starts_with("00ffffffffffff00") || !hex.is_ascii() || hex.len() > 65536 {
        return false;
    }
    let Ok(bytes) = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2).unwrap_or(""), 16))
        .collect::<Result<Vec<_>, _>>()
    else {
        return false;
    };
    bytes.len() >= 128
        && bytes.len() == 128 * (1 + bytes[126] as usize)
        && bytes
            .chunks(128)
            .all(|chunk| chunk.iter().copied().fold(0u8, u8::wrapping_add) == 0)
}

impl Journal {
    // A previous process may have died while its last writer was still alive.
    // Wait only for lock contention, never for malformed state or a bad path.
    pub(super) async fn after_writer(
        mut open: impl FnMut() -> io::Result<Self>,
    ) -> io::Result<Self> {
        for _ in 0..40 {
            match open() {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                result => return result,
            }
        }
        open()
    }

    #[cfg(target_os = "linux")]
    pub(super) fn configured(dir: PathBuf) -> io::Result<Self> {
        let var = |k| std::env::var(k).map_err(|_| invalid());
        Self::open(
            dir,
            [
                fs::read_to_string("/proc/sys/kernel/random/boot_id")?,
                var("XDG_SESSION_ID")?,
                var("DISPLAY")?,
            ],
        )
    }

    #[cfg(target_os = "linux")]
    pub(super) fn open(dir: PathBuf, session: [String; 3]) -> io::Result<Self> {
        use std::os::unix::fs::MetadataExt;
        if !dir.is_absolute()
            || dir.canonicalize()? != dir
            || session.iter().any(|v| v.trim().is_empty())
        {
            return Err(invalid());
        }
        let lock = File::open(&dir)?;
        let meta = lock.metadata()?;
        if !meta.is_dir()
            || meta.mode() & 0o077 != 0
            || meta.uid() != fs::metadata("/proc/self")?.uid()
        {
            return Err(invalid());
        }
        lock.try_lock()?;
        // Resolve files relative to the locked inode even if its pathname moves.
        use std::os::fd::AsRawFd;
        let dir = PathBuf::from(format!("/proc/self/fd/{}", lock.as_raw_fd()));
        Ok(Self { lock, dir, session })
    }

    fn encode(&self, outputs: &Snapshot) -> io::Result<Vec<u8>> {
        if outputs.is_empty()
            || outputs.iter().any(|(n, v)| {
                n.is_empty()
                    || n.starts_with('-')
                    || n.chars().any(char::is_whitespace)
                    || level(&v.brightness).as_ref() != Some(&v.brightness)
                    || !v.edid.as_deref().is_some_and(valid_edid)
            })
        {
            return Err(invalid());
        }
        // Canonical representation plus an accidental-corruption check, not authentication.
        let payload = serde_json::to_vec(&(1, &self.session, outputs))?;
        let sum = payload.iter().fold(0xcbf29ce484222325u64, |a, b| {
            (a ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        });
        let record = serde_json::to_vec(&(sum, 1, &self.session, outputs))?;
        if record.len() > 1_048_576 {
            return Err(invalid());
        }
        Ok(record)
    }

    pub(super) fn load(&self) -> io::Result<Snapshot> {
        let path = self.dir.join("curtain.json");
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Snapshot::new()),
            Ok(m) if m.is_file() && m.len() <= 1_048_576 => (),
            _ => return Err(invalid()),
        }
        let data = fs::read(path)?;
        let (_, _, _, outputs): (u64, u8, [String; 3], Snapshot) = serde_json::from_slice(&data)?;
        if self.encode(&outputs)? != data {
            return Err(invalid());
        }
        Ok(outputs)
    }

    pub(super) fn save(&self, outputs: &Snapshot) -> io::Result<()> {
        let data = self.encode(outputs)?;
        let tmp = self.dir.join("curtain.json.new");
        // Only the lock holder may remove an unpublished record left by a crash.
        match fs::remove_file(&tmp) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => (),
        }
        let mut f = File::create_new(&tmp)?;
        f.write_all(&data)?;
        f.sync_all()?;
        fs::rename(tmp, self.dir.join("curtain.json"))?;
        self.lock.sync_all()
    }

    pub(super) fn clear(&self) -> io::Result<()> {
        match fs::remove_file(self.dir.join("curtain.json")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => (),
        }
        self.lock.sync_all()
    }
}
