//! 0.8.4 caps generic MA periods at 10,000. The original public contract
//! allows 100,000. Only oversized smoothing windows need this path.
use super::*;
use FuncId::*;

fn mode(p: &Params, key: &str, default: i32) -> Result<MAType, RetCode> {
    MAType::try_from(int(p, key, default))
}

pub(super) fn lookback(id: FuncId, p: &Params) -> Option<Result<usize, RetCode>> {
    if !matches!(
        id,
        MA | BBANDS | APO | PPO | PVO | MACDEXT | STOCH | STOCHF | STOCHRSI | KDJ
    ) || !p
        .values()
        .any(|v| matches!(v, Param::Int(n) if *n > 10_000))
    {
        return None;
    }
    Some((|| {
        let fast = int(p, "fastperiod", 12);
        let slow = int(p, "slowperiod", 26);
        match id {
            MA => LEGACY.ma_lookback(int(p, "timeperiod", 30), mode(p, "matype", 0)?),
            BBANDS => LEGACY.bbands_lookback(
                int(p, "timeperiod", 20),
                real(p, "nbdevup", 2.),
                real(p, "nbdevdn", 2.),
                mode(p, "matype", 0)?,
            ),
            APO => LEGACY.apo_lookback(fast, slow, mode(p, "matype", 1)?),
            PPO => LEGACY.ppo_lookback(fast, slow, mode(p, "matype", 1)?),
            PVO => LEGACY.pvo_lookback(fast, slow, mode(p, "matype", 1)?),
            MACDEXT => LEGACY.macdext_lookback(
                fast,
                mode(p, "fastmatype", 0)?,
                slow,
                mode(p, "slowmatype", 0)?,
                int(p, "signalperiod", 9),
                mode(p, "signalmatype", 0)?,
            ),
            _ => Stochastic::new(id, p)?.lookback(),
        }
    })())
}

struct Stochastic {
    rsi: Option<i32>,
    raw: i32,
    k: (i32, MAType),
    d: (i32, MAType),
}

impl Stochastic {
    fn new(id: FuncId, p: &Params) -> Result<Self, RetCode> {
        let smoothing = |period, key| {
            let mut ma = mode(p, key, if id == KDJ { 13 } else { 0 })?;
            if id == KDJ && ma == MAType::DEFAULT {
                ma = MAType::RMA;
            }
            Ok((int(p, period, 3), ma))
        };
        let (k, d) = if matches!(id, STOCHF | STOCHRSI) {
            ((1, MAType::SMA), smoothing("fastd_period", "fastd_matype")?)
        } else {
            (
                smoothing("slowk_period", "slowk_matype")?,
                smoothing("slowd_period", "slowd_matype")?,
            )
        };
        Ok(Self {
            rsi: (id == STOCHRSI).then(|| int(p, "timeperiod", 14)),
            raw: int(p, "fastk_period", if id == KDJ { 9 } else { 5 }),
            k,
            d,
        })
    }

    fn lookback(&self) -> Result<usize, RetCode> {
        let rsi = self
            .rsi
            .map(|n| LEGACY.rsi_lookback(n))
            .transpose()?
            .unwrap_or(0);
        Ok(rsi
            + LEGACY.stochf_lookback(self.raw, 1, MAType::SMA)?
            + LEGACY.ma_lookback(self.k.0, self.k.1)?
            + LEGACY.ma_lookback(self.d.0, self.d.1)?)
    }

    fn run(
        &self,
        input: &[&[f64]],
        outputs: &mut [Output],
        offset: usize,
    ) -> Result<OutRange, RetCode> {
        let [Output::Real(k), Output::Real(d), rest @ ..] = outputs else {
            return Err(RetCode::BadParam);
        };
        let mut rsi;
        let (high, low, close) = if let Some(period) = self.rsi {
            rsi = vec![0.; input[0].len()];
            let range = LEGACY.rsi(0, rsi.len() - 1, input[0], period, &mut rsi)?;
            let series = &rsi[..range.count];
            (series, series, series)
        } else {
            (input[0], input[1], input[2])
        };
        // Ask the crate for unsmoothed %K, then compose the same two MA
        // stages with the original limits. Reuse the spare %D buffer for K.
        let mut raw = vec![0.; close.len()];
        let mut smooth = vec![0.; close.len()];
        let raw_range = LEGACY.stochf(
            0,
            close.len().checked_sub(1).ok_or(RetCode::BadParam)?,
            high,
            low,
            close,
            self.raw,
            1,
            MAType::SMA,
            &mut raw,
            &mut smooth,
        )?;
        let kr = LEGACY.ma(
            0,
            raw_range.count.checked_sub(1).ok_or(RetCode::BadParam)?,
            &raw,
            self.k.0,
            self.k.1,
            &mut smooth,
        )?;
        let dr = LEGACY.ma(
            0,
            kr.count.checked_sub(1).ok_or(RetCode::BadParam)?,
            &smooth,
            self.d.0,
            self.d.1,
            &mut d[offset..],
        )?;
        let begin = self.lookback()?;
        if dr.count != input[0].len().saturating_sub(begin) || dr.beg_idx + dr.count != kr.count {
            return Err(RetCode::InternalError);
        }
        let k = &mut k[offset..offset + dr.count];
        k.copy_from_slice(&smooth[dr.beg_idx..dr.beg_idx + dr.count]);
        if let [Output::Real(j)] = rest {
            for ((j, k), d) in j[offset..].iter_mut().zip(k).zip(&d[offset..]) {
                *j = 3.0 * *k - 2.0 * *d;
            }
        }
        Ok(OutRange {
            beg_idx: begin,
            count: dr.count,
        })
    }
}

pub(super) fn stochastic(
    id: FuncId,
    p: &Params,
    input: &[&[f64]],
    outputs: &mut [Output],
    offset: usize,
) -> Option<CompatCall> {
    let oversized = match id {
        STOCH | KDJ => int(p, "slowk_period", 3) > 10_000 || int(p, "slowd_period", 3) > 10_000,
        STOCHF | STOCHRSI => int(p, "fastd_period", 3) > 10_000,
        _ => false,
    };
    oversized.then(|| CompatCall {
        result: Stochastic::new(id, p).and_then(|s| s.run(input, outputs, offset)),
        restore_native_prefix: false,
    })
}
