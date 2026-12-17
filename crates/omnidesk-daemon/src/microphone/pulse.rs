//! Native PulseAudio module-pipe-source. The module creates a FIFO, not a recording.
//! Address only this desktop user's local server; never select or play to a sink.
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

const NAME: &str = "omnidesk_microphone";
const MODULE: &str = "module-pipe-source";

pub(super) struct Source {
    pub writer: File,
    module: Module,
}

struct Module {
    server: String,
    dir: PathBuf,
    file_arg: String,
}

trait PulseControl {
    async fn pactl(&self, args: &[&str]) -> io::Result<String>;
}

impl PulseControl for Module {
    async fn pactl(&self, args: &[&str]) -> io::Result<String> {
        let out = timeout(
            Duration::from_secs(2),
            Command::new("/usr/bin/pactl")
                .arg("--server")
                .arg(&self.server)
                .args(args)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| io::ErrorKind::TimedOut)??;
        if !out.status.success() {
            return Err(io::Error::other("PulseAudio request failed"));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }
}

async fn install(
    ctl: &impl PulseControl,
    file: &str,
    allowed: &impl Fn() -> bool,
) -> io::Result<()> {
    let previous = ctl.pactl(&["get-default-source"]).await?;
    if !allowed() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    ctl.pactl(&[
        "load-module",
        MODULE,
        file,
        "source_name=omnidesk_microphone",
        "source_properties=device.description=OmniDesk_Microphone",
        "format=s16le",
        "rate=24000",
        "channels=1",
        "channel_map=mono",
    ])
    .await?;
    // Some server policies switch automatically. Never feed a new system default.
    let current = ctl.pactl(&["get-default-source"]).await?;
    if current != previous || current.starts_with(NAME) {
        return Err(io::Error::other("PulseAudio switched default input"));
    }
    Ok(())
}

async fn uninstall(ctl: &impl PulseControl, file: &str) -> io::Result<()> {
    // Module IDs may be reused after a server restart. Verify our unique path even
    // when the original load command timed out before returning an ID.
    let list = ctl.pactl(&["list", "short", "modules"]).await?;
    if let Some(id) = module_id(&list, file) {
        ctl.pactl(&["unload-module", &id.to_string()]).await?;
    }
    Ok(())
}

impl Module {
    async fn load(&self, allowed: &impl Fn() -> bool) -> io::Result<File> {
        install(self, &self.file_arg, allowed).await?;
        let writer = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
            .open(self.dir.join("pcm"))?;
        if !writer.metadata()?.file_type().is_fifo() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(writer)
    }

    async fn cleanup(&self) {
        let result = uninstall(self, &self.file_arg).await;
        let _ = fs::remove_file(self.dir.join("pcm"));
        let _ = fs::remove_dir(&self.dir);
        if result.is_err() {
            tracing::warn!("OmniDesk virtual microphone cleanup could not be confirmed");
        }
    }
}

fn module_id(list: &str, file_arg: &str) -> Option<u32> {
    list.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let id = fields.next()?.parse().ok()?;
        (fields.next()? == MODULE && fields.any(|v| v == file_arg)).then_some(id)
    })
}

impl Source {
    pub async fn open(allowed: &impl Fn() -> bool) -> io::Result<Self> {
        let root = std::env::var("XDG_RUNTIME_DIR").map_err(|_| io::ErrorKind::NotFound)?;
        if !root.starts_with('/')
            || !root
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_-.".contains(&b))
            || fs::metadata(&root)?.mode() & 0o077 != 0
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let id = super::nonce().ok_or(io::ErrorKind::Other)?;
        let dir = PathBuf::from(&root).join(format!("omnidesk-mic-{id}"));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let module = Module {
            server: format!("unix:{root}/pulse/native"),
            file_arg: format!("file={}/pcm", dir.display()),
            dir,
        };
        match module.load(allowed).await {
            Ok(writer) => Ok(Self { writer, module }),
            Err(e) => {
                module.cleanup().await;
                Err(e)
            }
        }
    }

    pub async fn close(self) {
        drop(self.writer);
        self.module.cleanup().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct MockPulse {
        commands: RefCell<Vec<String>>,
        change_default: bool,
    }
    impl PulseControl for MockPulse {
        async fn pactl(&self, args: &[&str]) -> io::Result<String> {
            let mut history = self.commands.borrow_mut();
            history.push(args.join(" "));
            Ok(match args {
                ["get-default-source"] if history.len() > 1 && self.change_default => {
                    NAME.to_owned()
                }
                ["get-default-source"] => "existing-input".into(),
                ["load-module", MODULE, "file=/mock/pcm", ..] => "42".into(),
                ["list", "short", "modules"] => {
                    "41\tmodule-pipe-source\tfile=/other\n42\tmodule-pipe-source\tfile=/mock/pcm"
                        .into()
                }
                ["unload-module", "42"] => String::new(),
                _ => panic!("unexpected control command"),
            })
        }
    }

    #[tokio::test]
    async fn load_and_remove_only_the_session_source_including_policy_failure() {
        for change_default in [false, true] {
            let ctl = MockPulse {
                change_default,
                ..Default::default()
            };
            assert_eq!(
                install(&ctl, "file=/mock/pcm", &|| true).await.is_err(),
                change_default
            );
            uninstall(&ctl, "file=/mock/pcm").await.unwrap();
            let history = ctl.commands.borrow();
            assert!(history[1].contains("format=s16le rate=24000 channels=1"));
            assert_eq!(history.last().unwrap(), "unload-module 42");
        }
    }

    #[tokio::test]
    async fn cancellation_before_load_does_not_create_a_device() {
        let ctl = MockPulse::default();
        assert!(install(&ctl, "file=/mock/pcm", &|| false).await.is_err());
        assert_eq!(*ctl.commands.borrow(), ["get-default-source"]);
    }

    #[test]
    fn unload_only_our_fifo() {
        let list = "1\tmodule-pipe-source\tfile=/mock/pcm-other\n2\tmodule-pipe-sink\tfile=/mock/pcm\n3\tmodule-pipe-source\tformat=s16le file=/mock/pcm rate=24000";
        assert_eq!(module_id(list, "file=/mock/pcm"), Some(3));
        assert_eq!(module_id(list, "file=/mock"), None);
    }
}
