use omnidesk_core::{InputEvent, InputInjectorBackend, OmniKernel};
use std::collections::{HashMap, HashSet};

type Key = (String, u32);

/// The wire identity is stable from down through up. The actual host key can differ
/// (e.g. Cmd -> Ctrl), and the mapping can change before the release arrives.
pub(super) struct StreamKeys<'a> {
    kernel: &'a OmniKernel,
    input: &'a dyn InputInjectorBackend,
    held: HashMap<Key, Key>,
}

impl<'a> StreamKeys<'a> {
    pub(super) fn new(kernel: &'a OmniKernel, input: &'a dyn InputInjectorBackend) -> Self {
        Self {
            kernel,
            input,
            held: HashMap::new(),
        }
    }

    pub(super) fn dispatch(&mut self, mut event: InputEvent) {
        let wire = match &event {
            InputEvent::Key { key, code, pressed } => {
                let wire = (key.clone(), *code);
                if !pressed {
                    // A release can only undo an accepted press. Never remap it again.
                    if let Some(host) = self.held.remove(&wire) {
                        if !self.held.values().any(|k| k == &host) && !self.release(&host) {
                            self.held.insert(wire, host); // retry at teardown
                        }
                    }
                    return;
                }
                Some(wire)
            }
            _ => None,
        };
        if !self.kernel.run_input_filters(&mut event) {
            return;
        }
        if let InputEvent::Key {
            key,
            code,
            pressed: true,
        } = &event
        {
            let Some(wire) = wire else { return };
            let host = (key.clone(), *code);
            // Repeats must not press a second key after a live mapping change.
            if let Some(previous) = self.held.get(&wire) {
                if previous == &host {
                    let _ = self.input.inject(&event, &self.kernel.monitors());
                }
            } else if self.held.values().any(|k| k == &host)
                || self.input.inject(&event, &self.kernel.monitors()).is_ok()
            {
                // Two distinct keys can own the same Ctrl. Only the last up releases it.
                self.held.insert(wire, host);
            }
        } else {
            let _ = self.input.inject(&event, &self.kernel.monitors());
        }
    }

    fn release(&self, (key, code): &Key) -> bool {
        let up = InputEvent::Key {
            key: key.clone(),
            code: *code,
            pressed: false,
        };
        self.input.inject(&up, &self.kernel.monitors()).is_ok()
    }
}

impl Drop for StreamKeys<'_> {
    fn drop(&mut self) {
        // Also runs if the WebSocket task is cancelled.
        for host in self.held.values().collect::<HashSet<_>>() {
            self.release(host);
        }
    }
}

#[cfg(test)]
mod tests;
