//! Something that moves while music is playing.

use crate::{Id, Ui};
use oriel_core::settings::Visualizer;
use oriel_draw::{Color, Paint, Path, Point, Rect};
use std::{f32::consts::PI, hash::Hash};

/// How high a part stands at some time, from 0 to 1. It looks like music, but
/// does not follow it: hearing what plays would need the right to record.
fn level(part: usize, time: f64) -> f32 {
    let part = part as f64;
    // Three speeds that do not repeat together soon.
    let wave = |speed: f64, apart: f64| 0.5 + 0.5 * (time * speed + part * apart).sin();
    (0.5 * wave(5.3, 1.9) + 0.32 * wave(8.9, 0.7) + 0.18 * wave(2.3, 2.9)) as f32
}

impl Ui<'_> {
    /// Draws music in one of several styles. `colors` go from left to right,
    /// and `rate` is how often it moves in a second.
    pub fn visualizer(
        &mut self,
        id: impl Hash,
        area: Rect,
        style: Visualizer,
        colors: &[Color],
        playing: bool,
        rate: u32,
    ) {
        if style == Visualizer::Off || colors.is_empty() {
            return;
        }
        let rate = f64::from(rate.max(1));
        let moves = playing && self.look.pace > 0.0;
        // Step by step, so that everything else in the frame is drawn as rarely.
        let step = (self.now() * rate).floor();
        if moves {
            self.redraw_at((step + 1.0) / rate, area);
        }
        let life = self.ease_from(Id::new(id), 0.0, if playing { 1.0 } else { 0.0 }, 0.4, area);
        let time = step / rate;
        let level = |part| 0.16 + 0.84 * life * level(part, time);
        let color = |part: usize, count: usize| {
            let at = part as f32 / (count.max(2) - 1) as f32 * (colors.len() - 1) as f32;
            let next = colors[(at.ceil() as usize).min(colors.len() - 1)];
            colors[at as usize].mix(next, at.fract())
        };
        match style {
            Visualizer::Off => {}
            Visualizer::Bars | Visualizer::Mirror => {
                let count = ((area.w / 4.4).round() as usize).clamp(3, 48);
                for (part, column) in area.columns(count, 1.9).enumerate() {
                    let height = (area.h * level(part)).max(column.w);
                    let place = if style == Visualizer::Bars {
                        Rect {
                            y: area.bottom() - height,
                            h: height,
                            ..column
                        }
                    } else {
                        column.centered(column.w, height)
                    };
                    self.canvas
                        .rounded(place, column.w / 2.0, color(part, count));
                }
            }
            Visualizer::Wave => {
                let time = time as f32;
                // Where there is room, others go along with it.
                let waves: u8 = if area.w > 60.0 { 3 } else { 1 };
                let turns = (area.w / 9.0).clamp(11.0, 24.0);
                let count = ((area.w / 3.0) as usize).max(4);
                for wave in (0..waves).map(f32::from) {
                    let points: Vec<_> = (0..=count)
                        .map(|part| {
                            let x = part as f32 / count as f32;
                            // Calm at both ends.
                            let calm = (x * PI).sin();
                            let loud = (time * 2.3 + x * 4.0 + wave * 1.7).sin();
                            let loud = 0.16 + 0.84 * life * (0.6 + 0.4 * loud);
                            let turn = time * (7.0 - wave) - x * (turns - wave * 3.0) + wave;
                            let swing = turn.sin() * calm * loud * area.h * 0.48;
                            Point::new(area.x + area.w * x, area.center().y - swing)
                        })
                        .collect();
                    let mut path = Path::new();
                    path.smooth_through(&points);
                    let paint = Paint::horizontal(area, colors);
                    self.faded(1.0 - 0.32 * wave, |ui| {
                        ui.canvas.stroke_path(&path, 1.8, paint);
                    });
                }
            }
            Visualizer::Dots => {
                let count = ((area.w / 6.0).round() as usize).clamp(3, 32);
                for (part, column) in area.columns(count, 0.0).enumerate() {
                    let radius = (column.w.min(area.h) / 2.0 - 0.4) * level(part).max(0.3);
                    self.canvas
                        .circle(column.center(), radius, color(part, count));
                }
            }
            Visualizer::Rings => {
                let largest = area.w.min(area.h) / 2.0;
                for ring in 0..3 {
                    // Rings grow from the middle and fade away.
                    let grown = ((time * 0.9 + f64::from(ring) / 3.0).fract()) as f32 * life;
                    let mut path = Path::new();
                    path.arc(area.center(), (largest * grown).max(1.0), 0.0, 1.0);
                    let color = color(ring as usize, 3).faded(1.0 - grown);
                    self.canvas.stroke_path(&path, 1.6, color);
                }
                let heart = largest * (0.2 + 0.25 * level(0));
                self.canvas.circle(area.center(), heart, color(0, 3));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

    #[test]
    fn levels_stay_between_nothing_and_everything() {
        let levels = || (0..2000).map(|i| level(i % 7, f64::from(i as u32) * 0.083));
        assert!(levels().all(|level| (0.0..=1.0).contains(&level)));
        assert!(levels().any(|level| level > 0.85) && levels().any(|level| level < 0.15));
    }

    #[test]
    fn it_moves_as_often_as_it_should_and_only_with_music() {
        let mut bench = Bench::new(30, 20);
        let area = Rect::new(0.0, 0.0, 30.0, 20.0);
        for style in Visualizer::ALL {
            let mut wakes = |playing| {
                for _ in 0..3 {
                    bench.now += 1.0;
                    bench.paint(|ui| {
                        ui.visualizer(style, area, *style, &[Color::WHITE], playing, 10);
                    });
                }
                bench
                    .memory
                    .wakes
                    .iter()
                    .map(|(time, _)| time - bench.now)
                    .reduce(f64::min)
            };
            let next = wakes(true);
            if *style == Visualizer::Off {
                assert_eq!(next, None);
            } else {
                assert!(
                    next.is_some_and(|next| next > 0.0 && next <= 0.1001),
                    "{next:?}"
                );
            }
            assert_eq!(wakes(false), None, "{style:?} rests without music");
        }
    }
}
