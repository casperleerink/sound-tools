//! The reverb processor: input filters, a pre-delay, a chain of diffusers, and a feedback delay
//! network of sixteen lines (Jot and Chaigne, "Digital delay networks for designing artificial
//! reverberators", 1991).
//!
//! Why this one: a feedback delay network is the plainest reverb whose decay time is a formula
//! and not a tuning. Every line loses the same dB per second, so the tail falls by 60 dB in
//! exactly the decay time, whatever the size. The lines are mixed by a Hadamard matrix, which
//! loses no energy, so a gain of 1 on every line holds the tail for ever: that is freeze. And
//! each line's loss is a one-pole low pass whose gain at 5 kHz is set by the same formula, so
//! the highs die in their own time. A plate of Dattorro's has a fixed structure whose decay is
//! set by ear; it gives none of this.
//!
//! What comes in goes through a low cut and a high cut, then the pre-delay, then four allpass
//! diffusers per channel that smear each click into a burst, then into the lines. The first time
//! each line comes out is an early reflection; after that the Hadamard matrix mixes them into
//! the tail. The tail is scaled by the loss of the loop, so it comes out at the level of the
//! input at every size and decay.
//!
//! No modulation and no randomness: a render is the same every time and does not depend on
//! where a session started.
//!
//! Every delay line is allocated in `prepare`, for the sample rate and the largest size and
//! pre-delay, and never in `process`. A change of size or
//! pre-delay does not move a read position: it fades over 20 ms from the old tap to the new one,
//! so nothing clicks and no pitch slides.

use std::array::from_fn;
use std::f32::consts::{LOG2_10, TAU};

use sound_core::{
    AudioInput, AudioOutput, Automated, AutomationInput, CHANNELS, MAX_BLOCK, Ports, PrepareConfig,
    ProcessContext, Processor, Smoothed, Targets,
};

use sound_dsp::{OnePole, Taps, all_zero, held};
use wide::f32x4;

use crate::ring::Ring;
use crate::{
    DAMPING, DECAY, DIFFUSION, HIGH_CUT, LOW_CUT, MIX, PARAMETERS, PRE_DELAY, ReverbState, WIDTH,
};

/// Every number of the reverb can be automated.
type ReverbTargets = Targets<ReverbState, { PARAMETERS.len() }>;

/// How long a change takes to arrive. A jump would click.
const RAMP_SECONDS: f32 = 0.02;

/// The delay lines of the network.
const LINES: usize = 16;

/// The lengths of the lines at size 1, in seconds. Spread from 37 to 97 ms on a ratio, with no
/// two of them in a simple ratio, so their echoes never pile up on one another.
const LINE_SECONDS: [f32; LINES] = [
    0.0371, 0.0403, 0.0437, 0.0469, 0.0503, 0.0539, 0.0577, 0.0613, 0.0651, 0.0691, 0.0733, 0.0779,
    0.0823, 0.0869, 0.0917, 0.0971,
];

/// Size is a ratio: size 0 makes every line a tenth of its length at size 1.
const SMALLEST_SCALE: f32 = 0.1;

/// The allpass diffusers of each channel, in seconds. Short and a little different for left
/// and right, so they blur each reflection without a delay of their own anyone would hear.
const DIFFUSERS: usize = 4;
const DIFFUSER_SECONDS: [[f32; DIFFUSERS]; CHANNELS] = [
    [0.002_13, 0.002_87, 0.003_71, 0.004_63],
    [0.002_29, 0.003_07, 0.003_53, 0.004_81],
];

/// The allpass factor at diffusion 1. Over 0.75 an allpass rings on its own.
const MOST_DIFFUSION: f32 = 0.7;

/// The frequency at which damping sets the decay of the highs.
pub const DAMPED_HZ: f32 = 5_000.0;

/// At damping 1 the highs die in this part of the decay time.
const SHORTEST_HIGHS: f32 = 0.1;

/// The damping filter of a line takes at most about 36 dB more from the highs than from the
/// rest on each pass. A pole at 1 would hold a constant for ever.
const MOST_POLE: f32 = 0.99;

/// The frequencies the loss is worked out at stay under this part of the sample rate, below
/// the Nyquist frequency, as the cuts do.
const HIGHEST_PART: f32 = 0.45;

/// The level of the tail, on top of the loss of the loop. With it, noise comes out of the reverb
/// alone at about its own level, at every size and decay.
const OUTPUT: f32 = 0.533;

/// The frequencies at which the level of the tail is worked out, evenly over the band of most
/// sound, as a noise has its power.
const HEARD_HZ: [f32; 8] = [
    500.0, 1_500.0, 2_500.0, 3_500.0, 4_500.0, 5_500.0, 6_500.0, 7_500.0,
];

/// While anything moves, the reverb runs in runs of this many frames: the factors are worked
/// out again for each run, and a glide moves in a straight line over the frames of a run.
/// Whether anything in the lines is audible is asked once per run as well.
const RUN_FRAMES: usize = 16;

/// While the input is silent and nothing in the lines is louder than this, -180 dB, the reverb
/// has rung out: it does no work and its output is silent.
const REST: f32 = 1e-9;

/// The lengths of the lines at a size, in frames: each the prime nearest to its length, so no
/// two lines share a factor and their echoes never fall on one another.
fn line_frames(size: f32, sample_rate: f32) -> [usize; LINES] {
    let scale = SMALLEST_SCALE.powf(1.0 - size.clamp(0.0, 1.0));
    LINE_SECONDS.map(|seconds| nearest_prime(frames_of(seconds * scale, sample_rate)))
}

/// When each early reflection comes, after the pre-delay and the diffusers, as a part of when
/// the last one comes. The same at every size: size scales them all.
pub fn reflections() -> [f32; LINES] {
    LINE_SECONDS.map(|seconds| seconds / longest_line_seconds())
}

/// The prime nearest to `number`, the lower one of two as near. Trial division: a line is at most
/// some twenty thousand frames, so this is a few hundred steps, done on an update and not per
/// frame.
fn nearest_prime(number: usize) -> usize {
    let is_prime = |candidate: usize| {
        candidate >= 2
            && (2..)
                .take_while(|divisor| divisor * divisor <= candidate)
                .all(|divisor| !candidate.is_multiple_of(divisor))
    };
    (0..number)
        .flat_map(|distance| [number - distance, number + distance])
        .find(|candidate| is_prime(*candidate))
        .unwrap_or(2)
}

/// The longest line of the largest room.
fn longest_line_seconds() -> f32 {
    LINE_SECONDS[LINES - 1]
}

/// The time in which the tail falls by 60 dB at [`DAMPED_HZ`]. The rest falls by 60 dB in the
/// decay time.
pub fn high_decay_seconds(state: &ReverbState) -> f32 {
    state.decay_seconds * highs_part(state.damping)
}

fn highs_part(damping: f32) -> f32 {
    1.0 - (1.0 - SHORTEST_HIGHS) * damping
}

/// The sign of line `index` in the left and the right output, and in what the left and the
/// right input put into it.
fn signs(index: usize) -> [f32; CHANNELS] {
    let sign = |bit: usize| if index & bit == 0 { 1.0 } else { -1.0 };
    [sign(1), sign(2)]
}

/// Two of the four rounds of sums and differences of a fast Walsh-Hadamard transform. Over the
/// lines of each row and then over those of each column, they are the Hadamard matrix of
/// sixteen.
#[inline(always)]
fn sums_and_differences<const N: usize>([a, b, c, d]: [&mut Frames<N>; 4]) {
    for frame in 0..N {
        let (sum, difference) = (a[frame] + b[frame], a[frame] - b[frame]);
        let (other_sum, other_difference) = (c[frame] + d[frame], c[frame] - d[frame]);
        a[frame] = sum + other_sum;
        b[frame] = difference + other_difference;
        c[frame] = sum - other_sum;
        d[frame] = difference - other_difference;
    }
}

/// The lines of each column, from the lines in order.
fn columns(lines: [f32; LINES]) -> [f32x4; 4] {
    from_fn(|column| f32x4::from_array(from_fn(|row| lines[4 * row + column])))
}

/// The gain `k` of one line for one pass at 0 Hz: a line of `length` frames loses
/// `3 length / (decay × sample rate)` of 60 dB per pass, so the tail falls by 60 dB in the decay
/// time.
fn line_gain(length: f32, decay: f32, sample_rate: f32) -> f32 {
    (-3.0 * LOG2_10 * length / (decay * sample_rate)).exp2()
}

/// The pole of the low pass of one line, `k (1 - p) / (1 - p z⁻¹)`. It keeps [`line_gain`] at
/// 0 Hz and takes more at [`DAMPED_HZ`], so there the tail falls by 60 dB in the part of the
/// decay time that the damping says. The pole comes from solving `|H(damped)| = k^(1 / part)`
/// for `p`. `more` is what the highs lose on top of the rest, as a factor: `k^(1 / part - 1)`.
fn damping_pole(more: f32, damped_cos: f32) -> f32 {
    let square = more * more;
    let a = 1.0 - square;
    let b = 1.0 - square * damped_cos;
    // `(b - a)(b + a)`, written so that nothing cancels when `more` is near 1.
    let root = (square * (1.0 - damped_cos) * (2.0 - square * (1.0 + damped_cos))).sqrt();
    (a / (b + root)).min(MOST_POLE)
}

/// Where the loss at a frequency is worked out, on the unit circle.
fn cos_of(hz: f32, sample_rate: f32) -> f32 {
    (TAU * hz.min(HIGHEST_PART * sample_rate) / sample_rate).cos()
}

fn frames_of(seconds: f32, sample_rate: f32) -> usize {
    ((seconds * sample_rate).round() as usize).max(1)
}

/// A number in each frame of a run, or of a whole block.
type Frames<const N: usize> = [f32; N];

/// The first of `samples`, and zeros after them.
#[inline(always)]
fn padded<const N: usize>(samples: &[f32]) -> Frames<N> {
    let mut frames = [0.0; N];
    frames[..samples.len()].copy_from_slice(samples);
    frames
}

/// A number that moves in a straight line over the frames of a run. A glide is a straight line,
/// so a run moves its [`Smoothed`] once and works out the frames in between, which is cheaper
/// than moving it each frame. Each frame is counted back from the end, so the last one is
/// exactly where the glide is going and a number that does not move stays exact.
struct Ramp {
    to: f32,
    step: f32,
    count: usize,
}

impl Ramp {
    fn between(from: f32, to: f32, count: usize) -> Self {
        Self {
            to,
            step: (to - from) / count.max(1) as f32,
            count,
        }
    }

    /// Moves `smoothed` `count` frames along.
    fn along(smoothed: &mut Smoothed, count: usize) -> Self {
        let from = smoothed.current();
        Self::between(from, smoothed.advance(count), count)
    }

    /// The values from frame `start` of the run on.
    #[inline(always)]
    fn from<const N: usize>(&self, start: usize) -> Frames<N> {
        let last = self.count as i32 - 1 - start as i32;
        from_fn(|frame| self.to - self.step * (last - frame as i32) as f32)
    }
}

/// Reads `ring` between the taps that it fades from and to, with the weights of the new one
/// while there is a fade.
#[inline(always)]
fn read<const N: usize>(
    ring: &Ring,
    [from, to]: [usize; 2],
    fade: Option<&Frames<N>>,
    frames: &mut Frames<N>,
) {
    frames.copy_from_slice(ring.read::<N>(to));
    if let Some(fade) = fade {
        let old = ring.read::<N>(from);
        for ((new, old), weight) in frames.iter_mut().zip(old).zip(fade) {
            *new = old + (*new - old) * weight;
        }
    }
}

pub struct Reverb {
    sample_rate: f32,
    /// The frames a change takes.
    ramp_frames: f32,
    /// The record, with the values of the lanes that automate it.
    state: Automated<ReverbState, { PARAMETERS.len() }>,
    pre_delay: [Ring; CHANNELS],
    pre_delay_tap: Taps<1>,
    diffusers: [[Ring; DIFFUSERS]; CHANNELS],
    diffuser_frames: [[usize; DIFFUSERS]; CHANNELS],
    lines: [Ring; LINES],
    line_taps: Taps<LINES>,
    /// The size those taps are for: their lengths take a search for primes.
    size: f32,
    /// The shortest delay of all but the pre-delay, at any size. As many frames as the shortest
    /// delay can go through each step at once: none of them reads what another one wrote.
    shortest: usize,
    /// How many silent frames bring the reverb to rest: more than the largest delay a sound can
    /// take through it.
    rest_frames: usize,
    /// The cosines of [`DAMPED_HZ`] and [`HEARD_HZ`].
    damped_cos: f32,
    heard: [f32; HEARD_HZ.len()],
    /// The memory of the damping filter of each line, as [`columns`], and so the next two.
    damped: [f32x4; 4],
    /// The factor on what each line reads, `k (1 - p)`, and the pole of its damping filter.
    line_gains: [f32x4; 4],
    poles: [f32x4; 4],
    /// The factor on what goes into the lines, at the end of the last run of frames and where it
    /// is going in the run now, so it moves frame by frame and makes no step.
    tail_gain: f32,
    tail_gain_target: f32,
    /// The low cut and the high cut of each channel, and their factors.
    cuts: [[OnePole; 2]; CHANNELS],
    cut_factors: [f32; 2],
    /// As `log2` of seconds and of hertz, so a glide moves on a ratio.
    decay: Smoothed,
    low_cut: Smoothed,
    high_cut: Smoothed,
    damping: Smoothed,
    diffusion: Smoothed,
    width: Smoothed,
    mix: Smoothed,
    /// 1 while frozen: every line keeps all it has.
    freeze: Smoothed,
    /// 0 while frozen: nothing new comes into the lines.
    input: Smoothed,
    /// Whether the factors have to be worked out again although nothing glides.
    stale: bool,
    /// Whether the tail factor takes its target at once, with nothing to glide from.
    snapped: bool,
    /// Frames in a row with a silent input and nothing audible in the lines, counted in whole
    /// runs: a run with anything audible counts none. So the reverb rests up to a run later than
    /// it could, never earlier.
    quiet_frames: usize,
}

impl Reverb {
    pub const INPUT: AudioInput = AudioInput::new(0);
    pub const OUTPUT: AudioOutput = AudioOutput::new(0);
    pub const AUTOMATION: AutomationInput<ReverbState, { PARAMETERS.len() }> =
        AutomationInput::new(0, PARAMETERS);

    /// Its delay lines are allocated in `prepare`, which also takes the record at once.
    pub fn new(state: ReverbState) -> Self {
        Self {
            sample_rate: 0.0,
            ramp_frames: 1.0,
            state: Automated::new(Self::AUTOMATION, state),
            pre_delay: from_fn(|_| Ring::new(1)),
            pre_delay_tap: Taps::new([1]),
            diffusers: from_fn(|_| from_fn(|_| Ring::new(1))),
            diffuser_frames: [[1; DIFFUSERS]; CHANNELS],
            lines: from_fn(|_| Ring::new(1)),
            line_taps: Taps::new([1; LINES]),
            size: state.size,
            shortest: 1,
            rest_frames: 0,
            damped_cos: 0.0,
            heard: [0.0; HEARD_HZ.len()],
            damped: [f32x4::splat(0.0); 4],
            line_gains: [f32x4::splat(0.0); 4],
            poles: [f32x4::splat(0.0); 4],
            tail_gain: 0.0,
            tail_gain_target: 0.0,
            cuts: [[OnePole::default(); 2]; CHANNELS],
            cut_factors: [0.0; 2],
            decay: Smoothed::new(0.0),
            low_cut: Smoothed::new(0.0),
            high_cut: Smoothed::new(0.0),
            damping: Smoothed::new(0.0),
            diffusion: Smoothed::new(0.0),
            width: Smoothed::new(0.0),
            mix: Smoothed::new(0.0),
            freeze: Smoothed::new(0.0),
            input: Smoothed::new(0.0),
            stale: true,
            snapped: true,
            quiet_frames: 0,
        }
    }

    /// Makes every delay line for a sample rate, empty, and takes the record at once, so a
    /// reverb that is added or opened does not glide in.
    fn allocate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.ramp_frames = (RAMP_SECONDS * sample_rate).max(1.0);
        let frames = |seconds| frames_of(seconds, sample_rate);
        let longest_pre_delay = frames(PRE_DELAY.max / 1_000.0);
        self.pre_delay = from_fn(|_| Ring::new(longest_pre_delay));
        self.diffuser_frames = DIFFUSER_SECONDS.map(|channel| channel.map(frames));
        self.diffusers = self.diffuser_frames.map(|channel| channel.map(Ring::new));
        self.lines = line_frames(1.0, sample_rate).map(Ring::new);
        let diffusers = self.diffuser_frames.as_flattened();
        let shortest = diffusers
            .iter()
            .chain(&line_frames(0.0, sample_rate))
            .min()
            .copied();
        self.shortest = shortest.unwrap_or(1);
        // Rounded up as far as in every render so far, so each goes silent on the same frame.
        let rounded = |frames: usize| (frames + 1).next_power_of_two();
        self.rest_frames = rounded(longest_pre_delay)
            + diffusers.iter().sum::<usize>()
            + rounded(frames(longest_line_seconds()));
        self.damped_cos = cos_of(DAMPED_HZ, sample_rate);
        self.heard = HEARD_HZ.map(|hz| cos_of(hz, sample_rate));
        self.damped = [f32x4::splat(0.0); 4];
        self.cuts = [[OnePole::default(); 2]; CHANNELS];
        self.quiet_frames = 0;
        self.aim(&self.state.targets(self.ramp_frames));
        // Also a frozen reverb needs lines of its size to begin with.
        self.size = self.state.size;
        self.line_taps = Taps::new(line_frames(self.size, sample_rate));
        self.snap();
    }

    /// Sets every target from the record and its lanes, each reached in its own ramp. A new
    /// pre-delay or size is a fade between taps, which takes the glide of an edit: so a lane of
    /// them moves in a row of 20 ms fades, as a drag of the knob does.
    fn aim(&mut self, targets: &ReverbTargets) {
        let (state, ramp, rate) = (*self.state, targets.edit(), self.sample_rate);
        let pre_delay = frames_of(state.pre_delay_ms / 1_000.0, rate);
        self.pre_delay_tap.aim([pre_delay], ramp);
        // A frozen tail keeps its lines: every fade between taps loses a little of it, and
        // nothing comes in to fill it again. The size arrives when freeze ends.
        if !state.freeze && state.size != self.size {
            self.size = state.size;
            self.line_taps.aim(line_frames(state.size, rate), ramp);
        }
        self.decay
            .set_target(state.decay_seconds.log2(), targets.ramp(&DECAY));
        self.low_cut
            .set_target(state.low_cut_hz.log2(), targets.ramp(&LOW_CUT));
        self.high_cut
            .set_target(state.high_cut_hz.log2(), targets.ramp(&HIGH_CUT));
        self.damping
            .set_target(state.damping, targets.ramp(&DAMPING));
        self.diffusion
            .set_target(state.diffusion * MOST_DIFFUSION, targets.ramp(&DIFFUSION));
        self.width.set_target(state.width, targets.ramp(&WIDTH));
        self.mix.set_target(state.mix, targets.ramp(&MIX));
        let frozen = if state.freeze { 1.0 } else { 0.0 };
        self.freeze.set_target(frozen, ramp);
        self.input.set_target(1.0 - frozen, ramp);
        // A number that took its value at once does not move, so nothing else says the
        // factors are old.
        // And a pre-delay or a size that took the value of its lane at once is there from the
        // first frame.
        if targets.snaps() {
            self.stale = true;
            self.snapped = true;
            self.pre_delay_tap.snap();
            self.line_taps.snap();
        }
    }

    fn smoothers(&mut self) -> [&mut Smoothed; 9] {
        [
            &mut self.decay,
            &mut self.low_cut,
            &mut self.high_cut,
            &mut self.damping,
            &mut self.diffusion,
            &mut self.width,
            &mut self.mix,
            &mut self.freeze,
            &mut self.input,
        ]
    }

    /// Takes every target at once. For a reverb nobody hears, which has nothing to glide for.
    fn snap(&mut self) {
        self.smoothers().into_iter().for_each(Smoothed::snap);
        self.pre_delay_tap.snap();
        self.line_taps.snap();
        self.stale = true;
        self.snapped = true;
    }

    /// Moves the decay, the damping, freeze and the cuts `frames` along, and works out the
    /// factors for where they are when anything of them moves.
    fn move_factors(&mut self, frames: usize) {
        self.tail_gain = self.tail_gain_target;
        let lines_move = self.stale
            || self.decay.is_moving()
            || self.damping.is_moving()
            || self.freeze.is_moving()
            || self.line_taps.is_fading();
        let cuts_move = self.stale || self.low_cut.is_moving() || self.high_cut.is_moving();
        self.stale = false;
        let rate = self.sample_rate;
        if cuts_move {
            self.cut_factors = [&mut self.low_cut, &mut self.high_cut]
                .map(|cut| OnePole::factor(cut.advance(frames).exp2(), rate));
        }
        if !lines_move {
            return;
        }
        let decay = self.decay.advance(frames).exp2();
        let part = highs_part(self.damping.advance(frames));
        let freeze = self.freeze.advance(frames);
        // One step for all lines and then the next, so the compiler does all but the powers for
        // many lines at once.
        let mut gains: [f32; LINES] =
            from_fn(|index| line_gain(self.line_taps.length(index), decay, rate));
        let more = gains.map(|gain| gain.powf(1.0 / part - 1.0));
        let mut poles = more.map(|more| damping_pole(more, self.damped_cos));
        let mut lost = [0.0; HEARD_HZ.len()];
        for (gain, pole) in gains.iter().zip(&poles) {
            // What a pass loses of the power at each heard frequency.
            let top = gain * (1.0 - pole);
            for (lost, cos) in lost.iter_mut().zip(self.heard) {
                *lost += 1.0 - top * top / (1.0 - 2.0 * pole * cos + pole * pole);
            }
        }
        for (gain, pole) in gains.iter_mut().zip(&mut poles) {
            // Freeze glides the loss to none: a gain of exactly 1 and no damping, written so
            // that a whole freeze gives exactly those.
            let kept = 1.0 - (1.0 - *gain) * (1.0 - freeze);
            *pole *= 1.0 - freeze;
            *gain = kept * (1.0 - *pole);
        }
        (self.line_gains, self.poles) = (columns(gains), columns(poles));
        // What comes in stays in the lines until the loop loses it, so at each frequency the
        // lines hold the power of the input over the part the loop loses per pass, on average
        // over the lines, and what comes out is what they hold. Over the heard frequencies that
        // is the power of the tail of a noise. What goes in is scaled by its root, so the tail
        // comes out at the level of the noise at every size, decay and damping. The factor is
        // on the way in and not on the way out, so a change of decay changes only how fast the
        // lines fill and drain, and never what the sound already in them comes out at. It is
        // worked out from the loss before freeze, which lets nothing in anyway.
        let held: f32 = lost.iter().map(|lost| LINES as f32 / lost).sum();
        let held = (held / HEARD_HZ.len() as f32).max(f32::MIN_POSITIVE);
        self.tail_gain_target = OUTPUT / held.sqrt();
        if std::mem::take(&mut self.snapped) {
            self.tail_gain = self.tail_gain_target;
        }
    }

    /// Whether nothing moves, so a whole block has the same factors.
    fn is_still(&mut self) -> bool {
        !self.stale
            && self.tail_gain == self.tail_gain_target
            && !self.pre_delay_tap.is_fading()
            && !self.line_taps.is_fading()
            && !self.smoothers().iter().any(|smoothed| smoothed.is_moving())
    }

    /// One run, or a whole block while nothing moves.
    fn run<const N: usize>(&mut self, dry: [&[f32]; CHANNELS], output: [&mut [f32]; CHANNELS]) {
        let count = dry[0].len();
        let tail_gain = Ramp::between(self.tail_gain, self.tail_gain_target, count);
        let input_gain = Ramp::along(&mut self.input, count);
        let diffusion = Ramp::along(&mut self.diffusion, count);
        let width = Ramp::along(&mut self.width, count);
        let mix = Ramp::along(&mut self.mix, count);
        let [left_out, right_out] = output;
        let mut start = 0;
        while start < count {
            let mut weights = [[0.0; N]; 2];
            let (piece, fades) = self.piece(count - start, &mut weights);
            let range = start..start + piece;
            let dry: [Frames<N>; CHANNELS] = dry.map(|dry| padded(&dry[range.clone()]));
            let mut gain: Frames<N> = input_gain.from(start);
            for (gain, tail_gain) in gain.iter_mut().zip(tail_gain.from::<N>(start)) {
                *gain *= tail_gain;
            }
            let mut sound = [[0.0; N]; CHANNELS];
            self.wet(
                piece,
                &dry,
                &diffusion.from(start),
                &gain,
                fades,
                &mut sound,
            );

            let (width, mix): (Frames<N>, Frames<N>) = (width.from(start), mix.from(start));
            let ([left_dry, right_dry], [left, right]) = (&dry, &mut sound);
            for frame in 0..N {
                let middle = (left[frame] + right[frame]) * 0.5;
                let side = (left[frame] - right[frame]) * 0.5 * width[frame];
                // The dry sound as it came in: only what goes into the reverb is held.
                let mix = mix[frame];
                left[frame] = (1.0 - mix) * left_dry[frame] + mix * (middle + side);
                right[frame] = (1.0 - mix) * right_dry[frame] + mix * (middle - side);
            }
            left_out[range.clone()].copy_from_slice(&left[..piece]);
            right_out[range].copy_from_slice(&right[..piece]);
            start += piece;
        }
        self.listen(count);
    }

    /// How many of the next `most` frames go through each step at once: between the same taps,
    /// and no more than the shortest delay. And the weights of the new taps of the pre-delay and
    /// of the lines, for each that fades.
    #[inline(always)]
    fn piece<'a, const N: usize>(
        &self,
        most: usize,
        [pre_delay, lines]: &'a mut [Frames<N>; 2],
    ) -> (usize, [Option<&'a Frames<N>>; 2]) {
        let [[from], [to]] = self.pre_delay_tap.between();
        let count = most.min(self.shortest).min(*from).min(*to);
        let count = self.pre_delay_tap.weights(&mut pre_delay[..count]);
        let count = self.line_taps.weights(&mut lines[..count]);
        let fades = [
            self.pre_delay_tap.is_fading().then_some(&*pre_delay),
            self.line_taps.is_fading().then_some(&*lines),
        ];
        (count, fades)
    }

    /// The wet sound of the next `count` frames, no more than the shortest delay. Every step
    /// works out all `N`, and what comes after `count` is not used.
    #[inline(always)]
    fn wet<const N: usize>(
        &mut self,
        count: usize,
        dry: &[Frames<N>; CHANNELS],
        diffusion: &Frames<N>,
        gain: &Frames<N>,
        [pre_delay_fade, line_fade]: [Option<&Frames<N>>; 2],
        wet: &mut [Frames<N>; CHANNELS],
    ) {
        let mut into = [[0.0; N]; CHANNELS];
        for (channel, sound) in into.iter_mut().enumerate() {
            self.diffused(channel, count, diffusion, gain, pre_delay_fade, sound);
        }

        // What comes out is what the lines hold, so the tail is what a freeze keeps: a frozen
        // loop holds the energy of the lines, and the tail was that energy all along. The loss
        // of a pass is on the way back in, after the mix, on what goes into each line.
        let mut rows = [[[0.0; N]; 4]; 4];
        let [from, to] = self.line_taps.between();
        for (index, (ring, frames)) in self.lines.iter().zip(rows.as_flattened_mut()).enumerate() {
            read(ring, [from[index], to[index]], line_fade, frames);
        }
        for row in &mut rows {
            sums_and_differences(row.each_mut());
        }
        for column in 0..4 {
            sums_and_differences(rows.each_mut().map(|row| &mut row[column]));
        }
        // Over 4, the matrix is orthogonal, so it keeps the energy exactly, and a quarter is
        // exact in floating point, so a frozen tail is only rounded, never scaled.
        for sample in rows.as_flattened_mut().as_flattened_mut() {
            *sample *= 0.25;
        }
        // Rows 1 and 2 of the matrix: each line is in both sides, and the two sides are as
        // different as sixteen lines allow. Without the quarter: four times a quarter is exact.
        for (wet, mixed) in wet.iter_mut().zip(&rows[0][1..]) {
            for (wet, mixed) in wet.iter_mut().zip(mixed) {
                *wet = 4.0 * mixed;
            }
        }

        let mut input = *dry;
        self.filter(count, &mut input, &mut rows);
        for (ring, input) in self.pre_delay.iter_mut().zip(&input) {
            ring.next::<N>().copy_from_slice(input);
            ring.advance(count);
        }
        // The same two rows on the way in. Their signs are those of the columns.
        let [left, right] = &into;
        for (index, (ring, damped)) in self.lines.iter_mut().zip(rows.as_flattened()).enumerate() {
            let [left_sign, right_sign] = signs(index);
            let next = ring.next::<N>();
            for frame in 0..N {
                let input = 0.5 * (left_sign * left[frame] + right_sign * right[frame]);
                next[frame] = damped[frame] + input;
            }
            ring.advance(count);
        }
        for _ in 0..count {
            self.pre_delay_tap.advance();
            self.line_taps.advance();
        }
    }

    /// The filters, which go from frame to frame: the cuts of the input, and the damping of each
    /// line. In one loop, so the processor works on one while it waits for the other.
    #[inline(always)]
    fn filter<const N: usize>(
        &mut self,
        count: usize,
        input: &mut [Frames<N>; CHANNELS],
        rows: &mut [[Frames<N>; 4]; 4],
    ) {
        let (mut all_damped, mut cuts) = (self.damped, self.cuts);
        let [low_factor, high_factor] = self.cut_factors;
        for start in (0..count).step_by(4) {
            let frames = start..(start + 4).min(count);
            for (column, damped) in all_damped.iter_mut().enumerate() {
                let (gains, poles) = (self.line_gains[column], self.poles[column]);
                let lines = rows
                    .each_ref()
                    .map(|row| f32x4::from(&row[column][start..start + 4]));
                let mut across = f32x4::transpose(lines);
                for frame in &mut across[..frames.len()] {
                    *damped = gains * *frame + poles * *damped;
                    *frame = *damped;
                }
                for (row, line) in rows.iter_mut().zip(f32x4::transpose(across)) {
                    row[column][start..start + 4].copy_from_slice(line.as_array());
                }
            }
            for ([low_cut, high_cut], input) in cuts.iter_mut().zip(&mut *input) {
                for sample in &mut input[frames.clone()] {
                    *sample = high_cut.low(high_factor, low_cut.high(low_factor, held(*sample)));
                }
            }
        }
        (self.damped, self.cuts) = (all_damped, cuts);
    }

    /// One channel through its pre-delay and its diffusers.
    #[inline(always)]
    fn diffused<const N: usize>(
        &mut self,
        channel: usize,
        count: usize,
        diffusion: &Frames<N>,
        gain: &Frames<N>,
        fade: Option<&Frames<N>>,
        sound: &mut Frames<N>,
    ) {
        let taps = self.pre_delay_tap.between().map(|[tap]| *tap);
        read(&self.pre_delay[channel], taps, fade, sound);
        let diffusers = self.diffusers[channel].iter_mut();
        for (ring, frames) in diffusers.zip(self.diffuser_frames[channel]) {
            let mut delayed = [0.0; N];
            read(ring, [frames; 2], None, &mut delayed);
            let kept = ring.next::<N>();
            for frame in 0..N {
                kept[frame] = sound[frame] + diffusion[frame] * delayed[frame];
                sound[frame] = delayed[frame] - diffusion[frame] * kept[frame];
            }
            ring.advance(count);
        }
        for (sound, gain) in sound.iter_mut().zip(gain) {
            *sound *= gain;
        }
    }

    /// Counts the frames in a row with nothing audible in the lines, of the `count` that were
    /// written last.
    fn listen(&mut self, count: usize) {
        for start in (0..count).step_by(RUN_FRAMES) {
            let length = RUN_FRAMES.min(count - start);
            let is_loud = self.lines.iter().any(|line| {
                let run = &line.last(count - start)[..length];
                run.iter()
                    .fold(false, |loud, sample| loud | (sample.abs() >= REST))
            });
            self.quiet_frames = if is_loud {
                0
            } else {
                self.quiet_frames.saturating_add(length)
            };
        }
    }
}

impl Processor for Reverb {
    type Update = ReverbState;

    fn ports(&self) -> Ports {
        Ports::new()
            .audio_input(Self::INPUT)
            .audio_output(Self::OUTPUT)
            .event_input(Self::AUTOMATION.port())
    }

    fn prepare(&mut self, config: &PrepareConfig) {
        self.allocate(config.sample_rate as f32);
    }

    fn update(&mut self, update: &mut ReverbState) {
        let targets = self.state.set_record(update, self.ramp_frames);
        self.aim(&targets);
    }

    fn process(&mut self, context: &mut ProcessContext<'_>) {
        if let Some(targets) = self.state.follow(context, self.ramp_frames) {
            self.aim(&targets);
        }
        let [left_in, right_in] = context.audio_inputs.get(Self::INPUT);
        let silent_input = all_zero(left_in) && all_zero(right_in);
        if silent_input && self.quiet_frames > self.rest_frames {
            // Nothing sounds and nothing is left in the lines: no glide can be heard, and the
            // output is already silent.
            self.snap();
            return;
        }
        let [left_out, right_out] = context.audio_outputs.get(Self::OUTPUT);
        let mut start = 0;
        while start < left_in.len() {
            let left = left_in.len() - start;
            let is_wide = left == MAX_BLOCK && self.shortest >= MAX_BLOCK && self.is_still();
            let count = if is_wide {
                MAX_BLOCK
            } else {
                left.min(RUN_FRAMES)
            };
            let run = start..start + count;
            let dry = [&left_in[run.clone()], &right_in[run.clone()]];
            let output = [&mut left_out[run.clone()], &mut right_out[run]];
            if is_wide {
                self.run::<MAX_BLOCK>(dry, output);
            } else {
                self.move_factors(count);
                self.run::<RUN_FRAMES>(dry, output);
            }
            start += count;
        }
        if !silent_input {
            self.quiet_frames = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every line is a prime number of frames, and no two are the same, at every size and rate.
    #[test]
    fn the_lines_are_different_primes() {
        assert_eq!(nearest_prime(1_800), 1_801);
        assert_eq!(nearest_prime(4), 3);
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            for size in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let lines = line_frames(size, rate);
                for (index, line) in lines.iter().enumerate() {
                    assert!((2..*line).all(|divisor| line % divisor != 0), "{line}");
                    assert!(!lines[index + 1..].contains(line), "{lines:?}");
                }
            }
        }
    }
}
