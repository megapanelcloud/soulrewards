//! `[firework] type:ball_large, colors:{FF0000;00FF00}, power:1` as entity data.

const SHAPES: [(&str, &str); 5] = [
    ("ball", "small_ball"),
    ("ball_large", "large_ball"),
    ("star", "star"),
    ("burst", "burst"),
    ("creeper", "creeper"),
];

/// A firework to launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Firework {
    shape: &'static str,
    colors: Vec<u32>,
    power: u8,
}

impl Firework {
    /// Reads the options; unknown or broken ones are an error.
    pub fn parse(text: &str) -> Result<Firework, String> {
        let mut out = Firework { shape: "small_ball", colors: vec![0x0000_00FF], power: 1 };
        for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (key, value) = part.split_once(':').ok_or_else(|| format!("`{part}` is not key:value"))?;
            let value = value.trim();
            match key.trim() {
                "type" => {
                    let found = SHAPES.iter().find(|(name, _)| name.eq_ignore_ascii_case(value));
                    out.shape = found.ok_or_else(|| format!("unknown firework type {value}"))?.1;
                }
                "power" => {
                    let power = value.parse::<u8>().ok().filter(|p| *p <= 3);
                    out.power = power.ok_or_else(|| format!("power must be 0 to 3, not {value}"))?;
                }
                "colors" => out.colors = colors(value)?,
                other => return Err(format!("unknown firework option {other}")),
            }
        }
        Ok(out)
    }

    /// Entity data for `/summon`: a rocket with this explosion that bursts after a moment.
    #[must_use]
    pub fn nbt(&self) -> String {
        let colors: Vec<String> = self.colors.iter().map(u32::to_string).collect();
        format!(
            "{{LifeTime:{},FireworksItem:{{id:\"minecraft:firework_rocket\",count:1,components:\
             {{\"minecraft:fireworks\":{{flight_duration:{},explosions:[{{shape:\"{}\",colors:[I;{}]}}]}}}}}}}}",
            10 + 8 * u32::from(self.power),
            self.power,
            self.shape,
            colors.join(",")
        )
    }
}

fn colors(value: &str) -> Result<Vec<u32>, String> {
    let list = value.strip_prefix('{').and_then(|v| v.strip_suffix('}')).unwrap_or(value);
    let read = |hex: &str| {
        u32::from_str_radix(hex.trim(), 16)
            .ok()
            .filter(|c| *c <= 0x00FF_FFFF)
            .ok_or_else(|| format!("`{hex}` is not a colour like FF8800"))
    };
    let colors: Vec<u32> = list.split(';').map(read).collect::<Result<_, _>>()?;
    if colors.len() > 8 {
        return Err("at most 8 colours".to_owned());
    }
    Ok(colors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_options_of_the_original_syntax() {
        let f = Firework::parse("type:ball_large, colors:{FF0000;00ff00}, power:2").unwrap();
        assert_eq!(f, Firework { shape: "large_ball", colors: vec![0xFF0000, 0x00FF00], power: 2 });
        assert!(f.nbt().contains("shape:\"large_ball\",colors:[I;16711680,65280]"));
        assert_eq!(Firework::parse("").unwrap().shape, "small_ball");
        for bad in ["type:square", "power:9", "colors:red", "size:3", "loud"] {
            assert!(Firework::parse(bad).is_err(), "{bad}");
        }
    }
}
