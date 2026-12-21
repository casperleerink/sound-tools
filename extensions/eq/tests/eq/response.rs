//! The measured curve matches the band settings: a quiet sine at stated frequencies through the
//! EQ, once it has settled, against the exact response of `eq::response`, against the analog
//! shapes, and for several bands at once against the bands measured one by one. `response`
//! shares its factors with the processor, so it is also held to the textbook analog shapes of
//! the RBJ cookbook at every Q, written here from the cookbook.
//!
//! Tolerances: measured against `response`, 0.02 dB wherever the gain is above -80 dB. Against
//! the analog shapes, which the EQ bends near the top of the scale: 0.02 dB for the gain of a
//! bell at its frequency and of a shelf at its frequency and far on its side; 0.2 dB for the
//! Butterworth cut from a quarter to twice its frequency at 1 kHz. Several bands against the
//! sum in dB of each band alone: 0.05 dB. `response` against the cookbook: 0.001 dB.

use eq::{Band, EqState, Shape, response};

use crate::support::{SAMPLE_RATE, band, measured_db, measured_db_at, with_bands};

const FREQUENCIES: [f64; 9] = [
    50.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0,
];

fn exact_db_at(state: &EqState, hz: f64, sample_rate: u32) -> f64 {
    20.0 * f64::from(response(state, hz as f32, sample_rate as f32)).log10()
}

fn exact_db(state: &EqState, hz: f64) -> f64 {
    exact_db_at(state, hz, SAMPLE_RATE)
}

/// Measures `state` at every frequency and holds it to its exact response. The largest
/// difference.
fn check_against_exact(label: &str, state: &EqState, frequencies: &[f64], sample_rate: u32) -> f64 {
    let mut worst = 0.0_f64;
    for hz in frequencies {
        let exact = exact_db_at(state, *hz, sample_rate);
        if exact < -80.0 {
            continue;
        }
        let measured = measured_db_at(*state, *hz, sample_rate);
        worst = worst.max((measured - exact).abs());
        assert!(
            (measured - exact).abs() < 0.02,
            "{label} at {hz} Hz, {sample_rate} Hz: measured {measured:.3} dB, exact {exact:.3} dB"
        );
    }
    worst
}

#[test]
fn every_shape_gain_and_q_measures_as_its_exact_response() {
    let mut worst = 0.0_f64;
    for shape in Shape::ALL {
        let gains: &[f32] = if shape.has_gain() {
            &[-12.0, 9.0]
        } else {
            &[0.0]
        };
        for gain_db in gains {
            for q in [0.3, 0.71, 4.0, 18.0] {
                let state = with_bands(&[band(shape, 1_000.0, *gain_db, q)]);
                let label = format!("{shape:?} {gain_db} dB Q {q}");
                worst = worst.max(check_against_exact(
                    &label,
                    &state,
                    &FREQUENCIES,
                    SAMPLE_RATE,
                ));
            }
        }
    }
    println!("largest difference from the exact response: {worst:.4} dB");
}

/// Several bands at once are the product of the bands: their gains in dB add up. The example
/// of the agent doc, and four bands that overlap.
#[test]
fn several_bands_measure_as_the_sum_of_each_band_alone() {
    let vocal = [
        band(Shape::LowCut, 100.0, 0.0, 0.71),
        band(Shape::Bell, 400.0, -3.0, 1.5),
        band(Shape::Bell, 3_000.0, 2.0, 1.0),
        band(Shape::HighShelf, 10_000.0, 3.0, 0.71),
    ];
    let overlapping = [
        band(Shape::LowShelf, 200.0, 6.0, 1.2),
        band(Shape::Bell, 300.0, -9.0, 3.0),
        band(Shape::Notch, 1_000.0, 0.0, 6.0),
        band(Shape::HighCut, 5_000.0, 0.0, 2.0),
    ];
    for (name, bands) in [("vocal", vocal), ("overlapping", overlapping)] {
        let mut state = with_bands(&bands);
        state.output_gain_db = -2.5;
        let frequencies = [
            60.0, 150.0, 300.0, 700.0, 1_500.0, 3_000.0, 6_000.0, 12_000.0,
        ];
        let worst = check_against_exact(name, &state, &frequencies, SAMPLE_RATE);
        println!("{name}: largest difference from the exact response {worst:.4} dB");
        for hz in frequencies {
            let alone: f64 = bands
                .iter()
                .map(|one| measured_db(with_bands(&[*one]), hz))
                .sum::<f64>()
                - 2.5;
            let together = measured_db(state, hz);
            println!(
                "{name} at {hz} Hz: {together:.3} dB, the bands alone add up to {alone:.3} dB"
            );
            assert!(
                (together - alone).abs() < 0.05,
                "{name} at {hz} Hz: together {together:.3} dB, alone {alone:.3} dB"
            );
        }
    }
}

/// At 44.1 and 96 kHz too, and with a band at the top of the range at the most extreme Q and
/// gain: the measured sound is the exact response, which keeps the band under 45 % of the
/// sample rate.
#[test]
fn other_sample_rates_and_the_top_of_the_range_measure_as_the_exact_response() {
    let extremes: [Band; 4] = [
        band(Shape::Bell, 20_000.0, 15.0, 18.0),
        band(Shape::HighShelf, 20_000.0, -15.0, 18.0),
        band(Shape::HighCut, 20_000.0, 0.0, 18.0),
        band(Shape::LowCut, 20_000.0, 0.0, 0.1),
    ];
    for sample_rate in [44_100, 48_000, 96_000] {
        for extreme in extremes {
            let state = with_bands(&[extreme]);
            let frequencies = [1_000.0, 10_000.0, 16_000.0, 19_000.0, 20_000.0];
            let label = format!(
                "{:?} at {} Hz Q {}",
                extreme.shape, extreme.frequency_hz, extreme.q
            );
            check_against_exact(&label, &state, &frequencies, sample_rate);
        }
        let mid = with_bands(&[band(Shape::Bell, 1_000.0, -6.0, 1.0)]);
        check_against_exact(
            "bell at 1 kHz",
            &mid,
            &[500.0, 1_000.0, 2_000.0],
            sample_rate,
        );
    }
    // At 44.1 kHz the bell at 20 kHz is at 45 % of the sample rate, and there it has its gain.
    let top = with_bands(&[band(Shape::Bell, 20_000.0, 15.0, 18.0)]);
    let measured = measured_db_at(top, 0.45 * 44_100.0, 44_100);
    assert!((measured - 15.0).abs() < 0.02, "{measured}");
}

/// A complex number, for the analog shapes below.
#[derive(Clone, Copy)]
struct Complex(f64, f64);

impl Complex {
    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0, self.1 + other.1)
    }

    fn times(self, other: Self) -> Self {
        Self(
            self.0 * other.0 - self.1 * other.1,
            self.0 * other.1 + self.1 * other.0,
        )
    }

    fn scale(self, factor: f64) -> Self {
        Self(self.0 * factor, self.1 * factor)
    }

    fn size(self) -> f64 {
        self.0.hypot(self.1)
    }
}

/// `a s² + b s + c`.
fn quadratic(s: Complex, [a, b, c]: [f64; 3]) -> Complex {
    s.times(s).scale(a).add(s.scale(b)).add(Complex(c, 0.0))
}

/// The gain in dB of one band from its textbook analog shape (Bristow-Johnson, "Cookbook
/// formulae for audio EQ biquad filter coefficients"), with the frequency bent by the same
/// `tan` as the processor's: `s = j tan(π f / rate) / tan(π f0 / rate)` and `A = 10^(gain /
/// 40)`. Written from the cookbook, not from the processor, so a wrong factor in either shows.
/// A shelf uses Q up to `SHELF_MAX_Q`, as decided.
fn cookbook_db(band: &Band, hz: f64, sample_rate: f64) -> f64 {
    let bend = |hz: f64| (std::f64::consts::PI * hz / sample_rate).tan();
    let s = Complex(0.0, bend(hz) / bend(f64::from(band.frequency_hz)));
    let a = 10_f64.powf(f64::from(band.gain_db) / 40.0);
    let q = f64::from(band.q);
    let shelf_q = q.min(f64::from(sound_dsp::SHELF_MAX_Q));
    let root = a.sqrt();
    let (numerator, denominator) = match band.shape {
        Shape::LowCut => ([1.0, 0.0, 0.0], [1.0, 1.0 / q, 1.0]),
        Shape::HighCut => ([0.0, 0.0, 1.0], [1.0, 1.0 / q, 1.0]),
        Shape::Notch => ([1.0, 0.0, 1.0], [1.0, 1.0 / q, 1.0]),
        Shape::Bell => ([1.0, a / q, 1.0], [1.0, 1.0 / (a * q), 1.0]),
        Shape::LowShelf => ([a, a * root / shelf_q, a * a], [a, root / shelf_q, 1.0]),
        Shape::HighShelf => ([a * a, a * root / shelf_q, a], [1.0, root / shelf_q, a]),
    };
    let gain = quadratic(s, numerator).size() / quadratic(s, denominator).size();
    20.0 * gain.log10()
}

/// `response` against the cookbook, across each band, for every shape at Q 0.3, 2 and 18 and
/// at two places. Both are exact, so they agree to a thousandth of a dB wherever the gain is
/// above -80 dB. A bell whose damping were `a/q` instead of `1/(q a)`, or a shelf with the
/// wrong corner, fails here.
#[test]
fn the_exact_response_is_the_cookbook_shape_of_every_band() {
    let mut worst = 0.0_f64;
    for shape in Shape::ALL {
        let gains: &[f32] = if shape.has_gain() {
            &[-9.0, 9.0]
        } else {
            &[0.0]
        };
        for frequency_hz in [1_000.0, 5_000.0] {
            for gain_db in gains {
                for q in [0.3, 2.0, 18.0] {
                    let one = band(shape, frequency_hz, *gain_db, q);
                    let state = with_bands(&[one]);
                    for step in -12..=8 {
                        let hz = f64::from(frequency_hz) * 2_f64.powf(f64::from(step) / 4.0);
                        let cookbook = cookbook_db(&one, hz, f64::from(SAMPLE_RATE));
                        if cookbook < -80.0 {
                            continue;
                        }
                        let exact = exact_db(&state, hz);
                        worst = worst.max((exact - cookbook).abs());
                        assert!(
                            (exact - cookbook).abs() < 0.001,
                            "{shape:?} at {frequency_hz} Hz, {gain_db} dB, Q {q}, at {hz:.0} Hz: response {exact:.4} dB, cookbook {cookbook:.4} dB"
                        );
                    }
                }
            }
        }
    }
    println!("largest difference from the cookbook: {worst:.5} dB");
}
