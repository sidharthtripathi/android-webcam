#[derive(Clone, Copy, Debug)]
pub struct Framing {
    pub crop: [i32; 4],
    pub rotation: &'static str,
    pub flip: &'static str,
    pub fill: [i32; 4],
}

pub const COMMANDS: &str =
    "crop X Y WIDTH HEIGHT | rotate 0/90/180/270 | flip horizontal/vertical/both/off | fit | fill | reset | quit";

#[derive(Clone, Copy)]
pub struct Profile {
    source: [i32; 2],
    crop: [i32; 4],
    rotation: u16,
    flip: &'static str,
    fill: bool,
}

impl Profile {
    pub fn new([width, height]: [i32; 2]) -> Self {
        Self {
            source: [width, height],
            crop: [0, 0, width, height],
            rotation: 0,
            flip: "identity",
            fill: false,
        }
    }

    pub fn update(&mut self, input: &str) -> Result<Framing, &'static str> {
        let words: Vec<_> = input.split_whitespace().take(6).collect();
        match words.as_slice() {
            ["crop", x, y, w, h] => {
                let [x, y, w, h] = [x, y, w, h].map(|value| value.parse::<i32>().unwrap_or(-1));
                let [width, height] = self.source;
                if x < 0
                    || y < 0
                    || w < 2
                    || h < 2
                    || x.checked_add(w).map_or(true, |right| right > width)
                    || y.checked_add(h).map_or(true, |bottom| bottom > height)
                    || [x, y, w, h].iter().any(|value| value % 2 != 0)
                {
                    return Err(
                        "Use a crop inside the source with even coordinates and dimensions.",
                    );
                }
                self.crop = [x, y, w, h];
            }
            ["rotate", angle] => {
                self.rotation = match *angle {
                    "0" => 0,
                    "90" => 90,
                    "180" => 180,
                    "270" => 270,
                    _ => return Err("Choose a rotation of 0, 90, 180, or 270 degrees."),
                };
            }
            ["flip", axis] => {
                self.flip = match *axis {
                    "horizontal" => "horiz",
                    "vertical" => "vert",
                    "both" => "180",
                    "off" => "identity",
                    _ => return Err("Choose horizontal, vertical, both, or off."),
                };
            }
            ["fit"] => self.fill = false,
            ["fill"] => self.fill = true,
            ["reset"] => *self = Self::new(self.source),
            _ => return Err(COMMANDS),
        }
        Ok(self.framing())
    }

    fn framing(self) -> Framing {
        let [x, y, width, height] = self.crop;
        let [rotated_w, rotated_h] = match self.rotation {
            90 | 270 => [height, width],
            _ => [width, height],
        };
        let rotation = match self.rotation {
            90 => "90r",
            180 => "180",
            270 => "90l",
            _ => "identity",
        };
        let fill = if self.fill {
            centered_fill(rotated_w, rotated_h)
        } else {
            [0; 4]
        };
        Framing {
            crop: [
                x,
                self.source[0] - x - width,
                y,
                self.source[1] - y - height,
            ],
            rotation,
            flip: self.flip,
            fill,
        }
    }
}

fn centered_fill(width: i32, height: i32) -> [i32; 4] {
    let horizontal = width * 9 - height * 16;
    let (extra_width, extra_height) = if horizontal > 0 {
        (width - (height * 16 / 9).max(2) / 2 * 2, 0)
    } else {
        (0, height - (width * 9 / 16).max(2) / 2 * 2)
    };
    let left = extra_width / 4 * 2;
    let top = extra_height / 4 * 2;
    [left, extra_width - left, top, extra_height - top]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_chroma_alignment_and_source_bounds() {
        let mut profile = Profile::new([1920, 1080]);
        assert!(profile.update("crop 1 0 1920 1080").is_err());
        assert!(profile.update("crop 2 0 2147483646 1080").is_err());
        assert_eq!(
            profile.update("crop 10 12 1000 500").unwrap().crop,
            [10, 910, 12, 568]
        );
    }

    #[test]
    fn fill_uses_rotated_dimensions_and_reset_restores_fit() {
        let mut profile = Profile::new([1920, 1080]);
        profile.update("rotate 90").unwrap();
        let fill = profile.update("fill").unwrap();
        assert_eq!(fill.rotation, "90r");
        assert_eq!(fill.fill, [0, 0, 656, 658]);
        assert_eq!(profile.update("flip both").unwrap().flip, "180");
        let reset = profile.update("reset").unwrap();
        assert_eq!(reset.crop, [0; 4]);
        assert_eq!(reset.fill, [0; 4]);
        assert_eq!(reset.flip, "identity");
    }
}
