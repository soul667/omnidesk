use super::*;
use journal::Journal;
use std::{fs, os::unix::process::ExitStatusExt, path::Path};

fn private_dir() -> PathBuf {
    let out = std::process::Command::new("mktemp")
        .arg("-d")
        .arg(
            std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .join("journal-XXXXXXXX"),
        )
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().into()
}

fn open(dir: &Path) -> std::io::Result<Journal> {
    Journal::open(
        dir.into(),
        [
            "synthetic-boot".into(),
            "synthetic-session".into(),
            ":mock".into(),
        ],
    )
}

fn restart(path: &Path, case: &str) -> Curtain {
    let mut c = mock(case);
    c.executable = Some(path.into());
    c
}

// Only this test process is killed. It always creates its own compiled synthetic helper.
#[tokio::test]
async fn forced_termination() {
    if let Ok(mode) = std::env::var("CURTAIN_TEST_CHILD") {
        let c = mock("victim");
        let path = c.executable.as_ref().unwrap();
        let dir = private_dir();
        fs::write(
            path.with_extension("directory"),
            dir.as_os_str().as_encoded_bytes(),
        )
        .unwrap();
        fs::write(path.with_extension("value"), "0.123456 0.87").unwrap();
        assert_eq!(c.recover(open(&dir)).await["ok"], true);
        if mode == "partial" {
            fs::write(path.with_extension("fault"), "gate").unwrap();
        }
        assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
        if mode == "restoring" {
            fs::write(path.with_extension("fault"), "gate").unwrap();
            c.sync(Some(false), viewers).await;
        }
        fs::write(path.with_extension("ready"), "1").unwrap();
        tokio::time::sleep(Duration::from_secs(15)).await;
        panic!("child was not terminated");
    }
    for mode in ["complete", "partial", "restoring"] {
        let exe = std::env::current_exe().unwrap();
        let mut child = std::process::Command::new(&exe)
            .args([
                "--exact",
                "practical_plugins::curtain::tests::recovery::forced_termination",
            ])
            .env("CURTAIN_TEST_CHILD", mode)
            .spawn()
            .unwrap();
        let path = exe
            .parent()
            .unwrap()
            .join(format!("mock-randr-{}/victim", child.id()));
        let marker = path.with_extension(if mode != "complete" {
            "waiting"
        } else {
            "ready"
        });
        timeout(Duration::from_secs(10), async {
            while !marker.exists() {
                assert!(child.try_wait().unwrap().is_none());
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let dir = PathBuf::from(fs::read_to_string(path.with_extension("directory")).unwrap());
        assert!(dir.join("curtain.json").is_file());
        assert!(open(&dir).is_err());
        child.kill().unwrap();
        assert_eq!(child.wait().unwrap().signal(), Some(9));
        if mode != "complete" {
            assert_eq!(
                fs::read_to_string(path.with_extension("value")).unwrap(),
                if mode == "partial" {
                    "0.0 0.87"
                } else {
                    "0.123456 0.0"
                }
            );
            // The orphaned synthetic writer must exclude the new owner, too.
            assert_eq!(
                open(&dir).err().unwrap().kind(),
                std::io::ErrorKind::WouldBlock
            );
        }
        let (journal, _) = tokio::join!(biased;
            Journal::after_writer(|| open(&dir)),
            async {
                if mode != "complete" {
                    tokio::time::sleep(Duration::from_millis(75)).await;
                    fs::write(path.with_extension("fault"), "").unwrap();
                }
            }
        );
        let c = restart(&path, &format!("killed_{mode}"));
        assert_eq!(c.recover(journal).await["restored"], true);
        assert_eq!(
            fs::read_to_string(path.with_extension("value")).unwrap(),
            "0.123456 0.87"
        );
        assert!(!dir.join("curtain.json").exists());
        let log = fs::read_to_string(path.with_extension("writes")).unwrap();
        assert_eq!(
            log.lines().count(),
            2,
            "already restored outputs were rewritten"
        );
        println!("SIGKILL {mode}: restored 0.123456 0.87; journal cleared");
    }
}

#[tokio::test]
async fn preflight_and_publication_failures_do_not_dim() {
    let dir = private_dir();
    let c = mock("publication");
    let path = c.executable.as_ref().unwrap();
    assert_eq!(c.recover(open(&dir)).await["ok"], true);
    for fault in ["bad_edid", "no_edid", ""] {
        fs::write(path.with_extension("fault"), fault).unwrap();
        if fault.is_empty() {
            fs::create_dir(dir.join("curtain.json.new")).unwrap();
        }
        let r = c.sync(Some(true), viewers).await;
        assert_eq!(r["error"], "journal_unavailable");
        assert_eq!(r["restore_needed"], false);
        assert!(!path.with_extension("writes").exists());
        assert!(!dir.join("curtain.json").exists());
    }
}

#[tokio::test]
async fn stale_hardware_and_manual_changes_block_all_writes() {
    let dir = private_dir();
    let c = mock("identity");
    let path = c.executable.clone().unwrap();
    let fault = path.with_extension("fault");
    let value = path.with_extension("value");
    fs::write(&value, "0.37 0.82").unwrap();
    c.recover(open(&dir)).await;
    assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
    drop(c);
    let saved = fs::read(dir.join("curtain.json")).unwrap();
    for f in [
        "missing",
        "remap",
        "disconnected",
        "clone",
        "replacement",
        "no_edid",
        "bad_edid",
        "query",
        "manual",
    ] {
        fs::write(&fault, f).unwrap();
        if f == "manual" {
            fs::write(&value, "0.0 0.66").unwrap();
        }
        let c = restart(&path, &format!("stale_{f}"));
        // Match daemon startup: a concurrent child can still hold the inherited lock.
        let r = c.recover(Journal::after_writer(|| open(&dir)).await).await;
        assert_eq!(r["error"], "restore_uncertain", "{f}: {r}");
        assert_eq!(r["restore_needed"], true);
        assert_eq!(
            c.sync(Some(true), viewers).await["error"],
            "restore_pending"
        );
        assert_eq!(fs::read(dir.join("curtain.json")).unwrap(), saved);
        assert_eq!(
            fs::read_to_string(path.with_extension("writes"))
                .unwrap()
                .lines()
                .count(),
            1
        );
    }
    fs::write(fault, "").unwrap();
    fs::write(&value, "0.0 0.0").unwrap();
    let c = restart(&path, "returned");
    assert_eq!(c.recover(Journal::after_writer(|| open(&dir)).await).await["restored"], true);
    assert_eq!(fs::read_to_string(value).unwrap(), "0.37 0.82");
}

#[tokio::test]
async fn partial_restart_and_lost_confirmation() {
    let dir = private_dir();
    let c = mock("recover_partial");
    let path = c.executable.clone().unwrap();
    let fault = path.with_extension("fault");
    let value = path.with_extension("value");
    fs::write(&value, "0.61 0.49").unwrap();
    c.recover(open(&dir)).await;
    assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
    drop(c);
    fs::write(&fault, "partial_exit").unwrap();
    let c = restart(&path, "restart1");
    assert_eq!(c.recover(Journal::after_writer(|| open(&dir)).await).await["error"], "restore_failed");
    assert_eq!(fs::read_to_string(&value).unwrap(), "0.61 0.0");
    assert!(dir.join("curtain.json").exists());
    drop(c);
    fs::write(&fault, "lose_readback").unwrap();
    let c = restart(&path, "restart2");
    assert_eq!(c.recover(Journal::after_writer(|| open(&dir)).await).await["error"], "restore_incomplete");
    assert_eq!(fs::read_to_string(&value).unwrap(), "0.61 0.49");
    assert!(dir.join("curtain.json").exists());
    fs::write(fault, "").unwrap();
    assert_eq!(c.sync(Some(false), viewers).await["restored"], true);
    assert!(!dir.join("curtain.json").exists());
    let writes = fs::read_to_string(path.with_extension("writes")).unwrap();
    assert_eq!(writes.lines().count(), 3);
    assert_eq!(
        writes.lines().last(),
        Some("--output DP-2 --brightness 0.49")
    );
}

#[tokio::test]
async fn bad_session_or_corrupt_file_never_replays() {
    let dir = private_dir();
    let c = mock("session");
    let path = c.executable.clone().unwrap();
    c.recover(open(&dir)).await;
    assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
    drop(c);
    let file = dir.join("curtain.json");
    let bytes = fs::read_to_string(&file).unwrap();
    for (n, data) in [bytes.clone(), bytes.replace("1.0", "0.7"), "[".into()]
        .into_iter()
        .enumerate()
    {
        fs::write(&file, &data).unwrap();
        let c = restart(&path, &format!("invalid_{n}"));
        let journal = if n == 0 {
            Journal::open(
                dir.clone(),
                ["synthetic-boot".into(), "other".into(), ":mock".into()],
            )
        } else {
            open(&dir)
        };
        assert_eq!(c.recover(journal).await["error"], "journal_unavailable");
        for request in [Some(true), Some(false), None] {
            assert_eq!(c.sync(request, viewers).await["ok"], false);
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), data);
        assert_eq!(
            fs::read_to_string(path.with_extension("writes"))
                .unwrap()
                .lines()
                .count(),
            1
        );
    }
}
