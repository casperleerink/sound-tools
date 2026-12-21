//! Whole projects with every bundled extension: the default project, live edits heard
//! through the real synth, reopening, the summary and the agent doc.

// Clippy allows unwrap inside `#[test]` functions only, not in the helpers next to them.
#![allow(clippy::unwrap_used)]

mod agent;
mod agent_doc;
mod blocks;
mod cables;
mod devices;
mod effects;
mod events;
mod export;
mod feeds;
mod latency;
mod launcher;
mod live;
mod metronome;
mod own_ports;
mod owners;
mod plugin_hosts;
mod plugins;
mod rack;
mod render_cost;
mod shared_song;
mod song;
mod song_mixer;
mod song_sound;
mod sound_ports;
mod summary;
mod support;
mod template_sound;
mod typescript;
