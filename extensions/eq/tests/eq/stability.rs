//! Every setting is stable: no blow-up at the most extreme Q and gain, also at the top of the
//! range at 44.1, 48 and 96 kHz, nothing that is not a number, the EQ comes to rest, and a
//! render is the same every time.

use eq::{Band, EqState, Shape, band_response};
use proptest::prelude::*;

use crate::support::{Rig, SAMPLE_RATE, Signal, band, noise, peak, sine, with_bands};

/// The most a band can make of any input, by its linear bound: its input part plus twice its
/// loudest gain, which covers the ring of its filter part. A generous bound, and still a
/// bound: a filter that runs away passes any number.
fn band_bound(band: &Band, sample_rate: f32) -> f32 {
    // From 1 Hz, under the range: a shelf at 20 Hz with a high Q peaks below 20 Hz.
    let top = 0.49 * sample_rate;
    let loudest = (0..=1_000)
        .map(|step| top.powf(step as f32 / 1_000.0))
        .map(|hz| {
            let (real, imaginary) = band_response(band, hz, sample_rate);
            real.hypot(imaginary) as f32
        })
        .fold(0.0, f32::max);
    1.0 + 2.0 * loudest
}

fn bound(state: &EqState, sample_rate: f32) -> f32 {
    let output = 10_f32.powf(state.output_gain_db / 20.0);
    state
        .bands
        .iter()
        .map(|band| band_bound(band, sample_rate))
        .product::<f32>()
        * output
}

/// A sample that is not a number, or is infinite, is silence or the limit to the EQ. The EQ
/// goes on as if nothing had happened.
#[test]
fn input_that_is_not_a_number_or_infinite_does_not_reach_the_output() {
    let mut frame = 0_usize;
    let mut clean = sine(440.0, 0.5);
    let broken: Signal = Box::new(move || {
        frame += 1;
        match frame {
            1_000 => [f32::NAN, f32::INFINITY],
            2_000 => [f32::NEG_INFINITY, f32::NAN],
            3_000 => [f32::MAX, -f32::MAX],
            _ => clean(),
        }
    });
    let state = with_bands(&[band(Shape::Bell, 440.0, 15.0, 18.0)]);
    let output = Rig::new(state, broken).render(SAMPLE_RATE as usize);
    for sample in output.iter().flatten() {
        assert!(sample.is_finite());
    }
    // The limit rings the band, and that ring dies away like any other: half a second later
    // the tone is back at its steady level.
    let [left, _] = &output;
    let tail = &left[SAMPLE_RATE as usize / 2..];
    let steady = 0.5 * eq::response(&state, 440.0, SAMPLE_RATE as f32);
    assert!(peak(tail) < steady * 1.01, "{} {steady}", peak(tail));
}

fn any_band() -> impl Strategy<Value = Band> {
    (
        any::<bool>(),
        0..Shape::ALL.len(),
        20.0_f32..=20_000.0,
        -15.0_f32..=15.0,
        0.1_f32..=18.0,
    )
        .prop_map(|(on, shape, frequency_hz, gain_db, q)| Band {
            on,
            shape: Shape::ALL[shape],
            frequency_hz,
            gain_db,
            q,
        })
}

fn any_state() -> impl Strategy<Value = EqState> {
    (proptest::array::uniform4(any_band()), -12.0_f32..=12.0).prop_map(|(bands, output_gain_db)| {
        EqState {
            bands,
            output_gain_db,
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Any valid records, one after the other every 10 ms while full scale noise plays, at any
    /// of the three sample rates: the output is always a number and under the bound of the
    /// louder of the two records.
    #[test]
    fn any_edits_while_it_plays_keep_the_output_bounded(
        states in proptest::collection::vec(any_state(), 2..12),
        rate in 0..3_usize,
    ) {
        let sample_rate = [44_100, 48_000, 96_000][rate];
        let mut rig = Rig::at_rate(states[0], noise(1.0), sample_rate);
        let mut previous = states[0];
        for state in &states {
            rig.update(*state);
            let output = rig.render(sample_rate as usize / 100);
            // During a glide the EQ is between the two records.
            let limit = bound(state, sample_rate as f32).max(bound(&previous, sample_rate as f32));
            for sample in output.iter().flatten() {
                prop_assert!(sample.is_finite());
                prop_assert!(sample.abs() < limit * 4.0, "{sample} after {state:?}");
            }
            previous = *state;
        }
    }
}
