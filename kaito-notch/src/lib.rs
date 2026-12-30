/// The notch's Agents/Approvals tabs and the menu's Team, Skills and Sessions pages run on kaito-agents (v2). Automations and Scheduler
/// stay hidden (menu::Page::preview) until they are built.
pub const AGENTS_READY: bool = true;

pub mod calendar;
pub mod camera;
pub mod chat;
pub mod core_client;
pub mod dev;
pub mod github;
pub mod host;
pub mod ink;
pub mod limits;
pub mod lyrics;
pub mod menu;
pub mod notch;
pub mod paths;
pub mod sessions;
pub mod settings_local;
pub mod signals;
pub mod sound;
pub mod system;
pub mod ui;
pub mod update;
