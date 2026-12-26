//! What a screen reader finds in all the situations that there are pictures of.

use super::{SHOTS, Shot, at_rest, looks, on_all_cores};
use oriel_ui::spoken::Spoken;

/// Nothing is looked at, so a few steps will do, with few pixels.
const STEP: f64 = 1.0;
const SCALE: f32 = 0.25;

/// Writes it down, for the situations whose names start like this.
pub fn all(name: &str) {
    let shots: Vec<&Shot> = shots().filter(|shot| shot.name.starts_with(name)).collect();
    for (shot, heard) in shots.iter().zip(on_all_cores(&shots, |shot| heard(shot))) {
        println!("{}\n{heard}", shot.name);
    }
}

fn shots() -> impl Iterator<Item = &'static Shot> {
    SHOTS.iter().chain(looks::LOOKS)
}

fn heard(shot: &Shot) -> Spoken {
    let (mut shell, state, _, now) = at_rest(shot, |state| state.screen.scale = SCALE, STEP);
    shell.spoken(&state, now).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_ui::spoken::Kind;
    use std::collections::HashSet;

    /// What is wrong with what is found somewhere.
    fn complaints(shot: &Shot) -> Vec<String> {
        let spoken = heard(shot);
        let mut known = HashSet::new();
        let mut found = Vec::new();
        let mut complain = |what: &str| found.push(format!("{}: {what}", shot.name));
        if spoken.parts.is_empty() {
            complain("there is nothing at all");
        }
        for part in &spoken.parts {
            let (kind, name) = (part.kind, part.name.trim());
            if kind == Kind::Heading {
                known.clear();
            }
            if name.is_empty() {
                complain(&format!("{kind:?} without a name at {:?}", part.area));
            }
            if part.keys && !known.insert((part.within, name, &part.more)) {
                complain(&format!("{name:?} is there twice"));
            }
        }
        found
    }

    #[test]
    fn everything_has_a_name_of_its_own() {
        let shots: Vec<&Shot> = shots().collect();
        let found = on_all_cores(&shots, |shot| complaints(shot)).concat();
        assert!(found.is_empty(), "{}", found.join("\n"));
    }
}
