// What a script can import from "locus". Made by `locus-engine --types`; run it again after an engine update.

declare module "locus" {
  /** An entity's lasting id, the one commands use. */
  export type Id = number;

  /** What may be left out when giving a component. */
  type Given<T> = T extends readonly unknown[] ? T : T extends object ? Partial<T> : T;
  type GivenComponents = { [Name in keyof Components]?: Given<Components[Name]> };

  /** Entities that have every one of these components, lowest id first. */
  export function query(...having: (keyof Components)[]): Id[];
  /** Entities that have every component of the first list and none of the second. */
  export function queryWithout(having: (keyof Components)[], without: (keyof Components)[]): Id[];
  /** A copy of a component, or undefined if the entity hasn't it. */
  export function get<Name extends keyof Components>(entity: Id, component: Name): Components[Name] | undefined;
  /** Changes a component the entity has. Fields left out stay as they are. */
  export function set<Name extends keyof Components>(entity: Id, component: Name, value: Given<Components[Name]>): void;
  /** Puts components on an entity, replacing the ones it has. Fields left out get their default. */
  export function add(entity: Id, components: GivenComponents): void;
  export function remove(entity: Id, ...components: (keyof Components)[]): void;
  /** A Transform is added when none is given. Stop takes away what the game spawned. */
  export function spawn(components?: GivenComponents, parent?: Id): Id;
  /** With its children. */
  export function despawn(entity: Id): void;

  /**
   * Many Transforms in one call, much faster than `get` and `set`: 10 numbers an entity, in the order of the list
   * (translation xyz, rotation xyzw, scale xyz).
   */
  export function readTransforms(entities: Id[]): Float32Array;
  export function writeTransforms(entities: Id[], values: Float32Array): void;

  /** Held in this tick. */
  export function down(key: Key): boolean;
  /** Went down since the last tick. */
  export function pressed(key: Key): boolean;
  /** Was let go since the last tick. */
  export function released(key: Key): boolean;
  /** How far the pointer moved since the last tick, in pixels right and down. */
  export function pointer(): [number, number];

  export interface Velocity {
    /** Metres a second. */
    linear: Vec3;
    /** Radians a second about each axis. */
    angular: Vec3;
  }
  export function velocity(entity: Id): Velocity;
  /** What is left out stays as it is. */
  export function setVelocity(entity: Id, velocity: Partial<Velocity>): void;
  /** An impulse on a dynamic body, in kilogram metres a second: the lighter it is, the faster it goes. */
  export function push(entity: Id, impulse: Vec3): void;

  export interface Hit {
    entity: Id;
    point: Vec3;
    /** Which way the surface faces there. */
    normal: Vec3;
    distance: number;
  }
  /**
   * The first Solid on a straight line. Bodies are where the last tick left them. `reach` is in metres; the line passes
   * through those in `ignore` and their children.
   */
  export function cast(from: Vec3, direction: Vec3, options?: { reach?: number; ignore?: Id[] }): Hit | undefined;
}

/** Goes to the editor's console and to agents, with the script's name. */
declare const console: Record<"debug" | "log" | "info" | "warn" | "error", (...parts: unknown[]) => void>;

declare module "locus" {
  /** The components scripts and commands know, by name. */
  export interface Components {
    "Camera3d": Camera3d;
    "DirectionalLight": DirectionalLight;
    "Instance": string;
    "Lens": Lens;
    "Model": string;
    "Name": string;
    "PointLight": PointLight;
    "RigidBody": RigidBody;
    "Script": Script;
    "Shape": Shape;
    "Solid": Solid;
    "SpotLight": SpotLight;
    "Surface": Surface;
    "Transform": Transform;
    "Visibility": Visibility;
  }

  export type Camera3d = { depth_load_op: Camera3dDepthLoadOp; depth_texture_usages: number };
  export type Camera3dDepthLoadOp = { Clear: number } | "Load";
  export type Color = { Srgba: Srgba } | { LinearRgba: LinearRgba } | { Hsla: Hsla } | { Hsva: Hsva } | { Hwba: Hwba } | { Laba: Laba } | { Lcha: Lcha } | { Oklaba: Oklaba } | { Oklcha: Oklcha } | { Xyza: Xyza } | { Okhsla: Okhsla } | { Okhsva: Okhsva } | { Okhwba: Okhwba };
  export type DirectionalLight = { affects_lightmapped_mesh_diffuse: boolean; color: Color; contact_shadows_enabled: boolean; illuminance: number; shadow_depth_bias: number; shadow_maps_enabled: boolean; shadow_normal_bias: number };
  export type Hsla = { alpha: number; hue: number; lightness: number; saturation: number };
  export type Hsva = { alpha: number; hue: number; saturation: number; value: number };
  export type Hwba = { alpha: number; blackness: number; hue: number; whiteness: number };
  export type Laba = { a: number; alpha: number; b: number; lightness: number };
  export type Lcha = { alpha: number; chroma: number; hue: number; lightness: number };
  export type Lens = { far: number; fov: number; near: number };
  export type LinearRgba = { alpha: number; blue: number; green: number; red: number };
  export type Okhsla = { alpha: number; hue: number; lightness: number; saturation: number };
  export type Okhsva = { alpha: number; hue: number; saturation: number; value: number };
  export type Okhwba = { alpha: number; blackness: number; hue: number; whiteness: number };
  export type Oklaba = { a: number; alpha: number; b: number; lightness: number };
  export type Oklcha = { alpha: number; chroma: number; hue: number; lightness: number };
  export type PointLight = { affects_lightmapped_mesh_diffuse: boolean; color: Color; contact_shadows_enabled: boolean; intensity: number; radius: number; range: number; shadow_depth_bias: number; shadow_map_near_z: number; shadow_maps_enabled: boolean; shadow_normal_bias: number };
  export type Quat = [number, number, number, number];
  export type RigidBody = "Dynamic" | "Static" | "Kinematic";
  export type Script = { file: string };
  export type Shape = { Cuboid: { size: Vec3 } } | { Sphere: { radius: number } } | { Capsule: { length: number; radius: number } } | { Cylinder: { height: number; radius: number } } | { Plane: { size: Vec2 } };
  export type Solid = "AsSeen" | { Of: Shape };
  export type SpotLight = { affects_lightmapped_mesh_diffuse: boolean; color: Color; contact_shadows_enabled: boolean; inner_angle: number; intensity: number; outer_angle: number; radius: number; range: number; shadow_depth_bias: number; shadow_map_near_z: number; shadow_maps_enabled: boolean; shadow_normal_bias: number };
  export type Srgba = { alpha: number; blue: number; green: number; red: number };
  export type Surface = { base_color: Color; emissive: LinearRgba; metallic: number; roughness: number };
  export type Transform = { rotation: Quat; scale: Vec3; translation: Vec3 };
  export type Vec2 = [number, number];
  export type Vec3 = [number, number, number];
  export type Visibility = "Inherited" | "Hidden" | "Visible";
  export type Xyza = { alpha: number; x: number; y: number; z: number };

  export type Key =
    | "Backquote"
    | "Backslash"
    | "BracketLeft"
    | "BracketRight"
    | "Comma"
    | "Digit0"
    | "Digit1"
    | "Digit2"
    | "Digit3"
    | "Digit4"
    | "Digit5"
    | "Digit6"
    | "Digit7"
    | "Digit8"
    | "Digit9"
    | "Equal"
    | "IntlBackslash"
    | "IntlRo"
    | "IntlYen"
    | "KeyA"
    | "KeyB"
    | "KeyC"
    | "KeyD"
    | "KeyE"
    | "KeyF"
    | "KeyG"
    | "KeyH"
    | "KeyI"
    | "KeyJ"
    | "KeyK"
    | "KeyL"
    | "KeyM"
    | "KeyN"
    | "KeyO"
    | "KeyP"
    | "KeyQ"
    | "KeyR"
    | "KeyS"
    | "KeyT"
    | "KeyU"
    | "KeyV"
    | "KeyW"
    | "KeyX"
    | "KeyY"
    | "KeyZ"
    | "Minus"
    | "Period"
    | "Quote"
    | "Semicolon"
    | "Slash"
    | "AltLeft"
    | "AltRight"
    | "Backspace"
    | "CapsLock"
    | "ContextMenu"
    | "ControlLeft"
    | "ControlRight"
    | "Enter"
    | "SuperLeft"
    | "SuperRight"
    | "ShiftLeft"
    | "ShiftRight"
    | "Space"
    | "Tab"
    | "Convert"
    | "KanaMode"
    | "Lang1"
    | "Lang2"
    | "Lang3"
    | "Lang4"
    | "Lang5"
    | "NonConvert"
    | "Delete"
    | "End"
    | "Help"
    | "Home"
    | "Insert"
    | "PageDown"
    | "PageUp"
    | "ArrowDown"
    | "ArrowLeft"
    | "ArrowRight"
    | "ArrowUp"
    | "NumLock"
    | "Numpad0"
    | "Numpad1"
    | "Numpad2"
    | "Numpad3"
    | "Numpad4"
    | "Numpad5"
    | "Numpad6"
    | "Numpad7"
    | "Numpad8"
    | "Numpad9"
    | "NumpadAdd"
    | "NumpadBackspace"
    | "NumpadClear"
    | "NumpadClearEntry"
    | "NumpadComma"
    | "NumpadDecimal"
    | "NumpadDivide"
    | "NumpadEnter"
    | "NumpadEqual"
    | "NumpadHash"
    | "NumpadMemoryAdd"
    | "NumpadMemoryClear"
    | "NumpadMemoryRecall"
    | "NumpadMemoryStore"
    | "NumpadMemorySubtract"
    | "NumpadMultiply"
    | "NumpadParenLeft"
    | "NumpadParenRight"
    | "NumpadStar"
    | "NumpadSubtract"
    | "Escape"
    | "Fn"
    | "FnLock"
    | "PrintScreen"
    | "ScrollLock"
    | "Pause"
    | "BrowserBack"
    | "BrowserFavorites"
    | "BrowserForward"
    | "BrowserHome"
    | "BrowserRefresh"
    | "BrowserSearch"
    | "BrowserStop"
    | "Eject"
    | "LaunchApp1"
    | "LaunchApp2"
    | "LaunchMail"
    | "MediaPlayPause"
    | "MediaSelect"
    | "MediaStop"
    | "MediaTrackNext"
    | "MediaTrackPrevious"
    | "Power"
    | "Sleep"
    | "AudioVolumeDown"
    | "AudioVolumeMute"
    | "AudioVolumeUp"
    | "WakeUp"
    | "Meta"
    | "Hyper"
    | "Turbo"
    | "Abort"
    | "Resume"
    | "Suspend"
    | "Again"
    | "Copy"
    | "Cut"
    | "Find"
    | "Open"
    | "Paste"
    | "Props"
    | "Select"
    | "Undo"
    | "Hiragana"
    | "Katakana"
    | "F1"
    | "F2"
    | "F3"
    | "F4"
    | "F5"
    | "F6"
    | "F7"
    | "F8"
    | "F9"
    | "F10"
    | "F11"
    | "F12"
    | "F13"
    | "F14"
    | "F15"
    | "F16"
    | "F17"
    | "F18"
    | "F19"
    | "F20"
    | "F21"
    | "F22"
    | "F23"
    | "F24"
    | "F25"
    | "F26"
    | "F27"
    | "F28"
    | "F29"
    | "F30"
    | "F31"
    | "F32"
    | "F33"
    | "F34"
    | "F35"
    | "MouseLeft"
    | "MouseMiddle"
    | "MouseRight";
}
