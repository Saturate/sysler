use domain::ProjectId;

const HUES: [u16; 8] = [28, 218, 158, 262, 338, 190, 52, 100];
const SATURATION: f64 = 0.60;
const LIGHTNESS: f64 = 0.52;

pub fn colour_of(project: ProjectId) -> String {
    let sum = project
        .as_uuid()
        .to_string()
        .bytes()
        .fold(0_u32, |sum, byte| {
            sum.wrapping_mul(31).wrapping_add(byte.into())
        });
    let position = usize::try_from(sum).unwrap_or_default() % HUES.len();
    let [red, green, blue] = [0.0, 8.0, 4.0].map(|offset| channel(HUES[position], offset));
    format!("#{red:02X}{green:02X}{blue:02X}")
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a channel is between 0 and 255"
)]
fn channel(hue: u16, offset: f64) -> u8 {
    let place = (offset + f64::from(hue) / 30.0) % 12.0;
    let strength = SATURATION * LIGHTNESS.min(1.0 - LIGHTNESS);
    let level = LIGHTNESS - strength * (place - 3.0).min(9.0 - place).clamp(-1.0, 1.0);
    (level * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Example {
        project: ProjectId,
        hex: String,
    }

    #[test]
    fn a_project_has_the_colour_it_has_in_the_web_app() {
        let examples = include_str!("../../tests/project_colours.json");
        let examples: Vec<Example> = serde_json::from_str(examples).unwrap();
        assert_eq!(examples.len(), HUES.len());
        for Example { project, hex } in examples {
            assert_eq!(colour_of(project), hex);
        }
    }
}
