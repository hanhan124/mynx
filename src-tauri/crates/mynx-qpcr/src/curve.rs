//! Curve operations shared by the import adapters and QC.

use mynx_contracts::qpcr_run::{DerivativePoint, MeltPeak, MeltPoint};

pub fn analyze_melt_curve(
    points: &[(f64, f64)],
    min_height: f64,
) -> (Vec<MeltPoint>, Vec<MeltPeak>) {
    let mut ordered = points
        .iter()
        .copied()
        .filter(|(temperature, rfu)| temperature.is_finite() && rfu.is_finite())
        .collect::<Vec<_>>();
    ordered.sort_by(|left, right| left.0.total_cmp(&right.0));
    // Blend each interior value with its linear interpolation from neighbouring
    // temperatures. Linear ramps remain linear even with uneven spacing.
    let mut smoothed = ordered.iter().map(|(_, rfu)| *rfu).collect::<Vec<_>>();
    for (index, window) in ordered.windows(3).enumerate() {
        let [(left_temp, left), (temp, current), (right_temp, right)] = window else {
            continue;
        };
        if left_temp < temp && temp < right_temp {
            let interpolated =
                left + (right - left) * (temp - left_temp) / (right_temp - left_temp);
            smoothed[index + 1] = 0.5 * current + 0.5 * interpolated;
        }
    }
    let mut curve = Vec::with_capacity(ordered.len());
    for (index, (temp_c, rfu)) in ordered.iter().copied().enumerate() {
        let left = index.saturating_sub(1);
        let right = (index + 1).min(ordered.len() - 1);
        let interval = ordered[right].0 - ordered[left].0;
        let derivative = (interval > 0.0)
            .then(|| (smoothed[left] - smoothed[right]) / interval)
            .filter(|value| value.is_finite());
        curve.push(MeltPoint {
            temp_c,
            rfu,
            derivative,
        });
    }
    let derivative = curve
        .iter()
        .filter_map(|point| {
            Some(DerivativePoint {
                temp_c: point.temp_c,
                derivative: point.derivative?,
            })
        })
        .collect::<Vec<_>>();
    let peaks = detect_melt_peaks(&derivative, min_height);
    (curve, peaks)
}

pub fn detect_melt_peaks(points: &[DerivativePoint], min_height: f64) -> Vec<MeltPeak> {
    let mut candidates = Vec::new();
    let highest = points
        .iter()
        .map(|point| point.derivative)
        .fold(0.0, f64::max);
    let height_limit = min_height.max(highest * 0.15);
    for (index, window) in points.windows(3).enumerate() {
        let [left, center, right] = window else {
            continue;
        };
        let height = center.derivative;
        if height > 0.0
            && height >= height_limit
            && height > left.derivative
            && height >= right.derivative
        {
            candidates.push((
                index + 1,
                MeltPeak {
                    temp_c: center.temp_c,
                    height,
                    is_primary: false,
                },
            ));
        }
    }
    candidates.sort_by(|left, right| right.1.height.total_cmp(&left.1.height));
    let mut selected: Vec<(usize, MeltPeak)> = Vec::new();
    for (index, mut peak) in candidates {
        let distinct = selected.iter().all(|(other_index, other)| {
            let valley = points[index.min(*other_index)..=index.max(*other_index)]
                .iter()
                .map(|point| point.derivative)
                .fold(f64::INFINITY, f64::min);
            (other.temp_c - peak.temp_c).abs() >= 0.35 && peak.height - valley >= highest * 0.05
        });
        if distinct {
            peak.is_primary = selected.is_empty();
            selected.push((index, peak));
        }
    }
    selected.sort_by_key(|(index, _)| *index);
    selected.into_iter().map(|(_, peak)| peak).collect()
}

pub fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    Some(if values.len() % 2 == 0 {
        (values[middle - 1] + values[middle]) / 2.0
    } else {
        values[middle]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uneven_spacing_preserves_linear_temperature_ramp() {
        let (curve, peaks) = analyze_melt_curve(&[(83.0, 4.0), (80.0, 10.0), (81.0, 8.0)], 0.0);
        assert!(curve.iter().all(|point| point.derivative == Some(2.0)));
        assert!(peaks.is_empty());
    }

    #[test]
    fn separate_peaks_survive_and_small_shoulders_do_not() {
        let points = [0., 10., 0., 1., 0., 5., 0.]
            .into_iter()
            .enumerate()
            .map(|(index, derivative)| DerivativePoint {
                temp_c: 80.0 + index as f64,
                derivative,
            })
            .collect::<Vec<_>>();
        let peaks = detect_melt_peaks(&points, 0.0);
        assert_eq!(peaks.len(), 2);
        assert!(peaks[0].is_primary);
        assert_eq!(peaks[1].temp_c, 85.0);
    }
}
