use super::*;
use omnidesk_core::{InputFilterPlugin, MonitorInfo};
use omnidesk_wasm::WasmKeyRemapPlugin;
use parking_lot::Mutex;
use std::sync::Arc;

const REMAP: &str = "wasm.cross_os_keymapper";
const META: (&str, u32) = ("Meta", 91);
const CTRL: (&str, u32) = ("Control", 17);

#[derive(Default)]
struct FakeInput {
    events: Mutex<Vec<InputEvent>>,
    fail_next: Mutex<bool>,
}

impl InputInjectorBackend for FakeInput {
    fn id(&self) -> &str {
        "mock"
    }
    fn inject(&self, event: &InputEvent, _: &[MonitorInfo]) -> anyhow::Result<()> {
        anyhow::ensure!(!std::mem::take(&mut *self.fail_next.lock()), "mock failure");
        self.events.lock().push(event.clone());
        Ok(())
    }
}

fn kernel(enabled: bool) -> Arc<OmniKernel> {
    let kernel = OmniKernel::new(1);
    kernel.register_input_filter(WasmKeyRemapPlugin::new().unwrap(), enabled);
    kernel
}

fn key((name, code): (&str, u32), pressed: bool) -> InputEvent {
    InputEvent::Key {
        key: name.to_owned(),
        code,
        pressed,
    }
}

fn expect_pair(input: &FakeInput, host: (&str, u32)) {
    let events = input.events.lock();
    assert_eq!(events.len(), 2);
    for (e, down) in events.iter().zip([true, false]) {
        let InputEvent::Key { key, code, pressed } = e else {
            panic!("expected key")
        };
        assert_eq!((key.as_str(), *code, *pressed), (host.0, host.1, down));
    }
}

#[test]
fn normal_up_and_disconnect_release_the_injected_key_even_after_toggle() {
    for enabled in [false, true] {
        for disconnect in [false, true] {
            for toggle in [false, true] {
                let k = kernel(enabled);
                let input = FakeInput::default();
                let mut stream = StreamKeys::new(&k, &input);
                stream.dispatch(key(META, true));
                if toggle {
                    assert!(k.set_plugin_enabled(REMAP, !enabled));
                    stream.dispatch(key(META, true)); // repeat after switching must not add a second key
                }
                if !disconnect {
                    stream.dispatch(key(META, false));
                    stream.dispatch(key(META, false));
                    assert_eq!(input.events.lock().len(), 2);
                }
                drop(stream);
                expect_pair(&input, if enabled { CTRL } else { META });
            }
        }
    }
}

#[test]
fn simultaneous_ctrl_and_remapped_meta_release_only_once() {
    let k = kernel(true);
    for first in [Some(CTRL), Some(META), None] {
        let input = FakeInput::default();
        let mut stream = StreamKeys::new(&k, &input);
        stream.dispatch(key(CTRL, true));
        stream.dispatch(key(META, true));
        if let Some(first) = first {
            stream.dispatch(key(first, false));
        }
        assert_eq!(input.events.lock().len(), 1);
        drop(stream);
        expect_pair(&input, CTRL);
    }
}

#[test]
fn failed_down_does_not_create_a_release_and_failed_up_is_retried() {
    let k = kernel(true);
    let input = FakeInput::default();
    let mut stream = StreamKeys::new(&k, &input);
    *input.fail_next.lock() = true;
    stream.dispatch(key(META, true));
    stream.dispatch(key(META, false));
    assert!(input.events.lock().is_empty());
    stream.dispatch(key(META, true));
    *input.fail_next.lock() = true;
    stream.dispatch(key(META, false));
    drop(stream);
    expect_pair(&input, CTRL);
}

#[test]
fn no_phantom_releases_for_filtered_down_or_unrelated_stream() {
    struct Reject;
    impl InputFilterPlugin for Reject {
        fn id(&self) -> &str {
            "reject"
        }
        fn name(&self) -> &str {
            "reject"
        }
        fn description(&self) -> &str {
            "mock"
        }
        fn filter_input(&self, _: &mut InputEvent, _: &serde_json::Value) -> anyhow::Result<bool> {
            Ok(false)
        }
    }
    let k = kernel(true);
    let input = FakeInput::default();
    let mut owner = StreamKeys::new(&k, &input);
    owner.dispatch(key(META, true));
    k.register_input_filter(Arc::new(Reject), true);
    let mut other = StreamKeys::new(&k, &input);
    other.dispatch(key(META, true));
    other.dispatch(InputEvent::Text {
        text: "拒绝".into(),
    });
    assert!(k.set_plugin_enabled("reject", false));
    other.dispatch(key(META, false));
    drop(other);
    assert_eq!(input.events.lock().len(), 1);
    drop(owner);
    expect_pair(&input, CTRL);
}

#[test]
fn unicode_text_repeats_and_literal_hash_survive_the_wire_format() {
    let k = kernel(true);
    let input = FakeInput::default();
    let mut stream = StreamKeys::new(&k, &input);
    stream.dispatch(serde_json::from_str(r#"{"type":"text","text":"é中Ω🙂e\u0301👩‍💻"}"#).unwrap());
    let hash = ("#", 51);
    for _ in 0..2 {
        stream.dispatch(key(hash, true));
    }
    drop(stream);
    let events = input.events.lock();
    assert_eq!(events.len(), 4);
    assert!(matches!(&events[0],InputEvent::Text{text} if text=="é中Ω🙂e\u{301}👩‍💻"));
    for (e, down) in events[1..].iter().zip([true, true, false]) {
        assert!(matches!(e,InputEvent::Key{key,code:51,pressed} if key=="#" && *pressed==down));
    }
}
