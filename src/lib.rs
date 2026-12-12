// SPDX-License-Identifier: GPL-3.0-only
pub mod engine;
pub mod model;
mod sieve;

pub use engine::decide_json;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(target_arch = "wasm32")]
mod wasm {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(js_name = decideJson)]
    pub fn decide_json(observation: &str) -> Result<String, JsError> {
        crate::decide_json(observation).map_err(|error| JsError::new(&error))
    }

    #[wasm_bindgen(js_name = engineVersion)]
    pub fn engine_version() -> String {
        crate::VERSION.to_owned()
    }
}
