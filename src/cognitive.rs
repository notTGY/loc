//! Relative cognitive-load scoring from the repository's code-line distribution.

use serde::Serialize;

/// Files with fewer than this many code lines always score `1`.
pub const SMALL_FILE_CODE_LINES: u64 = 30;

/// Files with fewer than this many code lines score at most `2`.
pub const MEDIUM_FILE_CODE_LINES: u64 = 80;

/// Summary of per-file `code` line counts across the scanned repository.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Distribution {
    pub min: u64,
    pub median: f64,
    pub p60: u64,
    pub p85: u64,
    pub max: u64,
    pub mean: f64,
}

impl Default for Distribution {
    fn default() -> Self {
        Self {
            min: 0,
            median: 0.0,
            p60: 0,
            p85: 0,
            max: 0,
            mean: 0.0,
        }
    }
}

/// Compute distribution stats and a `{1,2,3}` score for each file.
///
/// Scores are relative percentile buckets of the repository's own `code`-line
/// counts:
/// - `1`: at or below the 60th percentile
/// - `2`: above p60 and at or below the 85th percentile
/// - `3`: above the 85th percentile
///
/// Small-file floors keep tiny repositories honest:
/// - fewer than [`SMALL_FILE_CODE_LINES`] code lines → always `1`
/// - fewer than [`MEDIUM_FILE_CODE_LINES`] code lines → at most `2`
pub fn score_files(code_counts: &[u64]) -> (Distribution, Vec<u8>) {
    let distribution = distribution(code_counts);
    if code_counts.is_empty() {
        return (distribution, Vec::new());
    }

    let mut sorted = code_counts.to_vec();
    sorted.sort_unstable();
    let p60 = percentile_f64(&sorted, 60.0).unwrap_or(0.0);
    let p85 = percentile_f64(&sorted, 85.0).unwrap_or(0.0);
    let scores = code_counts
        .iter()
        .map(|&code| score_one(code, p60, p85))
        .collect();
    (distribution, scores)
}

/// Score a single file against precomputed percentile cutovers.
pub fn score_one(code: u64, p60: f64, p85: f64) -> u8 {
    if code < SMALL_FILE_CODE_LINES {
        return 1;
    }

    let value = code as f64;
    let raw = if value <= p60 {
        1
    } else if value <= p85 {
        2
    } else {
        3
    };

    if code < MEDIUM_FILE_CODE_LINES {
        raw.min(2)
    } else {
        raw
    }
}

/// Build the repository code-line distribution.
pub fn distribution(code_counts: &[u64]) -> Distribution {
    if code_counts.is_empty() {
        return Distribution::default();
    }

    let mut sorted = code_counts.to_vec();
    sorted.sort_unstable();

    let sum: u64 = sorted.iter().sum();
    let n = sorted.len();

    Distribution {
        min: sorted[0],
        median: median(&sorted),
        p60: percentile_f64(&sorted, 60.0).unwrap_or(0.0).round() as u64,
        p85: percentile_f64(&sorted, 85.0).unwrap_or(0.0).round() as u64,
        max: sorted[n - 1],
        mean: sum as f64 / n as f64,
    }
}

/// Linear-interpolation percentile on an ascending slice.
///
/// Returns `None` when `sorted` is empty so callers never index off the end.
pub fn percentile_f64(sorted: &[u64], pct: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let n = sorted.len();
    if n == 1 {
        return Some(sorted[0] as f64);
    }
    let pos = (pct / 100.0) * (n as f64 - 1.0);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    if lo == hi {
        Some(sorted[lo] as f64)
    } else {
        let weight = pos - lo as f64;
        Some(sorted[lo] as f64 * (1.0 - weight) + sorted[hi] as f64 * weight)
    }
}

fn median(sorted: &[u64]) -> f64 {
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2] as f64
    } else {
        (sorted[n / 2 - 1] as f64 + sorted[n / 2] as f64) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_repo_uses_percentile_buckets() {
        // 10 files: 40, 50, ..., 130. All above the small-file floor.
        let counts: Vec<u64> = (4..=13).map(|n| n * 10).collect();
        let (dist, scores) = score_files(&counts);

        assert_eq!(dist.min, 40);
        assert_eq!(dist.max, 130);
        let mut sorted = counts.clone();
        sorted.sort_unstable();
        assert_eq!(
            dist.p60,
            percentile_f64(&sorted, 60.0).unwrap().round() as u64
        );
        assert_eq!(
            dist.p85,
            percentile_f64(&sorted, 85.0).unwrap().round() as u64
        );

        // Bottom files at or below p60 score 1; top files above p85 score 3
        // once they also clear the 80-line cap (90+).
        assert_eq!(scores[0], 1); // 40 <= p60
        assert_eq!(*scores.last().unwrap(), 3); // 130 > p85 and >= 80
        assert!(scores.iter().all(|s| (1..=3).contains(s)));
    }

    #[test]
    fn small_repo_floor_keeps_tiny_files_at_one() {
        let counts = [5, 10, 15, 20, 25];
        let (_dist, scores) = score_files(&counts);
        assert!(scores.iter().all(|&s| s == 1));
    }

    #[test]
    fn medium_files_are_capped_at_two() {
        // One large hotspot plus several mid-size files. A 50-line file may sit
        // above p85 in a tiny repo, but the 80-line cap keeps it at 2.
        let counts = [10, 12, 14, 50, 200];
        let (_dist, scores) = score_files(&counts);
        assert_eq!(scores[0], 1);
        assert_eq!(scores[1], 1);
        assert_eq!(scores[2], 1);
        assert_eq!(scores[3], 2); // 50 >= 30 and < 80, cannot be 3
        assert_eq!(scores[4], 3);
    }

    #[test]
    fn empty_distribution_is_zeroed() {
        let (dist, scores) = score_files(&[]);
        assert_eq!(dist, Distribution::default());
        assert!(scores.is_empty());
    }

    #[test]
    fn files_under_thirty_code_lines_are_always_one() {
        assert_eq!(score_one(0, 0.0, 0.0), 1);
        assert_eq!(score_one(29, 0.0, 0.0), 1);
        assert_eq!(score_one(30, 10.0, 20.0), 2);
    }

    #[test]
    fn percentile_on_empty_slice_is_none() {
        assert_eq!(percentile_f64(&[], 60.0), None);
    }
}
