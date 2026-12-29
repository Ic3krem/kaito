//! Media and volume. ponytail: nothing playing and no volume yet; comes with the other Mac signals.
use super::{MediaCmd, Signal};

pub struct SignalsHandle;

impl SignalsHandle { pub fn send(&self, _: MediaCmd) {} }

pub fn start(_deliver: impl Fn(Signal) + Send + 'static) -> SignalsHandle { SignalsHandle }
