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
   * Where an entity is in the world, as each tick begins and as you changed it since. Its `Transform` counts from the one
   * it is below, such as a `Cell`.
   */
  export function place(entity: Id): Vec3;

  /**
   * Many Transforms in one call, much faster than `get` and `set`: 10 numbers an entity, in the order of the list
   * (translation xyz, rotation xyzw, scale xyz).
   */
  export function readTransforms(entities: Id[]): Float32Array;
  export function writeTransforms(entities: Id[], values: Float32Array): void;

  /** An action of the project's input.json, or else a key or a button of the mouse. */
  export type Input = keyof Actions | Key;
  /** Held in this tick. */
  export function down(input: Input): boolean;
  /** Went down since the last tick. */
  export function pressed(input: Input): boolean;
  /** Was let go since the last tick. */
  export function released(input: Input): boolean;
  /** How far the pointer moved since the last tick, in pixels right and down. */
  export function pointer(): [number, number];
  /** How much of an action there is: 1 or 0 for a button, a number for an axis, [right, up] for a 2D axis. */
  export function value<Name extends keyof Actions>(action: Name): Actions[Name];
  /** Turns a context of input.json on or off until the game ends, from the next tick on. */
  export function useContext(name: Context, active: boolean): void;
  /** Shakes the gamepads. The strong and the weak motor take 0 to 1. */
  export function rumble(strong: number, weak: number, seconds: number): void;

  /**
   * Sets parameters of the entity's AnimationGraph by name; true is 1 and false 0. The others stay as they are. What it
   * plays is in its AnimationState: `get(entity, "AnimationState")?.layers[0].playing[0].state`.
   */
  export function animate(entity: Id, parameters: Record<string, number | boolean>): void;

  /**
   * Plays an effect file once, such as "effects/sparks.effect.json", at a place and with its Y along a direction, which is up
   * if none is given. For what stays, or a trail, give an entity an `Effect`.
   */
  export function burst(file: string, at: Vec3, direction?: Vec3): void;

  /**
   * Plays a sound file once, such as "sounds/hit.wav": at a place, or without one everywhere alike. What stays, such as a
   * fire, is a `Sound` of an entity. `by` is who makes it, so that those with `Senses` hear that one.
   */
  export function playSound(file: string, at?: Vec3, sound?: Partial<Omit<Sound, "file">> & { by?: Id }): void;

  /** How loud a bus is, from 0 to 1, until the game ends. */
  export function setVolume(bus: "All" | "Music" | "Effects" | "Voices", volume: number): void;

  /**
   * Calls the functions that the entity's Connections name for this signal, at the end of this tick: `export function
   * open(self: Id, data: unknown, from: Id)` of the target's script. `data` is anything that JSON can say. The engine
   * itself emits "touched" and "parted" with the other body's id, and "removed" with the components the entity had.
   */
  export function emit(entity: Id, signal: string, data?: unknown): void;

  /**
   * A message of the files in `locales/` in the player's language, or in the fallback, or else its key. A `Label` does this
   * itself by its `key`.
   */
  export function translate(key: string, values?: Record<string, string | number>): string;
  /** The player's language from now on and in every game after, by its file in `locales/`: "de". Without one, the system's. */
  export function useLanguage(name?: string): void;

  /**
   * Keeps the game under a name, with all that is otherwise than in its scene, after this tick. What a script holds in
   * variables is kept by two functions that it exports: `saving(self: Id)` gives anything that JSON can say, and
   * `loading(self: Id, data)` gets it back when the game is loaded. `about` is for a menu.
   */
  export function saveGame(name: string, about?: unknown): void;
  /** Goes on from a saved game of this scene after this tick. The scripts start anew. */
  export function loadGame(name: string): void;
  export function deleteGame(name: string): void;
  export interface SavedGame {
    name: string;
    /** When it was saved, in seconds since 1970. */
    time: number;
    tick: number;
    scene: string | null;
    about: unknown;
    /** Why it can't be loaded. */
    error: string | null;
  }
  /** The newest first. */
  export function savedGames(): SavedGame[];

  /**
   * Asks the language model that speaks for an entity with a `Persona`. Its answer comes in its `Dialogue`, word by word,
   * over the ticks to come; then it emits "answered" with the text, "chose" with the choice, or "speechless" with why: so
   * without a model too. A new question takes the place of one that is open.
   *
   * With `by`, such as "player", the text is a line of the `Dialogue`; without, an instruction. With `choices` it answers
   * with one of them. With `sees` it gets a picture of what is before its eyes. `words`: about so many at most, 40 if not
   * given.
   */
  export function ask(
    entity: Id,
    question: { text: string; by?: string; choices?: string[]; sees?: boolean; words?: number },
  ): void;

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
    "Animation": Animation;
    "AnimationGraph": AnimationGraph;
    "AnimationState": AnimationState;
    "Bar": Bar;
    "Behaviour": Behaviour;
    "Button": Button;
    "Camera3d": Camera3d;
    "Cell": Cell;
    "Cells": Cells;
    "Character": Character;
    "Cloth": Cloth;
    "Connections": Connections;
    "Dialogue": Dialogue;
    "DirectionalLight": DirectionalLight;
    "Effect": Effect;
    "Environment": Environment;
    "Feet": Feet;
    "Follow": Follow;
    "Footing": Footing;
    "Hair": Hair;
    "Instance": string;
    "Jiggle": Jiggle;
    "Joint": Joint;
    "Label": Label;
    "Lens": Lens;
    "Mass": number;
    "Material": Material;
    "Menu": Menu;
    "Model": string;
    "Name": string;
    "NavArea": NavArea;
    "NavLink": NavLink;
    "Navigator": Navigator;
    "Navmesh": Navmesh;
    "Noticed": Noticed;
    "Orbit": Orbit;
    "Panel": Panel;
    "Passed": Passed;
    "Persona": Persona;
    "Pin": Pin;
    "PointLight": PointLight;
    "Presence": Presence;
    "Ragdoll": Ragdoll;
    "RigidBody": RigidBody;
    "Route": Route;
    "Scatter": Scatter;
    "Script": Script;
    "Senses": Senses;
    "Shape": Shape;
    "Shots": Shots;
    "Showing": Showing;
    "Slider": Slider;
    "Socket": Socket;
    "Solid": Solid;
    "Sound": Sound;
    "SpotLight": SpotLight;
    "Stance": Stance;
    "Steer": Steer;
    "Surface": Surface;
    "Terrain": Terrain;
    "Thoughts": Thoughts;
    "Timeline": Timeline;
    "Transform": Transform;
    "Trigger": Trigger;
    "Visibility": Visibility;
  }

  export type Align = "Start" | "Middle" | "End" | "Stretch";
  export type Alpha = "Opaque" | { CutOut: number } | "SeeThrough";
  export type Animation = { name: string; speed: number; looped: boolean; fade: number; root_motion: RootMotion };
  export type AnimationGraph = { file: string; parameters: { [name: string]: number } };
  export type AnimationState = { layers: Array<LayerState>; velocity: Vec3; turn: number };
  export type Answer = "Failed" | "Done" | "Running" | "Passed";
  export type Arrange = "Column" | "Row" | { Grid: number } | "Over";
  export type Bar = { value: Worth; full: number; color: Color; towards: Towards };
  export type Behaviour = { file: string; values: { [name: string]: number }; marks: { [name: string]: Array<number> } };
  export type Blow = { bone: string; impulse: Vec3; at: null | Vec3 };
  export type Bus = "Effects" | "Music" | "Voices";
  export type Button = { enabled: boolean; on: null | boolean; focus_color: Color; on_color: Color };
  export type Camera3d = { depth_load_op: Camera3dDepthLoadOp; depth_texture_usages: number };
  export type Camera3dDepthLoadOp = { Clear: number } | "Load";
  export type Cell = { x: number; z: number };
  export type Cells = { size: number; reach: number };
  export type Chain = { bone: string; swings: number; damping: number; gravity: number; bend: number; radius: number };
  export type Character = { speed: number; crouch_speed: number; air_speed: number; acceleration: number; air_acceleration: number; jump_height: number; steepest_slope: number; step_height: number; ground_hold: number; crouch_height: number; push_force: number; turn_speed: number; coyote_time: number; jump_buffer: number };
  export type Cloth = { held: Held; weight: number; stiff: number; loose: number; thick: number; folds: boolean; tears: number; fine: number };
  export type Color = { Srgba: Srgba } | { LinearRgba: LinearRgba } | { Hsla: Hsla } | { Hsva: Hsva } | { Hwba: Hwba } | { Laba: Laba } | { Lcha: Lcha } | { Oklaba: Oklaba } | { Oklcha: Oklcha } | { Xyza: Xyza } | { Okhsla: Okhsla } | { Okhsva: Okhsva } | { Okhwba: Okhwba };
  export type Connection = { signal: string; target: number; function: string };
  export type Connections = Array<Connection>;
  export type Crossing = "Walk" | "Jump" | "Door";
  export type Dialogue = { state: DialogueState; lines: Array<DialogueLine>; choice: string; why: string };
  export type DialogueLine = { by: string; text: string };
  export type DialogueState = "Silent" | "Thinking" | "Speaking" | "Speechless";
  export type DirectionalLight = { color: Color; illuminance: number; shadow_maps_enabled: boolean; contact_shadows_enabled: boolean; affects_lightmapped_mesh_diffuse: boolean; shadow_depth_bias: number; shadow_normal_bias: number };
  export type Drive = { velocity: Vec3; turn: number };
  export type Ease = "Smooth" | "Linear" | "Hold";
  export type Edges = "Off" | "Smooth" | "Temporal" | "Multisampled";
  export type Effect = { file: string; on: boolean; when: string; seed: number };
  export type EffectBlend = "Over" | "Add";
  export type EffectFile = { parts: Array<EffectPart>; seconds: number };
  export type EffectFrom = "Point" | { Sphere: { radius: number } } | { Box: { size: Vec3 } } | { Ring: { radius: number } };
  export type EffectLook = "Soft" | "Smoke" | "Spark" | "Trail" | { Picture: { file: string; frames: UVec2; turned: boolean } };
  export type EffectPart = { look: EffectLook; blend: EffectBlend; burst: number; rate: number; life: Vec2; from: EffectFrom; speed: Vec2; spread: number; gravity: number; drag: number; swirl: number; size: Array<number>; vary: number; color: Array<Vec4>; glow: number; lit: number; bounce: null | number; follows: boolean };
  export type Environment = { exposure: number; sky: Sky; brightness: number; sight: number; wind: Vec3; bloom: number; shadows: number; tone: Tone; contrast: number; saturation: number; occlusion: boolean; rays: boolean; edges: Edges; upscaling: Upscaling };
  export type Extent = "Fit" | "Fill" | { Pixels: number } | { Part: number };
  export type Feet = { legs: Array<Leg>; reach: number; steepest: number };
  export type Fineness = "Whole" | "Quality" | "Balanced" | "Performance" | "UltraPerformance";
  export type Follow = { target: number; height: number; distance: number; turned_by: string; lowest: number; highest: number; room: number; lag: number };
  export type Foothold = { height: number; normal: Vec3; place: Vec2; held: Vec2 };
  export type Footing = { place: null | number; hips: number; feet: Array<Foothold> };
  export type Goal = "None" | { Place: Vec3 } | { Entity: number };
  export type Ground = { entity: number; point: Vec3; normal: Vec3 };
  export type Hair = { stiff: number; loose: number; width: number; shine: number };
  export type Held = "Mask" | "Edge" | "Corners";
  export type Hsla = { hue: number; saturation: number; lightness: number; alpha: number };
  export type Hsva = { hue: number; saturation: number; value: number; alpha: number };
  export type Hwba = { hue: number; whiteness: number; blackness: number; alpha: number };
  export type Jiggle = { chains: Array<Chain> };
  export type Joint = { min: Vec3; max: Vec3 };
  export type Key = { seconds: number; value: Worth; ease: Ease };
  export type Laba = { lightness: number; a: number; b: number; alpha: number };
  export type Label = { text: string; key: string; with: { [name: string]: Worth }; size: number; color: Color; font: string; bold: boolean; lines: Lines; wraps: boolean };
  export type Layer = { material: string; color: string; normal: string; roughness: string; tint: Color; rough: number; tile: number };
  export type LayerState = { name: string; playing: Array<Playing> };
  export type Lcha = { lightness: number; chroma: number; hue: number; alpha: number };
  export type Leg = { thigh: string; shin: string; foot: string };
  export type Lens = { fov: number; near: number; far: number };
  export type LinearRgba = { red: number; green: number; blue: number; alpha: number };
  export type Lines = "Left" | "Middle" | "Right";
  export type Mark = { seconds: number; name: string };
  export type Material = { file: string; named: { [name: string]: string } };
  export type MaterialFile = { pictures: Pictures; base_color: Color; metallic: null | number; roughness: null | number; emissive: null | LinearRgba; bumps: number; directx: boolean; occlusion: number; depth: number; tile: Vec2; offset: Vec2; turn: number; alpha: Alpha; both_sides: boolean };
  export type Menu = { stops: boolean };
  export type NavArea = { size: Vec3; cost: number; closed: boolean };
  export type NavLink = { to: Vec3; both_ways: boolean; by: Crossing; width: number; cost: number; open: boolean };
  export type Navigator = { goal: Goal; speed: number; distance: number };
  export type Navmesh = { size: Vec3; radius: number; height: number; step_height: number; steepest_slope: number; cell: number };
  export type Notice = { entity: number; side: string; state: NoticeState; by: Sense; certainty: number; place: Vec3; velocity: Vec3; age: number };
  export type NoticeState = "Suspected" | "Present" | "Remembered";
  export type Noticed = Array<Notice>;
  export type Okhsla = { hue: number; saturation: number; lightness: number; alpha: number };
  export type Okhsva = { hue: number; saturation: number; value: number; alpha: number };
  export type Okhwba = { hue: number; whiteness: number; blackness: number; alpha: number };
  export type Oklaba = { lightness: number; a: number; b: number; alpha: number };
  export type Oklcha = { lightness: number; chroma: number; hue: number; alpha: number };
  export type Orbit = { yaw: number; pitch: number; at: null | Vec3; reach: number };
  export type Panel = { at: Spot; offset: Vec2; width: Extent; height: Extent; arrange: Arrange; align: Align; spread: Spread; gap: number; padding: Vec2; order: number; scrolls: boolean; color: Color; picture: string; frame: number; border: number; border_color: Color; corners: number };
  export type Passed = { ticks: number };
  export type Persona = { about: string; remembers: number };
  export type Pictures = { color: string; normal: string; packed: string; occlusion: string; roughness: string; metallic: string; emission: string; height: string };
  export type Pin = { place: Vec3; reach: number };
  export type Playing = { state: string; over: number; since: number; fade: number; in_step: boolean; speed: number; looped: boolean; root_motion: RootMotion };
  export type PointLight = { color: Color; intensity: number; range: number; radius: number; shadow_maps_enabled: boolean; contact_shadows_enabled: boolean; affects_lightmapped_mesh_diffuse: boolean; shadow_depth_bias: number; shadow_normal_bias: number; shadow_map_near_z: number };
  export type Presence = { side: string; visible: number };
  export type Quat = [number, number, number, number];
  export type Ragdoll = { state: RagdollState; strength: number; mass: number; balance: number; hit: null | Blow };
  export type RagdollState = "Animated" | "Driven" | "Limp" | "GettingUp";
  export type RigidBody = "Dynamic" | "Static" | "Kinematic";
  export type RootMotion = "Mesh" | "Entity" | "Told";
  export type Route = { state: RouteState; next: null | Vec3; metres: number; link: null | number };
  export type RouteState = "Idle" | "Seeking" | "Walking" | "AtDoor" | "Crossing" | "Arrived" | "Lost";
  export type Scatter = { density: number; seed: number; height: Vec2; slope: Vec2; scale: Vec2; lean: number; surface: null | number; sight: number };
  export type Script = { file: string };
  export type Sense = "Sight" | "Touch" | "Hearing";
  export type Senses = { sight: number; cone: number; eyes: Vec3; hearing: number; reaction: number; memory: number; sides: Array<string> };
  export type Shape = { Cuboid: { size: Vec3 } } | { Sphere: { radius: number } } | { Capsule: { radius: number; length: number } } | { Cylinder: { radius: number; height: number } } | { Plane: { size: Vec2 } };
  export type ShotOf = { camera: number; seconds: number; glide: number };
  export type Shots = { playing: boolean; looped: boolean; list: Array<ShotOf> };
  export type Showing = { shot: number; ticks: number; from: number };
  export type Sky = { Gradient: { top: Color; horizon: Color; ground: Color } } | { Picture: string } | "Atmosphere";
  export type Slider = { value: number; from: number; to: number; step: number; color: Color; focus_color: Color };
  export type Socket = { kind: string };
  export type Solid = "AsSeen" | { Of: Shape } | { At: { shape: Shape; center: Vec3 } };
  export type Sound = { file: string; on: boolean; looped: boolean; when: string; volume: number; pitch: number; chance: number; reach: number; muffles: boolean; bus: Bus };
  export type Spot = "TopLeft" | "Top" | "TopRight" | "Left" | "Middle" | "Right" | "BottomLeft" | "Bottom" | "BottomRight";
  export type SpotLight = { color: Color; intensity: number; range: number; radius: number; shadow_maps_enabled: boolean; contact_shadows_enabled: boolean; affects_lightmapped_mesh_diffuse: boolean; shadow_depth_bias: number; shadow_normal_bias: number; shadow_map_near_z: number; outer_angle: number; inner_angle: number };
  export type Spread = "Start" | "Middle" | "End" | "Apart";
  export type Srgba = { red: number; green: number; blue: number; alpha: number };
  export type Stance = { velocity: Vec3; ground: null | Ground; crouching: boolean; may_jump: number; wants_jump: number };
  export type Steer = { go: Vec2; heading: number; jump: boolean; crouch: boolean; drive: null | Drive };
  export type Surface = { base_color: Color; metallic: number; roughness: number; emissive: LinearRgba };
  export type Terrain = { heights: string; size: Vec2; height: number; depth: number; surfaces: Array<Layer>; weights: string };
  export type Thought = { depth: number; what: string; answer: Answer; why: string; score: null | number };
  export type Thoughts = { home: null | Vec3; noticed: null | number; steps: Array<Thought> };
  export type Timeline = { playing: boolean; looped: boolean; tracks: Array<Track>; marks: Array<Mark> };
  export type Tone = "Natural" | "Film" | "Soft";
  export type Towards = "Right" | "Left" | "Up" | "Down";
  export type Track = { entity: number; component: string; path: string; keys: Array<Key> };
  export type Transform = { translation: Vec3; rotation: Quat; scale: Vec3 };
  export type Trigger = "AsSeen" | { Of: Shape } | { At: { shape: Shape; center: Vec3 } };
  export type UVec2 = [number, number];
  export type Upscaling = "Off" | { Plain: Fineness } | { Dlss: Fineness };
  export type Vec2 = [number, number];
  export type Vec3 = [number, number, number];
  export type Vec4 = [number, number, number, number];
  export type Visibility = "Inherited" | "Hidden" | "Visible";
  export type Worth = { Number: number } | { Text: string } | { Of: { entity: number; component: string; path: string } };
  export type Xyza = { x: number; y: number; z: number; alpha: number };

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

declare module "locus" {
  /** What the project's input.json has. */
  export interface Actions {
    "crouch": number;
    "jump": number;
    "look": [number, number];
    "move": [number, number];
  }
  export type Context = "walking";
}
