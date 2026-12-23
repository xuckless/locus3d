//! What a script host would need of QuickJS besides speed: the line of an error thrown inside a
//! function, and a way to end an endless loop and go on using the engine.

use rquickjs::{CatchResultExt, CaughtError, Context, Runtime};

#[test]
fn errors_have_lines_and_endless_loops_can_be_ended() {
    let cases = [
        (
            "error",
            "function hit(enemy) {\n  enemy.health -= 1;\n}\nhit(null);",
            "hit (eval_script:2:",
        ),
        // An ended loop names the function; its position is not the loop's.
        (
            "endless loop",
            "function tick() {\n  for (;;) {}\n}\ntick();",
            "tick (eval_script:",
        ),
    ];
    let runtime = Runtime::new().unwrap();
    let context = Context::full(&runtime).unwrap();
    for (name, source, place) in cases {
        // QuickJS asks this now and then while it runs; true ends the script.
        let mut polls = 0;
        runtime.set_interrupt_handler(Some(Box::new(move || {
            polls += 1;
            polls > 3
        })));
        let stack = context.with(|ctx| match ctx.eval::<(), _>(source).catch(&ctx) {
            Err(CaughtError::Exception(error)) => error.stack().unwrap(),
            other => panic!("{name}: {other:?}"),
        });
        runtime.set_interrupt_handler(None);
        assert!(stack.contains(place), "{name}: {stack}");
        assert_eq!(
            context.with(|ctx| ctx.eval::<i32, _>("40 + 2")).unwrap(),
            42,
            "{name}"
        );
    }
}
