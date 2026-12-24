//! What the GPU makes of a part of an effect: the constants of its file, put before the three shaders beside this file, as an
//! asset of Hanabi, which gives them memory and runs them.

use std::borrow::Cow;
use std::fmt::Write as _;

use bevy::prelude::*;
use bevy_hanabi::{
    AlphaMode, Attribute, BoxedModifier, EffectAsset, ExprError, Modifier, ModifierContext, Module,
    MotionIntegration, RenderContext, RenderModifier, ShaderWriter, SimulationCondition,
    SlotDimension, SpawnerSettings, Value,
};

use super::ground::{PATCH, SQUARES};
use super::light::{ACROSS, CELLS};
use super::{EffectBlend, EffectFrom, EffectLook, EffectPart};

/// Every particle has these. What the numbers without a name are is in `init.wgsl` and `update.wgsl`.
const HAS: &[Attribute] = &[
    Attribute::POSITION,
    Attribute::VELOCITY,
    Attribute::AGE,
    Attribute::LIFETIME,
    Attribute::AXIS_X,
    Attribute::AXIS_Y,
    Attribute::AXIS_Z,
    Attribute::F32_0,
    Attribute::F32_1,
    Attribute::F32_2,
    Attribute::F32_3,
    Attribute::F32X4_0,
];

/// What an emitter tells its particles in every frame.
#[derive(Clone, Copy, Default)]
pub struct Ask {
    pub seed: u32,
    /// How long it has been there, in seconds.
    pub clock: f32,
    pub at: Vec3,
    pub turn: Vec4,
    /// Where it was in the frame before.
    pub before: Vec3,
    /// How far the engine's zero moved since.
    pub shifted: Vec3,
    pub turn_before: Vec4,
    /// The light of the sky on something white.
    pub sky: Vec3,
    /// The corner of the box in which it knows the other light, and how wide a cell of it is, 0 without any.
    pub room: Vec4,
    /// Which of all squares and boxes are its own.
    pub square: f32,
    /// The corner of the ground it knows, with the height that heights are counted from; how wide a texel of it is, 0
    /// without any; and where it lies in the picture.
    pub patch_from: Vec3,
    pub patch_cell: f32,
    /// Where the walls were seen from.
    pub eye: Vec3,
}

impl Ask {
    pub fn values(&self) -> [(&'static str, Value); 13] {
        [
            ("seed", self.seed.into()),
            ("clock", self.clock.into()),
            ("at", self.at.into()),
            ("turn", self.turn.into()),
            ("before", self.before.into()),
            ("shifted", self.shifted.into()),
            ("turn_before", self.turn_before.into()),
            ("sky", self.sky.into()),
            ("room", self.room.into()),
            ("square", self.square.into()),
            ("patch_from", self.patch_from.into()),
            ("patch_cell", self.patch_cell.into()),
            ("eye", self.eye.into()),
        ]
    }
}

/// Code of ours in one of Hanabi's three shaders.
#[derive(Clone, Reflect)]
struct Code {
    #[reflect(ignore, default = "nowhere")]
    place: ModifierContext,
    text: String,
}

fn nowhere() -> ModifierContext {
    ModifierContext::empty()
}

impl Modifier for Code {
    fn context(&self) -> ModifierContext {
        self.place
    }

    fn as_render(&self) -> Option<&dyn RenderModifier> {
        (self.place == ModifierContext::Render).then_some(self)
    }

    fn as_render_mut(&mut self) -> Option<&mut dyn RenderModifier> {
        (self.place == ModifierContext::Render).then_some(self)
    }

    fn into_boxed_render(self: Box<Self>) -> Option<Box<dyn RenderModifier>> {
        (self.place == ModifierContext::Render).then_some(self)
    }

    fn attributes(&self) -> Cow<'_, [Attribute]> {
        Cow::Borrowed(HAS)
    }

    fn boxed_clone(&self) -> BoxedModifier {
        Box::new(self.clone())
    }

    fn apply(&self, _: &mut Module, context: &mut ShaderWriter) -> Result<(), ExprError> {
        context.extra_code += &self.text;
        context.main_code += match self.place {
            ModifierContext::Init => {
                "particle = born(particle_counter, transform[3].xyz + properties[properties_array_index].shifted);\n"
            }
            _ => "particle = moved(particle);\n",
        };
        Ok(())
    }
}

impl RenderModifier for Code {
    fn apply_render(&self, _: &mut Module, context: &mut RenderContext) -> Result<(), ExprError> {
        context.set_needs_uv();
        context.set_needs_particle_fragment();
        context.render_extra += &self.text;
        context.vertex_code += "
            let seen = drawn(particle, vertex_position);
            position = seen.position;
            size = seen.size;
            axis_x = seen.axis_x;
            axis_y = seen.axis_y;
            axis_z = seen.axis_z;
            color = seen.color;
        ";
        context.fragment_code += "color = shade(particle, color, uv, in.position);\n";
        Ok(())
    }

    fn boxed_render_clone(&self) -> Box<dyn RenderModifier> {
        Box::new(self.clone())
    }

    fn as_modifier(&self) -> &dyn Modifier {
        self
    }
}

/// At least two, so that there is always a next one.
fn keys<T: Copy>(name: &str, form: &str, keys: &[T], write: impl Fn(T) -> String) -> String {
    let all: Vec<String> = match keys {
        [one] => [*one, *one].map(write).into(),
        all => all.iter().copied().map(write).collect(),
    };
    let count = all.len();
    let all = all.join(", ");
    format!(
        "const {name}_COUNT: u32 = {count}u;\nconst {name}S: array<{form}, {count}> = array<{form}, {count}>({all});\n"
    )
}

/// The file's numbers as the shaders name them.
fn constants(part: &EffectPart) -> String {
    let two = |of: Vec2| format!("vec2<f32>({:?}, {:?})", of.x, of.y);
    let three = |of: Vec3| format!("vec3<f32>({:?}, {:?}, {:?})", of.x, of.y, of.z);
    let (from, from_size) = match part.from {
        EffectFrom::Point => (0, Vec3::ZERO),
        EffectFrom::Sphere { radius } => (1, Vec3::splat(radius)),
        EffectFrom::Box { size } => (2, size),
        EffectFrom::Ring { radius } => (3, Vec3::splat(radius)),
    };
    let (look, frames, turned) = match part.look {
        EffectLook::Soft => (0, UVec2::ONE, false),
        EffectLook::Smoke => (1, UVec2::ONE, false),
        EffectLook::Spark => (2, UVec2::ONE, false),
        EffectLook::Trail => (3, UVec2::ONE, false),
        EffectLook::Picture { frames, turned, .. } => (4, frames, turned),
    };
    let rows = [
        ("SOFT", "u32", "0u".into()),
        ("SMOKE", "u32", "1u".into()),
        ("SPARK", "u32", "2u".into()),
        ("TRAIL", "u32", "3u".into()),
        ("PICTURE", "u32", "4u".into()),
        ("IN_BALL", "u32", "1u".into()),
        ("IN_BOX", "u32", "2u".into()),
        ("ON_RING", "u32", "3u".into()),
        // Lower than any ground.
        ("NOWHERE", "f32", "-100000.0".into()),
        ("PATCH", "i32", PATCH.to_string()),
        ("SQUARES", "i32", SQUARES.to_string()),
        ("CELLS", "f32", format!("{CELLS}.0")),
        ("ACROSS", "f32", format!("{ACROSS}.0")),
        // In seconds.
        ("STREAK", "f32", "0.03".into()),
        ("LOOK", "u32", format!("{look}u")),
        (
            "FRAMES",
            "vec2<u32>",
            format!("vec2<u32>({}u, {}u)", frames.x, frames.y),
        ),
        ("TURNED", "bool", turned.to_string()),
        ("FROM", "u32", format!("{from}u")),
        ("FROM_SIZE", "vec3<f32>", three(from_size)),
        ("LIFE", "vec2<f32>", two(part.life)),
        ("SPEED", "vec2<f32>", two(part.speed)),
        ("SPREAD", "f32", format!("{:?}", part.spread.to_radians())),
        ("GRAVITY", "f32", format!("{:?}", part.gravity)),
        ("DRAG", "f32", format!("{:?}", part.drag)),
        ("SWIRL", "f32", format!("{:?}", part.swirl)),
        ("VARY", "f32", format!("{:?}", part.vary)),
        ("GLOW", "f32", format!("{:?}", part.glow)),
        ("LIT", "f32", format!("{:?}", part.lit)),
        ("ADDS", "bool", (part.blend == EffectBlend::Add).to_string()),
        (
            "BOUNCE",
            "f32",
            format!("{:?}", part.bounce.unwrap_or(-1.0)),
        ),
        ("FOLLOWS", "bool", part.follows.to_string()),
    ];
    let mut text = String::new();
    for (name, form, value) in rows {
        writeln!(text, "const {name}: {form} = {value};").expect("a string takes all");
    }
    text += &keys("SIZE", "f32", &part.size, |size| format!("{size:?}"));
    text += &keys("COLOR", "vec4<f32>", &part.color, |color| {
        let [red, green, blue, alpha] = color.to_array();
        let of = Color::srgb(red, green, blue).to_linear();
        format!(
            "vec4<f32>({:?}, {:?}, {:?}, {alpha:?})",
            of.red, of.green, of.blue
        )
    });
    text
}

pub fn asset(name: String, part: &EffectPart) -> EffectAsset {
    let mut module = Module::default();
    for (name, value) in Ask::default().values() {
        module.add_property(name, value);
    }
    // In the order in which `effect` hands them over.
    for name in ["ground", "picture", "walls", "light", "lean", "haze"] {
        module.add_texture_slot(name, SlotDimension::D2);
    }
    let constants = constants(part);
    let code = |place, text: &str| Code {
        place,
        text: format!("{constants}{text}"),
    };
    // How many come is counted in `effect`; Hanabi's own count has a chance in it that differs from run to run.
    let mut asset = EffectAsset::new(part.most(), SpawnerSettings::rate(1.0.into()), module)
        .with_name(name)
        .with_motion_integration(MotionIntegration::None)
        .with_simulation_condition(SimulationCondition::Always)
        .init(code(ModifierContext::Init, include_str!("init.wgsl")))
        .update(code(ModifierContext::Update, include_str!("update.wgsl")))
        .render(code(ModifierContext::Render, include_str!("draw.wgsl")));
    asset.alpha_mode = match part.blend {
        EffectBlend::Over => AlphaMode::Blend,
        EffectBlend::Add => AlphaMode::Add,
    };
    asset
}
