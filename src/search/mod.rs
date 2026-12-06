//! SWB-Brain search teacher (owned by the main SWB-Brain session).
//!
//! Turn-macro planning, lethal solving, information-set determinization and
//! PIMC over determinized worlds, plus a batched leaf-evaluation interface for
//! GPU value/policy networks. Search-internal; never on the differential path.

pub mod arena;
pub mod datagen;
pub mod determinize;
pub mod eval;
pub mod hash;
pub mod live;
pub mod plan;
pub mod rng;
pub mod scenario;
pub mod teacher;

#[cfg(feature = "python")]
pub mod py;
#[cfg(feature = "python")]
pub mod serve;
