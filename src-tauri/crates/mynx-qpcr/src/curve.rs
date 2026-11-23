//! Small, deterministic curve operations. Instrument files can contain
//! irregular temperature spacing, so derivatives always divide by ΔT.

use mynx_contracts::qpcr_run::{MeltPeak, MeltPoint};

pub fn analyze_melt_curve(points: &[(f64, f64)], min_height: f64) -> (Vec<MeltPoint>, Vec<MeltPeak>) {
    if points.is_empty() { return (Vec::new(), Vec::new()); }
    let mut smoothed = Vec::with_capacity(points.len());
    for index in 0..points.len() {
        let start = index.saturating_sub(1);
        let end = (index + 1).min(points.len() - 1);
        let count = (end - start + 1) as f64;
        smoothed.push(points[start..=end].iter().map(|(_, value)| *value).sum::<f64>() / count);
    }
    let mut derivative = vec![None; points.len()];
    for index in 1..points.len() {
        let dt = points[index].0 - points[index - 1].0;
        if dt.is_finite() && dt.abs() > f64::EPSILON { derivative[index] = Some(-(smoothed[index] - smoothed[index - 1]) / dt); }
    }
    let curve = points.iter().enumerate().map(|(index, (temp, rfu))| MeltPoint { temp_c: *temp, rfu: *rfu, derivative: derivative[index] }).collect::<Vec<_>>();
    let mut peaks = Vec::new();
    for index in 1..derivative.len().saturating_sub(1) {
        let Some(height) = derivative[index] else { continue; };
        if height >= min_height && derivative[index - 1].is_some_and(|value| height > value) && derivative[index + 1].is_some_and(|value| height >= value) {
            peaks.push(MeltPeak { temp_c: points[index].0, height, is_primary: false });
        }
    }
    if let Some(primary) = peaks.iter_mut().max_by(|a, b| a.height.total_cmp(&b.height)) { primary.is_primary = true; }
    (curve, peaks)
}

pub fn median(values: &mut Vec<f64>) -> Option<f64> {
    values.retain(|value| value.is_finite());
    if values.is_empty() { return None; }
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    Some(if values.len() % 2 == 0 { (values[middle - 1] + values[middle]) / 2.0 } else { values[middle] })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derivative_uses_irregular_temperature_spacing() {
        let (curve, peaks) = analyze_melt_curve(&[(80.0, 10.0), (81.0, 8.0), (83.0, 4.0)], 0.0);
        assert_eq!(curve.len(), 3);
        assert!(curve[1].derivative.expect("derivative") > 0.0);
        assert!(curve[2].derivative.expect("derivative") < curve[1].derivative.expect("derivative"));
        assert!(peaks.is_empty());
    }

    #[test]
    fn median_ignores_non_finite_values() {
        let mut values = vec![f64::NAN, 3.0, 1.0, 2.0];
        assert_eq!(median(&mut values), Some(2.0));
    }
}
