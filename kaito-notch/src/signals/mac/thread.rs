//! Media and volume. ponytail: nothing playing and no volume yet; comes with the other Mac signals.
use super::{MediaCmd, Signal};

pub struct SignalsHandle;

impl SignalsHandle { pub fn send(&self, _: MediaCmd) {} }

pub fn start(deliver: impl Fn(Signal) + Send + 'static) -> SignalsHandle {
    // the island starts on sample data: say that nothing plays, or it shows the sample song
    for s in [Signal::Media(None), Signal::Sessions(vec![]), Signal::Outputs(vec![])] { deliver(s); }
    SignalsHandle
}
