//! config.yaml access for the game preferences.

use crate::app::settings::Config;
use ee_base::plat_core::config;

/// `UConfig::GetValue(UWideString)`'s buffer includes a trailing NUL.
const STRING_BUFFER: usize = 1024;

pub(crate) struct PlatConfig;

fn name(text: &str) -> &[u8] {
    assert!(!text.contains('\0'), "a block or key without NUL");
    text.as_bytes()
}

impl Config for PlatConfig {
    fn get_int(&mut self, block: &str, key: &str) -> Option<i32> {
        config::get_int(name(block), name(key))
    }

    fn get_string(&mut self, block: &str, key: &str) -> Option<Vec<u8>> {
        let mut value = config::get_string(name(block), name(key), STRING_BUFFER)?;
        if let Some(end) = value.iter().position(|&b| b == 0) {
            value.truncate(end);
        }
        Some(value)
    }

    fn set_int(&mut self, block: &str, key: &str, value: i32) -> bool {
        config::set_int(name(block), name(key), value)
    }

    fn set_bool(&mut self, block: &str, key: &str, value: bool) -> bool {
        config::set_bool(name(block), name(key), value)
    }

    fn set_string(&mut self, block: &str, key: &str, value: &[u8]) -> bool {
        config::set_string(name(block), name(key), value)
    }
}
