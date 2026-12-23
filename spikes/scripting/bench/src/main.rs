//! Hand-run comparison of embedded JavaScript engines on one script.
//! `js-bench [rounds]` starts each engine in its own process, round robin, and prints medians.

use js_bench::{Js, jsc, lumen_engine, quickjs, v8_engine, world};
use lumen::bytecode::Tier;
use std::{
    collections::BTreeMap,
    env, fs, iter,
    process::Command,
    time::{Duration, Instant},
};

type Make = fn() -> Box<dyn Js>;
/// Name, constructor, environment.
type Row = (&'static str, Make, &'static [(&'static str, &'static str)]);
/// The no-JIT rows stand in for platforms that forbid one.
const ENGINES: [Row; 7] = [
    (
        "lumen",
        || Box::new(lumen_engine::Lumen::new(Tier::Jit)),
        &[],
    ),
    ("jsc", || Box::new(jsc::Jsc::create()), &[]),
    ("quickjs", || Box::new(quickjs::QuickJs::create()), &[]),
    (
        "lumen-nojit",
        || Box::new(lumen_engine::Lumen::new(Tier::Bytecode)),
        &[],
    ),
    (
        "jsc-nojit",
        || Box::new(jsc::Jsc::create()),
        &[("JSC_useJIT", "0")],
    ),
    ("v8", || Box::new(v8_engine::V8::new("")), &[]),
    (
        "v8-nojit",
        || Box::new(v8_engine::V8::new("--jitless")),
        &[],
    ),
];

const SOURCE: &str = include_str!("../script.js");
const DT: f64 = 1.0 / 60.0;
const ENTITIES: usize = 10_000;
/// Fresh engines per process, after the first.
const RESTARTS: usize = 20;
const WARM_UP: usize = 60;
const TICKS: usize = 40;

fn timed<T>(run: impl FnOnce() -> T) -> (Duration, T) {
    let start = Instant::now();
    let value = run();
    (start.elapsed(), value)
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e3
}

/// Private memory in MiB: shared library code would otherwise count against JavaScriptCore only.
fn memory() -> f64 {
    let rollup = fs::read_to_string("/proc/self/smaps_rollup").expect("Linux");
    let private = rollup.lines().filter(|line| line.starts_with("Private_"));
    private
        .filter_map(|line| line.split_whitespace().nth(1)?.parse::<f64>().ok())
        .sum::<f64>()
        / 1024.0
}

/// Creates an engine, evaluates the script, runs one tick over ten entities.
fn start(make: Make) -> (Box<dyn Js>, [f64; 3]) {
    world::reset(10);
    let (create, mut js) = timed(make);
    let (eval, ()) = timed(|| js.eval(SOURCE));
    let (first, ()) = timed(|| js.call("tickBulk", DT));
    (js, [ms(create), ms(eval), ms(first)])
}

fn measure(make: Make) -> Vec<(&'static str, f64)> {
    let before = memory();
    let (js, cold) = start(make);
    let started = memory() - before;
    drop(js);
    let warm: Vec<_> = (0..RESTARTS).map(|_| start(make).1).collect();
    let part = |i: usize| median(warm.iter().map(|times| times[i]).collect());
    let mut rows = vec![
        ("1 cold create+eval+tick ms", cold.iter().sum()),
        ("2 create ms", part(0)),
        ("3 eval ms", part(1)),
        ("4 first tick ms", part(2)),
        (
            "5 eval+first tick ms",
            median(warm.iter().map(|t| t[1] + t[2]).collect()),
        ),
        ("9 MiB after start", started),
    ];
    let ticks = [
        ("tickBulk", "6 bulk 10k tick ms", "A checksum bulk"),
        ("tickEach", "7 per-entity 10k tick ms", "B checksum each"),
    ];
    for (function, label, check) in ticks {
        let (mut js, _) = start(make);
        world::reset(ENTITIES);
        let mut tick = || ms(timed(|| js.call(function, DT)).0);
        iter::repeat_with(&mut tick).take(WARM_UP).for_each(drop);
        rows.push((
            label,
            median(iter::repeat_with(&mut tick).take(TICKS).collect()),
        ));
        rows.push((check, world::checksum()));
    }
    rows.push(("8 MiB after both tick runs", memory() - before));
    rows
}

fn strip_types() -> f64 {
    let strip = || {
        let handler =
            swc_common::errors::Handler::with_emitter_writer(Box::new(std::io::sink()), None);
        let options = swc_ts_fast_strip::Options::default();
        swc_ts_fast_strip::operate(&Default::default(), &handler, SOURCE.into(), options).unwrap()
    };
    median((0..RESTARTS).map(|_| ms(timed(strip).0)).collect())
}

fn main() {
    let argument = env::args().nth(1).unwrap_or_else(|| "10".into());
    if let Some((_, make, _)) = ENGINES.iter().find(|(name, ..)| *name == argument) {
        for (label, value) in measure(*make) {
            println!("{label}\t{value}");
        }
        return;
    }
    let rounds: usize = argument.parse().expect("a number of rounds");
    let mut results = BTreeMap::<String, BTreeMap<&str, Vec<f64>>>::new();
    for _ in 0..rounds {
        for (name, _, variables) in ENGINES {
            let program = env::current_exe().unwrap();
            let output = Command::new(program)
                .arg(name)
                .envs(variables.iter().copied())
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            for line in String::from_utf8(output.stdout).unwrap().lines() {
                let (label, value) = line.split_once('\t').unwrap();
                results
                    .entry(label.into())
                    .or_default()
                    .entry(name)
                    .or_default()
                    .push(value.parse().unwrap());
            }
        }
    }
    let load = fs::read_to_string("/proc/loadavg").unwrap();
    println!(
        "{rounds} rounds, median (min..max); load average now {}",
        load.trim()
    );
    for (label, engines) in results {
        println!("{label}");
        for (name, _, _) in ENGINES {
            let values = &engines[name];
            let (min, max) = values
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            println!(
                "  {name:<12} {:>10.3}  ({min:.3}..{max:.3})",
                median(values.clone())
            );
        }
    }
    println!(
        "TypeScript stripping of the same source (swc): {:.3} ms",
        strip_types()
    );
}
