//! Accessed behind one async mutex for polls, manual operations and file-drop copies.
//! The revision describes an observed OS value, never a queued write.
use serde::Deserialize;
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::time::timeout;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Revision {
    pub epoch: String,
    pub seq: u64,
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    Read,
    Write,
    Conflict,
    Disabled,
}

pub trait Backend {
    fn read(&self) -> impl std::future::Future<Output = Option<String>> + Send;
    fn write(&self, text: &str) -> impl std::future::Future<Output = bool> + Send;
}

pub struct System;

pub struct Clipboard<B = System> {
    backend: B,
    revision: Revision,
    last: Option<String>,
}

impl<B: Backend> Clipboard<B> {
    pub fn new(backend: B) -> Self {
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self {
            backend,
            revision: Revision {
                epoch: format!("{}-{}", std::process::id(), started.as_nanos()),
                seq: 0,
            },
            last: None,
        }
    }

    pub async fn observe(&mut self) -> Result<(&Revision, &str), Failure> {
        let text = self.backend.read().await.ok_or(Failure::Read)?;
        if self.last.as_ref() != Some(&text) {
            self.last = Some(text);
            self.revision.seq += 1;
        }
        Ok((&self.revision, self.last.as_deref().unwrap()))
    }

    pub async fn store(
        &mut self,
        text: &str,
        expected: Option<&Revision>,
        allowed: impl Fn() -> bool,
    ) -> Result<Revision, Failure> {
        if !allowed() {
            return Err(Failure::Disabled);
        }
        if let Some(expected) = expected {
            // A host application may have copied something since the browser's last GET.
            if self.observe().await?.0 != expected {
                return Err(Failure::Conflict);
            }
            if !allowed() {
                return Err(Failure::Disabled);
            }
        }
        if !self.backend.write(text).await {
            return Err(Failure::Write);
        }
        if !allowed() {
            return Err(Failure::Disabled);
        }
        let (revision, actual) = self.observe().await?;
        if actual != text {
            return Err(Failure::Write);
        }
        Ok(revision.clone())
    }
}

// No shell interpolation or lossy decoding. Bound the whole operation (including
// a blocked stdin) and don't try another writer after an ambiguous timeout.
async fn run(program: &str, args: &[&str], input: Option<&str>) -> std::io::Result<Vec<u8>> {
    let mut child = Command::new(program)
        .args(args)
        .kill_on_drop(true)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(if input.is_some() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(text) = input {
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(text.as_bytes()).await?;
        stdin.shutdown().await?;
    }
    let output = child.wait_with_output().await?;
    if !output.status.success() {
        return Err(std::io::Error::other("clipboard helper failed"));
    }
    Ok(output.stdout)
}

async fn helper(input: Option<&str>) -> Option<Vec<u8>> {
    let candidates: &[(&str, &[&str])] = match (std::env::consts::OS, input.is_some()) {
        ("macos", false) => &[("pbpaste", &[])],
        ("macos", true) => &[("pbcopy", &[])],
        // Avoid the console code page and the trailing newline of PowerShell's pipeline.
        ("windows", false) => &[("powershell", &["-NoProfile", "-STA", "-Command",
            "$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.Windows.Forms; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); [Console]::Write([Windows.Forms.Clipboard]::GetText())"])],
        ("windows", true) => &[("powershell", &["-NoProfile", "-STA", "-Command",
            "$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.Windows.Forms; [Console]::InputEncoding=[Text.UTF8Encoding]::new($false); $s=[Console]::In.ReadToEnd(); if ($s.Length) { [Windows.Forms.Clipboard]::SetText($s) } else { [Windows.Forms.Clipboard]::Clear() }"])],
        (_, false) => &[
            ("xsel", &["-ob"]),
            ("xclip", &["-selection", "clipboard", "-o", "-t", "UTF8_STRING"]),
            ("wl-paste", &["-n", "--type", "text"]),
        ],
        (_, true) => &[
            ("xsel", &["-ib"]),
            ("xclip", &["-selection", "clipboard", "-i", "-t", "UTF8_STRING"]),
            ("wl-copy", &["--type", "text/plain;charset=utf-8"]),
        ],
    };
    for (bin, args) in candidates {
        if let Ok(bytes) = timeout(Duration::from_secs(2), run(bin, args, input))
            .await
            .ok()?
        {
            return Some(bytes);
        }
    }
    None
}

impl Backend for System {
    async fn read(&self) -> Option<String> {
        String::from_utf8(helper(None).await?).ok()
    }

    async fn write(&self, text: &str) -> bool {
        helper(Some(text)).await.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Fake {
        text: Mutex<String>,
        unreadable: bool,
        reject: bool,
        ignore: bool,
    }

    impl Backend for Fake {
        async fn read(&self) -> Option<String> {
            (!self.unreadable).then(|| self.text.lock().unwrap().clone())
        }

        async fn write(&self, text: &str) -> bool {
            if !self.reject && !self.ignore {
                *self.text.lock().unwrap() = text.to_owned();
            }
            !self.reject
        }
    }

    #[tokio::test]
    async fn failed_helpers_never_publish_the_request_or_return_cached_success() {
        let mut clip = Clipboard::new(Fake::default());
        let first = clip.observe().await.unwrap().0.clone();
        for rejected in [true, false] {
            clip.backend.reject = rejected;
            clip.backend.ignore = !rejected;
            assert_eq!(
                clip.store("unsaved", Some(&first), || true).await,
                Err(Failure::Write)
            );
            assert_eq!(clip.observe().await, Ok((&first, "")));
        }
        clip.backend.unreadable = true;
        assert_eq!(clip.observe().await, Err(Failure::Read));
        assert_eq!(clip.store("test", None, || true).await, Err(Failure::Read));
    }

    #[tokio::test]
    async fn external_copy_restart_and_revocation_fence_queued_writes() {
        let mut clip = Clipboard::new(Fake::default());
        let first = clip.observe().await.unwrap().0.clone();
        *clip.backend.text.lock().unwrap() = "host copy".into();
        assert_eq!(
            clip.store("stale", Some(&first), || true).await,
            Err(Failure::Conflict)
        );
        let fresh = clip.observe().await.unwrap().0.clone();
        let mut old = fresh.clone();
        old.epoch.push_str("-old");
        assert_eq!(
            clip.store("old", Some(&old), || true).await,
            Err(Failure::Conflict)
        );
        let permit = std::cell::Cell::new(true);
        assert_eq!(
            clip.store("late", Some(&fresh), || permit.replace(false))
                .await,
            Err(Failure::Disabled)
        );
        assert_eq!(clip.observe().await, Ok((&fresh, "host copy")));
    }

    #[tokio::test]
    async fn verified_unicode_clear_and_competing_writers() {
        let mut clip = Clipboard::new(Fake::default());
        let initial = clip.observe().await.unwrap().0.clone();
        let text = "剪贴板 e\u{301} 🧑‍💻\t\r\n\n";
        let rev = clip.store(text, Some(&initial), || true).await.unwrap();
        assert!(rev.seq > initial.seq);
        assert_eq!(
            clip.store("other", Some(&initial), || true).await,
            Err(Failure::Conflict)
        );
        assert_eq!(clip.observe().await, Ok((&rev, text)));
        let cleared = clip.store("", Some(&rev), || true).await.unwrap();
        assert!(cleared.seq > rev.seq);
        assert_eq!(clip.observe().await, Ok((&cleared, "")));
    }
}
