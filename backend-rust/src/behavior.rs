//! 拖动行为评分：0-100，低于阈值拒绝。口径与 backend-go/behavior.go 一致。

use crate::types::{BehaviorSignals, TrailPoint};

#[derive(Clone, Copy, Debug)]
pub struct BehaviorConfig {
    pub enabled: bool,
    pub min_score: i32,
    /// 键盘操作默认不评分；置 true 后也参与评分。
    pub strict_keyboard: bool,
}

impl Default for BehaviorConfig {
    fn default() -> Self {
        BehaviorConfig { enabled: true, min_score: 45, strict_keyboard: false }
    }
}

pub fn score_behavior(cfg: &BehaviorConfig, trail: &[TrailPoint], sig: Option<&BehaviorSignals>) -> (i32, Vec<String>) {
    if !cfg.enabled {
        return (100, Vec::new());
    }
    if let Some(s) = sig {
        if s.keyboard && !cfg.strict_keyboard {
            return (100, vec!["keyboard_bypass".into()]);
        }
    }

    let mut score = 100.0f64;
    let mut untrusted = false;
    let mut notes: Vec<String> = Vec::new();
    let penalty = |v: f64, why: &str, score: &mut f64, notes: &mut Vec<String>| {
        *score -= v;
        notes.push(why.into());
    };
    let bonus = |v: f64, why: &str, score: &mut f64, notes: &mut Vec<String>| {
        *score += v;
        notes.push(format!("+{}", why));
    };

    let n = trail.len();
    if n < 3 {
        return (0, vec!["too_few_points".into()]);
    }
    let (first, last) = (&trail[0], &trail[n - 1]);
    let dur = (last.t - first.t) as f64;
    if dur <= 0.0 {
        return (0, vec!["zero_duration".into()]);
    }

    let mut sum_speed = 0.0;
    let mut sum_speed2 = 0.0;
    let mut max_speed = 0.0;
    let mut peak_idx = 0usize;
    let mut prev_sign = 0i32;
    let mut accel_turns = 0;
    let mut sum_dt = 0.0;
    let mut sum_dt2 = 0.0;
    let mut pauses = 0;
    for i in 1..n {
        let mut dt = (trail[i].t - trail[i - 1].t) as f64;
        if dt <= 0.0 {
            dt = 1.0;
        }
        let d = ((trail[i].x - trail[i - 1].x).powi(2) + (trail[i].y - trail[i - 1].y).powi(2)).sqrt();
        let v = d / dt;
        sum_speed += v;
        sum_speed2 += v * v;
        if v > max_speed {
            max_speed = v;
            peak_idx = i;
        }
        if dt > 120.0 {
            pauses += 1;
        }
        sum_dt += dt;
        sum_dt2 += dt * dt;
        if i >= 3 {
            let dt1 = (trail[i - 1].t - trail[i - 2].t).max(1) as f64;
            let dv1 = ((trail[i - 1].x - trail[i - 2].x).powi(2) + (trail[i - 1].y - trail[i - 2].y).powi(2)).sqrt() / dt1;
            let sign = if v > dv1 * 1.15 {
                1
            } else if v < dv1 * 0.85 {
                -1
            } else {
                0
            };
            if sign != 0 && prev_sign != 0 && sign != prev_sign {
                accel_turns += 1;
            }
            if sign != 0 {
                prev_sign = sign;
            }
        }
    }
    let mean_speed = sum_speed / (n - 1) as f64;
    let var_speed = sum_speed2 / (n - 1) as f64 - mean_speed * mean_speed;
    let speed_cv = if mean_speed > 0.0 && var_speed > 0.0 { var_speed.sqrt() / mean_speed } else { 0.0 };
    let mean_dt = sum_dt / (n - 1) as f64;
    let var_dt = sum_dt2 / (n - 1) as f64 - mean_dt * mean_dt;
    let dt_cv = if mean_dt > 0.0 && var_dt > 0.0 { var_dt.sqrt() / mean_dt } else { 0.0 };

    let mut sum_y = 0.0;
    let mut sum_y2 = 0.0;
    let mut deviation = 0.0f64;
    let line_dx = last.x - first.x;
    for p in trail {
        sum_y += p.y;
        sum_y2 += p.y * p.y;
        if line_dx != 0.0 {
            let expected = first.y + (p.x - first.x) / line_dx * (last.y - first.y);
            deviation = deviation.max((p.y - expected).abs());
        }
    }
    let mean_y = sum_y / n as f64;
    let var_y = sum_y2 / n as f64 - mean_y * mean_y;
    let y_std = if var_y > 0.0 { var_y.sqrt() } else { 0.0 };
    let max_x = trail.iter().map(|p| p.x).fold(first.x, f64::max);
    let overshoot = max_x - last.x;
    let peak_ratio = peak_idx as f64 / (n - 1) as f64;

    match sig {
        None => penalty(35.0, "missing_signals", &mut score, &mut notes),
        Some(s) => {
            if s.events == 0 {
                penalty(25.0, "no_pointer_events", &mut score, &mut notes);
            }
            if s.events > 0 && s.trusted < s.events {
                penalty(30.0, "untrusted_events", &mut score, &mut notes);
                untrusted = true;
            }
            if s.pointer_type.is_empty() {
                penalty(8.0, "no_pointer_type", &mut score, &mut notes);
            }
            if s.coalesced == 0 && s.pointer_type == "mouse" {
                penalty(4.0, "no_coalesced_events", &mut score, &mut notes);
            }
            if s.pointer_type == "touch" || s.pointer_type == "pen" {
                bonus(2.0, "touch_or_pen", &mut score, &mut notes);
            }
            if s.events >= 10 && s.trusted == s.events {
                bonus(6.0, "trusted_events", &mut score, &mut notes);
            }
            if s.coalesced > s.events {
                bonus(3.0, "high_frequency_sampling", &mut score, &mut notes);
            }
        }
    }

    if n < 12 {
        penalty(12.0, "few_samples", &mut score, &mut notes);
    }
    if dur < 200.0 {
        penalty(15.0, "too_fast", &mut score, &mut notes);
    }
    if dur > 8000.0 {
        penalty(10.0, "too_slow", &mut score, &mut notes);
    }
    if dt_cv < 0.06 {
        penalty(15.0, "uniform_timing", &mut score, &mut notes);
    }
    if speed_cv < 0.10 {
        penalty(18.0, "constant_speed", &mut score, &mut notes);
    }
    if accel_turns == 0 {
        penalty(8.0, "no_acceleration_turns", &mut score, &mut notes);
    }
    if y_std < 0.08 {
        penalty(10.0, "perfectly_flat", &mut score, &mut notes);
    }
    if pauses == 0 && dur > 500.0 {
        penalty(6.0, "no_pauses", &mut score, &mut notes);
    }
    if deviation < 0.05 && y_std < 0.2 {
        penalty(5.0, "perfectly_straight", &mut score, &mut notes);
    }
    if overshoot <= 0.0 && dur < 700.0 {
        penalty(4.0, "no_overshoot", &mut score, &mut notes);
    }
    if peak_ratio < 0.05 || peak_ratio > 0.95 {
        penalty(5.0, "unnatural_peak", &mut score, &mut notes);
    }
    if y_std > 0.3 && y_std < 8.0 {
        bonus(4.0, "vertical_jitter", &mut score, &mut notes);
    }
    if overshoot > 0.5 && overshoot < 15.0 {
        bonus(6.0, "human_overshoot", &mut score, &mut notes);
    }
    if speed_cv > 0.25 {
        bonus(5.0, "speed_variation", &mut score, &mut notes);
    }
    if pauses >= 1 {
        bonus(4.0, "has_pause", &mut score, &mut notes);
    }

    if untrusted && score > 35.0 {
        score = 35.0;
        notes.push("untrusted_cap".into());
    }
    (score.clamp(0.0, 100.0).round() as i32, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn human_trail(end_x: f64) -> Vec<TrailPoint> {
        let mut pts = Vec::new();
        let mut t = 0i64;
        let n = 40;
        for i in 0..n {
            let p = i as f64 / (n - 1) as f64;
            let ease = p * p * (3.0 - 2.0 * p);
            let x = end_x * ease + if i == n - 2 { 3.0 } else { 0.0 };
            let y = (i as f64 * 0.7).sin() * 1.4;
            pts.push(TrailPoint { t, x, y, p: 0.5 });
            t += 14 + (i % 5) as i64 * 6 + if i == 20 { 150 } else { 0 };
        }
        let last = pts.last_mut().unwrap();
        last.x = end_x;
        pts
    }

    #[test]
    fn human_passes_robot_fails() {
        let cfg = BehaviorConfig::default();
        let trail = human_trail(180.0);
        let sig = BehaviorSignals {
            pointer_type: "mouse".into(),
            events: trail.len() as i64,
            trusted: trail.len() as i64,
            coalesced: trail.len() as i64 + 8,
            keyboard: false,
        };
        let (score, _) = score_behavior(&cfg, &trail, Some(&sig));
        assert!(score >= 45, "human score {}", score);

        let robot: Vec<TrailPoint> = (0..30)
            .map(|i| TrailPoint { t: i * 6, x: i as f64 * 6.0, y: 0.0, p: 0.0 })
            .collect();
        let (score2, notes) = score_behavior(&cfg, &robot, Some(&sig));
        assert!(score2 < 45, "robot score {} notes {:?}", score2, notes);
    }
}