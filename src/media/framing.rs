#[derive(Clone, Copy, Debug)]
pub struct Framing {
    pub crop: [i32; 4],
    pub rotation: &'static str,
    pub flip: &'static str,
    pub fill: [i32; 4],
}

#[derive(Clone, Copy)]
pub enum Rotation {
    None,
    Clockwise,
    HalfTurn,
    Counterclockwise,
}

#[derive(Clone, Copy)]
pub enum Flip {
    None,
    Horizontal,
    Vertical,
    Both,
}

#[derive(Clone, Copy)]
pub enum Update {
    Crop([i32; 4]),
    Rotate(Rotation),
    Flip(Flip),
    Fill(bool),
    Reset,
}

#[derive(Clone, Copy)]
pub struct Profile {
    source: [i32; 2],
    crop: [i32; 4],
    rotation: Rotation,
    flip: Flip,
    fill: bool,
}

impl Profile {
    pub fn new([width, height]: [i32; 2]) -> Self {
        Self {
            source: [width, height],
            crop: [0, 0, width, height],
            rotation: Rotation::None,
            flip: Flip::None,
            fill: false,
        }
    }

    pub fn update(&mut self, update: Update) -> Result<Framing, &'static str> {
        match update {
            Update::Crop(crop @ [x, y, w, h]) => {
                let [width, height] = self.source;
                if x < 0
                    || y < 0
                    || w < 2
                    || h < 2
                    || x.checked_add(w).map_or(true, |right| right > width)
                    || y.checked_add(h).map_or(true, |bottom| bottom > height)
                    || crop.iter().any(|value| value % 2 != 0)
                {
                    return Err(
                        "Use a crop inside the source with even coordinates and dimensions.",
                    );
                }
                self.crop = crop;
            }
            Update::Rotate(rotation) => self.rotation = rotation,
            Update::Flip(flip) => self.flip = flip,
            Update::Fill(fill) => self.fill = fill,
            Update::Reset => *self = Self::new(self.source),
        }
        Ok(self.framing())
    }

    fn framing(self) -> Framing {
        let [x, y, width, height] = self.crop;
        let [rotated_w, rotated_h] = match self.rotation {
            Rotation::Clockwise | Rotation::Counterclockwise => [height, width],
            _ => [width, height],
        };
        let rotation = match self.rotation {
            Rotation::Clockwise => "90r",
            Rotation::HalfTurn => "180",
            Rotation::Counterclockwise => "90l",
            Rotation::None => "identity",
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
            flip: match self.flip {
                Flip::None => "identity",
                Flip::Horizontal => "horiz",
                Flip::Vertical => "vert",
                Flip::Both => "180",
            },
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
        assert!(profile.update(Update::Crop([1, 0, 1920, 1080])).is_err());
        assert!(profile
            .update(Update::Crop([2, 0, 2147483646, 1080]))
            .is_err());
        assert_eq!(
            profile
                .update(Update::Crop([10, 12, 1000, 500]))
                .unwrap()
                .crop,
            [10, 910, 12, 568]
        );
    }

    #[test]
    fn fill_uses_rotated_dimensions_and_reset_restores_fit() {
        let mut profile = Profile::new([1920, 1080]);
        profile.update(Update::Rotate(Rotation::Clockwise)).unwrap();
        let fill = profile.update(Update::Fill(true)).unwrap();
        assert_eq!(fill.rotation, "90r");
        assert_eq!(fill.fill, [0, 0, 656, 658]);
        assert_eq!(
            profile.update(Update::Flip(Flip::Both)).unwrap().flip,
            "180"
        );
        let reset = profile.update(Update::Reset).unwrap();
        assert_eq!(reset.crop, [0; 4]);
        assert_eq!(reset.fill, [0; 4]);
        assert_eq!(reset.flip, "identity");
    }
}
