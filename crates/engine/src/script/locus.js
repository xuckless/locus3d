// The module "locus" as scripts see it: objects over the JSON and numbers that `script.wit` passes. Runs first in every
// script's context, also to take away what would make two runs of a playtest differ. `locus.d.ts` describes it.

const host = globalThis.__host;
delete globalThis.__host;

const json = (value) => {
  const text = JSON.stringify(value);
  if (text === undefined) throw new TypeError(`${String(value)} can't be written as JSON`);
  return text;
};

export const query = (...having) => host.query(having, []);
export const queryWithout = (having, without) => host.query(having, without);
export const get = (entity, component) => {
  const text = host.get(entity, component);
  return text === undefined ? undefined : JSON.parse(text);
};
export const set = (entity, component, value) => host.set(entity, component, json(value));
export const add = (entity, components) => host.add(entity, json(components));
export const remove = (entity, ...components) => host.remove(entity, components);
export const spawn = (components = {}, parent) => host.spawn(json(components), parent);
export const despawn = (entity) => host.despawn(entity);
export const place = (entity) => host.place(entity);
export const readTransforms = (entities) => host.read_transforms(entities);
export const writeTransforms = (entities, values) => host.write_transforms(entities, values);

export const down = (key) => host.is(key, "down");
export const pressed = (key) => host.is(key, "pressed");
export const released = (key) => host.is(key, "released");
export const pointer = () => host.pointer();
export const value = (action) => {
  const amount = host.value(action);
  return amount.length === 1 ? amount[0] : [...amount];
};
export const useContext = (name, active) => host.use_context(name, active);
export const rumble = (strong, weak, seconds) => host.rumble(strong, weak, seconds);

export const animate = (entity, parameters) =>
  host.animate(entity, Object.entries(parameters).map(([name, value]) => [name, typeof value === "boolean" ? +value : value]));

export const burst = (file, at, direction = [0, 1, 0]) => host.burst(file, at, direction);

export const playSound = (file, at, sound = {}) => host.play(file, at, json(sound));
export const setVolume = (bus, volume) => host.set_volume(bus, volume);

export const emit = (entity, signal, data = null) => host.emit(entity, signal, json(data));

export const translate = (key, values = {}) => host.translate(key, json(values));
export const useLanguage = (name) => host.use_language(name);

export const saveGame = (name, about = null) => host.save_game(name, json(about));
export const loadGame = (name) => host.load_game(name);
export const deleteGame = (name) => host.delete_game(name);
export const savedGames = () => JSON.parse(host.saved_games());

export const ask = (entity, question) => host.ask(entity, json(question));

export const velocity = (entity) => host.get_velocity(entity);
export const setVelocity = (entity, given) => host.set_velocity(entity, { ...host.get_velocity(entity), ...given });
export const push = (entity, impulse) => host.push(entity, impulse);
export const cast = (from, direction, { reach = Infinity, ignore = [] } = {}) =>
  host.cast(from, direction, reach, ignore);

const words = (parts) =>
  parts
    .map((part) => {
      if (typeof part === "string") return part;
      if (part instanceof Error) return part.stack ?? String(part);
      try {
        return JSON.stringify(part) ?? String(part);
      } catch {
        return String(part);
      }
    })
    .join(" ");
const say = (level) => (...parts) => host.log(level, words(parts));
globalThis.console = { debug: say("info"), log: say("info"), info: say("info"), warn: say("warn"), error: say("error") };

// Time in a script is the game's: it starts at the same moment in every run and moves with the ticks.
const RealDate = Date;
let now = RealDate.UTC(2000, 0, 1);
globalThis.Date = class Date extends RealDate {
  constructor(...given) {
    super(...(given.length === 0 ? [now] : given));
  }
  static now() {
    return now;
  }
};
/** For the host, once a tick. */
export const __pass = (dt) => {
  now += dt * 1000;
};

// These depend on the wall clock, on when memory is collected, or on other threads.
for (const name of ["WeakRef", "FinalizationRegistry", "Temporal", "WebAssembly", "Atomics", "SharedArrayBuffer"]) {
  delete globalThis[name];
}
