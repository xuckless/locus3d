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
