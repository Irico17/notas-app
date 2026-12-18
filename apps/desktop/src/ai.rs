//! Runs `notas_ai` calls on background threads and reports on the bus.

use notas_ai::{Action, Provider};
use notas_core::{AiProvider, AiSettings};

use crate::bus::{self, AppEvent};

/// Maps the stored settings to a provider.
pub fn provider(s: &AiSettings) -> Provider {
    match s.provider {
        AiProvider::Off => Provider::Off,
        AiProvider::ClaudeCode => Provider::ClaudeCode,
        AiProvider::Api => Provider::Api {
            model: if s.model.trim().is_empty() {
                notas_ai::DEFAULT_MODEL.to_string()
            } else {
                s.model.clone()
            },
        },
    }
}

pub fn run(id: u64, provider: Provider, action: Action, text: String, lang: &'static str) {
    let _ = std::thread::Builder::new()
        .name("notas-ai".into())
        .spawn(move || {
            let res = notas_ai::run(&provider, &action, &text, lang).map_err(|e| e.to_string());
            if let Err(e) = &res {
                log::warn!("ai action failed: {e}");
            }
            bus::send(AppEvent::AiDone(id, res));
        });
}

pub fn test(provider: Provider) {
    let _ = std::thread::Builder::new()
        .name("notas-ai-test".into())
        .spawn(move || {
            bus::send(AppEvent::AiTestDone(
                notas_ai::test(&provider).map_err(|e| e.to_string()),
            ));
        });
}
