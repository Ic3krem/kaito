/// Agents, Automations, Scheduler and the notch's Agents/Approvals tabs wait for the real AI layer (owner, 2026-12-11):
/// hidden until then; their sample UI stays in the code. AI connections (real limits) is not affected.
pub const AGENTS_READY: bool = false;

pub mod calendar;
pub mod core_client;
pub mod dev;
pub mod host;
pub mod ink;
pub mod limits;
pub mod lyrics;
pub mod menu;
pub mod notch;
pub mod settings_local;
pub mod signals;
pub mod system;
pub mod ui;
