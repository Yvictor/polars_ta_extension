//! 0.8.4 uses a rolling sum. Preserve the C 0.8.1 / Rust 0.8.3 physical
//! buffer order, including cancellation on high-offset prices.
use super::*;

/// Inputs are aligned and the caller has already applied the CCI lookback.
pub(super) fn call(input: &[&[f64]], period: i32, output: &mut [f64]) -> Result<OutRange, RetCode> {
    let begin = LEGACY.cci_lookback(period)?;
    let [high, low, close] = input else {
        return Err(RetCode::BadParam);
    };
    let count = high.len().saturating_sub(begin);
    if high.len() != low.len() || high.len() != close.len() || output.len() < count {
        return Err(RetCode::BadParam);
    }
    let prices = high
        .iter()
        .zip(*low)
        .zip(*close)
        .map(|((&h, &l), &c)| (h + l + c) / 3.);
    if begin == 13 {
        // The default window fits on the stack and has a fixed reduction size.
        calculate(prices, &mut [0.; 14], output);
    } else {
        calculate(prices, &mut vec![0.; begin + 1], output);
    }
    Ok(OutRange {
        beg_idx: begin,
        count,
    })
}

#[inline(always)]
fn calculate(mut prices: impl Iterator<Item = f64>, ring: &mut [f64], output: &mut [f64]) {
    let period = ring.len() as f64;
    let mut slot = ring.len() - 1;
    let mut prefix = 0.;
    for (value, price) in ring[..slot].iter_mut().zip(&mut prices) {
        *value = price;
        prefix += price;
    }
    for (out, price) in output.iter_mut().zip(prices) {
        ring[slot] = price;
        // Earlier slots haven't changed since the last wrap. Reuse only that
        // exact left-to-right partial sum, never subtract an outgoing price.
        prefix += price;
        let mean = ring[slot + 1..].iter().fold(prefix, |s, v| s + v) / period;
        let deviation = ring.iter().fold(0., |s, v| s + (v - mean).abs()) / period;
        let delta = price - mean;
        let tolerance = 1e-14 * mean.abs();
        let divisor = 0.015 * deviation;
        *out = if delta.abs() <= tolerance || deviation <= tolerance || divisor == 0. {
            0.
        } else {
            delta / divisor
        };
        slot += 1;
        if slot == ring.len() {
            slot = 0;
            prefix = 0.;
        }
    }
}
