#![recursion_limit = "512"]
//! swb-core: high-performance Shadowverse: Worlds Beyond match engine (derived from SWB-RL, MIT).
pub mod strenum;
pub mod refs;
pub mod mt;
pub mod kw;
pub mod types;
pub mod bundle;
pub mod val;
pub mod state;
pub mod eval;
pub mod targeting;
pub mod engine;
pub mod fingerprint;
pub mod env;
pub mod obs;
pub mod batch;
pub mod search;

#[cfg(feature = "python")]
mod py;
