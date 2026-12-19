# Native Rust compatibility

The backend is the official `ta-lib = 0.8.4` crate. The public inventory, Python
signatures, defaults, input order, Struct fields, warmups and null masks stay at
the prior 201-function contract. Additional 0.8.4 indicators and MA types are a
separate API expansion.

Compatibility paths preserve RSI=0 on a constant prefix and after NaN poisoning,
STOCHRSI's legacy RSI dependency, extrema-index tie choices, selected window
recovery rules, PPO/PVO's former zero-window combine rule, and the previous
100000 period limits for PERCENTILE/PERCENTRANK/MAVP and generic MA smoothing.
CCI preserves the original summation order for high-offset data. EMA-derived functions use
legacy arithmetic for nonfinite, large-magnitude or long-period inputs; ADOSC
and CMOU retain legacy arithmetic throughout. The prefix before the first
trigger retains the normal arithmetic path so a later missing value cannot
change earlier results. The thresholds are empirical compatibility routing,
not a proof of equivalence for every Float64 input.

Finite floats may change in the last bits through arithmetic reordering; compare
at rtol/atol 1e-10 (use scale-sensitive absolute tolerance for tiny data). Keep
integer outputs, null masks and warmup positions exact. NaNs are values; nulls
mark missing observations and retain partition masking. Infinity is passed
through. Initial old/new infinity differences were found and fixed, and the
checked corpus includes both signs, leading/internal placement and MA types.
This coverage is not a general guarantee for arbitrary nonfinite inputs; explicitly
convert nonfinite values to null when they mean missing.

Users retain ordinary `.over(...)` on native Polars expressions. The supported
plugin callback receives one current partition and no group positions. Follow
the documented engine/ABI boundary before proposing transparent batching.
For performance claims, use the same CI job to rebuild the original and candidate
release wheels with identical runtime dependencies, alternate repeated processes,
check all timed outputs, and report raw distributions and uncertainty.
