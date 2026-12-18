//! Signals: what plays the sound of a tool of the project on the audio thread. The SDK sends a
//! [`Graph`], which compiles to [`Code`]; a [`Machine`] runs it for one voice, and a [`Signals`]
//! processor plays a machine per voice.

mod cable;
mod code;
mod graph;
mod machine;
mod processor;
mod program;

pub use cable::{Bang, Cable, Control, Number, Placed, Shown};
pub use code::{ArraySpec, Code, MAX_ARRAY_LENGTH, ParameterSpec};
pub use graph::{ControlSpec, Declarations, Graph, GraphError};
pub use machine::{List, Machine, Values};
pub use processor::{Kind, MAX_VOICES, Signals, SignalsUpdate};

// The tests build sounds with the helpers of `tests/sound`, which name this crate.
#[cfg(test)]
extern crate self as sound_signals;
#[cfg(test)]
mod tests;
