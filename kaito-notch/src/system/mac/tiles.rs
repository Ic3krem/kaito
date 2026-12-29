//! Quick tiles. None of these switches is in the Mac version yet: nothing is read, so the page shows them as missing.
use super::{Radio, Tiles};

const NOT_YET: &str = "Not in the Mac version yet";

pub fn read() -> Tiles { Tiles::default() }
pub fn set_radio(_: Option<Radio>, _: bool) -> Result<(), String> { Err(NOT_YET.into()) }
pub fn set_mic_muted(_: bool) -> Result<(), String> { Err(NOT_YET.into()) }
pub fn keep_awake(_: bool) {}
pub fn set_power_mode(_: usize) -> Result<(), String> { Err(NOT_YET.into()) }
pub fn set_brightness(_: usize, _: u8) -> Result<(), String> { Err(NOT_YET.into()) }
