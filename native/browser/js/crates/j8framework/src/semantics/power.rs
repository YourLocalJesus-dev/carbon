//! `x` to the power of `y` for numbers, as `2^(y * log2 x)`. The logarithm has some 15 bits more than a number, in a second one, so that what is left of an error
//! is hardly more than that of rounding the result once.

/// Pieces of the range that a number without its exponent is in, and of that between two powers of two.
const PIECES: usize = 128;
/// The bits of the least of these numbers, so that 1 is well inside a piece.
const FIRST: u64 = 0x3FE6_9555_0000_0000;

/// A number and what it lacks.
type Pair = [f64; 2];

const fn sum(a: f64, b: f64) -> Pair {
    let s = a + b;
    let t = s - a;
    [s, (a - (s - t)) + (b - t)]
}

/// The upper half of its digits, so that the product of two of these is exact.
const fn upper(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & (u64::MAX << 27))
}

const fn product(a: f64, b: f64) -> Pair {
    let (p, high, there) = (a * b, upper(a), upper(b));
    let (low, rest) = (a - high, b - there);
    [p, (((high * there - p) + high * rest) + low * there) + low * rest]
}

const fn add(a: Pair, b: Pair) -> Pair {
    let s = sum(a[0], b[0]);
    sum(s[0], s[1] + a[1] + b[1])
}

const fn times(a: Pair, b: Pair) -> Pair {
    let p = product(a[0], b[0]);
    sum(p[0], p[1] + (a[0] * b[1] + a[1] * b[0]))
}

const fn over(a: Pair, b: Pair) -> Pair {
    let first = a[0] / b[0];
    let rest = add(a, times(b, [-first, 0.0]));
    let second = rest[0] / b[0];
    let rest = add(rest, times(b, [-second, 0.0]));
    add([first, 0.0], sum(second, rest[0] / b[0]))
}

/// The natural logarithm of a number near 1.
const fn near_log(x: Pair) -> Pair {
    let part = over(add(x, [-1.0, 0.0]), add(x, [1.0, 0.0]));
    let square = times(part, part);
    let (mut power, mut all, mut n) = (part, part, 3);
    while n < 60 {
        power = times(power, square);
        all = add(all, over(power, [n as f64, 0.0]));
        n += 2;
    }
    [2.0 * all[0], 2.0 * all[1]]
}

const LN2: Pair = {
    let half = near_log(over([4.0, 0.0], [3.0, 0.0]));
    add(half, near_log([1.5, 0.0]))
};
const PER_LN2: Pair = over([1.0, 0.0], LN2);

/// For each piece a number of few digits near one over it, and minus the logarithm of that to base 2: first as many digits as leave room for an exponent.
static LOGS: [[f64; 3]; PIECES] = {
    let mut all = [[0.0; 3]; PIECES];
    let mut i = 0;
    while i < PIECES {
        let bits = FIRST + ((i as u64) << 45);
        let middle = f64::from_bits(bits + (1 << 44));
        let near = ((512.0 / middle + 0.5) as i64) as f64 / 512.0;
        // Where the logarithm goes through zero, nothing may be taken away from it.
        let near = if f64::from_bits(bits) <= 1.0 && f64::from_bits(bits + (1 << 45)) > 1.0 { 1.0 } else { near };
        let log = times(near_log([near, 0.0]), PER_LN2);
        let scale = (1u64 << 42) as f64;
        let high = -((log[0] * scale) as i64 as f64 / scale);
        let rest = add([-log[0], -log[1]], [-high, 0.0]);
        all[i] = [near, high, rest[0]];
        i += 1;
    }
    all
};

/// 2 to the power of `i / PIECES`, and by which part of itself it is too small.
static POWERS: [Pair; PIECES] = {
    let mut all = [[0.0; 2]; PIECES];
    let mut i = 0;
    while i < PIECES {
        let x = times(LN2, [i as f64 / PIECES as f64, 0.0]);
        let (mut term, mut whole, mut n) = ([1.0, 0.0], [1.0, 0.0], 1);
        while n < 30 {
            term = over(times(term, x), [n as f64, 0.0]);
            whole = add(whole, term);
            n += 1;
        }
        all[i] = [whole[0], whole[1] / whole[0]];
        i += 1;
    }
    all
};

/// What is left of `(2^r - 1) / r` for small `r`: the logarithm of 2 to the power of `n` over the factorial of `n`.
const TERMS: [f64; 5] = {
    let (l, mut all, mut i) = (LN2[0], [LN2[0]; 5], 1);
    while i < 5 {
        all[i] = all[i - 1] * l / (i + 1) as f64;
        i += 1;
    }
    all
};

/// `x` to the power of `y` where both are ordinary and the result is too. None for all others.
#[inline]
#[expect(clippy::many_single_char_names, clippy::cast_possible_truncation, clippy::cast_precision_loss, reason = "as in the formulas")]
pub(super) fn power(x: f64, y: f64) -> Option<f64> {
    let bits = x.to_bits();
    // Neither below zero nor without an exponent, infinite or no number.
    if bits.wrapping_sub(1 << 52) >= (0x7FF << 52) - (1 << 52) {
        return None;
    }
    let from = bits.wrapping_sub(FIRST);
    let exponent = from.cast_signed() >> 52;
    let z = f64::from_bits(bits.wrapping_sub(from & (0xFFF << 52)));
    let [near, log, rest] = LOGS[(from >> 45) as usize % PIECES];
    // `z * near` is `1 + r`, exactly.
    let high = f64::from_bits(z.to_bits() & (u64::MAX << 32));
    let (r_high, r_low) = (high * near - 1.0, (z - high) * near);
    let r = r_high + r_low;
    let r_rest = r_low - (r - r_high);
    // The natural logarithm of that.
    let first = upper(r);
    let low = r - first;
    let half = 0.5 * first * first;
    let a = first - half;
    let tail = 1.0 / 3.0 + r * (-0.25 + r * (0.2 + r * (-1.0 / 6.0 + r * (1.0 / 7.0 + r * (-0.125 + r * (1.0 / 9.0 + r * -0.1))))));
    let b = ((first - a) - half) + (low + r_rest) - 0.5 * low * (r + first) + r * r * r * tail;
    let ln = a + b;
    let ln_rest = b - (ln - a);
    // To base 2, and with what the piece and the exponent add.
    const PER_HIGH: f64 = upper(PER_LN2[0]);
    const PER_LOW: f64 = (PER_LN2[0] - PER_HIGH) + PER_LN2[1];
    let first = upper(ln);
    let u = first * PER_HIGH;
    let u_rest = first * PER_LOW + ((ln - first) + ln_rest) * PER_LN2[0];
    let [high, low] = sum(exponent as f64 + log, u);
    let low = low + (rest + u_rest);
    let log = high + low;
    let log_rest = low - (log - high);
    let [p, p_rest] = product(y, log);
    // Also none if it is no number.
    if !(p.abs() < 1020.0) {
        return None;
    }
    let p_rest = p_rest + y * log_rest;
    const TO_PIECE: f64 = 6_755_399_441_055_744.0 / PIECES as f64;
    let moved = p + TO_PIECE;
    let r = (p - (moved - TO_PIECE)) + p_rest;
    let piece = moved.to_bits();
    let [there, lacks] = POWERS[piece as usize % PIECES];
    let there = f64::from_bits(there.to_bits().wrapping_add((piece >> 7) << 52));
    let [c1, c2, c3, c4, c5] = TERMS;
    Some(there + there * (lacks + r * (c1 + r * (c2 + r * (c3 + r * (c4 + r * c5))))))
}
