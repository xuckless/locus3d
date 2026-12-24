//! What textures are cooked for and how they are used: the words for it, which a game needs that itself cooks nothing.

/// How textures are compressed. All GPUs of a kind have one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Desktops.
    Bc7,
    /// Phones.
    Astc,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Self::Bc7 => "bc7",
            Self::Astc => "astc",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    /// Seen, and stored in sRGB.
    Colour {
        /// Where a cutout's edge is: from which alpha on it is there.
        cutoff: Option<f32>,
    },
    /// Numbers.
    Data,
    /// Of which red says how much of the light from all sides gets there, to be taken so strongly.
    Occlusion { strength: f32 },
    /// Directions, of length 1, to be leant so many times as far.
    Normal { scale: f32 },
}
