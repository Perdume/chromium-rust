use super::*;

fn run(cx: &mut Context, text: &str) -> String {
    let value = cx.eval(Source::from_bytes(text)).unwrap();
    cx.run_jobs().unwrap();
    value.to_string(cx).unwrap().to_std_string_escaped()
}

fn fixture(script: &str, clamp: bool, repeats: usize, expr: &str, expected: &str) {
    let mut cx = context(true).unwrap();
    Coordinator::get(&mut cx).clamp_zero_interval = clamp;
    for _ in 0..repeats {
        run(&mut cx, script);
        pump(&mut cx, 100).unwrap();
        assert_eq!(next_delay(&cx), None);
        assert_eq!(run(&mut cx, expr), expected);
    }
}

const INTERVAL: &str = include_str!("../../tests/upstream/kSetIntervalScriptText.js");
const ZERO: &str = include_str!("../../tests/upstream/kSetInterval0ScriptText.js");
const EXPECTED: &str = "1,1,1,1,1,1,4,4";

#[test]
fn blink_timeout_zero() {
    fixture(
        include_str!("../../tests/upstream/kSetTimeout0ScriptText.js"),
        false,
        1,
        "elapsed",
        "0",
    );
}
#[test]
fn blink_interval_zero() {
    fixture(ZERO, false, 1, "elapsed", "0");
}
#[test]
fn blink_interval_feature_disabled() {
    fixture(ZERO, true, 1, "elapsed", "1");
}
#[test]
fn blink_timeout_nesting() {
    fixture(
        include_str!("../../tests/upstream/kSetTimeoutNestedScriptText.js"),
        false,
        1,
        "times",
        EXPECTED,
    );
}
#[test]
fn blink_interval_clamp() {
    fixture(INTERVAL, false, 1, "times", EXPECTED);
}
#[test]
fn blink_interval_resets() {
    fixture(INTERVAL, false, 2, "times", EXPECTED);
}

#[test]
fn fifo_microtasks_identity_and_exception_recovery() {
    let mut cx = context(true).unwrap();
    run(
        &mut cx,
        r#"
        let log = 'A', object = {};
        setTimeout(function (o, n) {
            'use strict';
            if (this === globalThis && o === object && n === 17) log += 'E';
            setTimeout("log += 'I'");
            queueMicrotask(() => {log += 'F'; throw Error('reported')});
            Promise.resolve().then(() => log += 'G');
            throw Error('reported');
        }, -7, object, 17);
        setTimeout(() => log += 'H', 2147483648);
        Promise.resolve().then(() => log += 'B');
        queueMicrotask(() => log += 'C');
        Promise.resolve().then(() => log += 'D');
    "#,
    );
    assert_eq!(run(&mut cx, "log"), "ABCD");
    pump(&mut cx, 0).unwrap();
    assert_eq!(run(&mut cx, "log"), "ABCDEFGHI");
}

#[test]
fn shared_ids_and_cancellation_during_callback() {
    let mut cx = context(true).unwrap();
    run(
        &mut cx,
        r#"
        let n = 0;
        clearInterval(setTimeout(() => n += 100));
        let repeat = setInterval(() => {
            n++;
            clearTimeout(repeat);
            queueMicrotask(() => clearTimeout(later));
        });
        let later = setTimeout(() => n += 10);
    "#,
    );
    pump(&mut cx, 1).unwrap();
    assert_eq!(next_delay(&cx), None);
    assert_eq!(run(&mut cx, "n"), "1");
}

#[test]
fn conversion_order_empty_handlers_and_arguments() {
    let mut cx = context(true).unwrap();
    assert_eq!(
        run(
            &mut cx,
            r#"
        let trace = '';
        let result = setTimeout({toString(){trace+='a'; return ''}},
                                {valueOf(){trace+='b'; return 1}});
        [trace, result, setTimeout.length, clearInterval.length, queueMicrotask.length]
    "#
        ),
        "ab,0,1,0,1"
    );
    for js in [
        "queueMicrotask(12)",
        "setInterval()",
        "setTimeout(()=>{}, 1n)",
        "clearTimeout(Symbol())",
    ] {
        assert!(cx.eval(Source::from_bytes(js)).is_err(), "{js}");
    }
    assert_eq!(next_delay(&cx), None);
}

#[test]
fn id_wrap_skips_active_handles_and_preserves_order() {
    let mut cx = context(true).unwrap();
    assert_eq!(run(&mut cx, "let s=''; setTimeout(()=>s+='a')"), "1");
    Coordinator::get(&mut cx).last_id = i32::MAX - 1;
    assert_eq!(run(&mut cx, "setTimeout(()=>s+='b')"), "2147483647");
    assert_eq!(run(&mut cx, "setTimeout(()=>s+='c')"), "2");
    pump(&mut cx, 0).unwrap();
    assert_eq!(run(&mut cx, "s"), "abc");
}

#[test]
fn skip_late_ticks_and_keep_phase() {
    let mut cx = context(true).unwrap();
    run(&mut cx, "setInterval(()=>{},10)");
    let queue = Coordinator::get(&mut cx);
    assert!(queue.take_ready(9999).is_none());
    assert!(queue.take_ready(29_800).is_some());
    assert_eq!(queue.deadline(), Some(40_000));
    assert!(queue.take_ready(70_020).is_some());
    assert_eq!(queue.deadline(), Some(80_000));
}

#[test]
fn virtual_budget_inclusive_and_consistent_with_date() {
    let mut cx = context(true).unwrap();
    run(
        &mut cx,
        "var stamp; setTimeout(()=>stamp=[performance.now(),Date.now()-performance.timeOrigin], 4294967305.9)",
    );
    pump(&mut cx, 8).unwrap();
    assert_eq!(next_delay(&cx), Some(9000));
    pump(&mut cx, 9).unwrap();
    assert_eq!(run(&mut cx, "stamp"), "9,9");
}

#[test]
fn zero_interval_yields_after_six_and_task_budget_is_enforced() {
    let mut cx = context(true).unwrap();
    run(&mut cx, "var count = 0; setInterval(() => count++)");
    pump(&mut cx, 0).unwrap();
    assert_eq!(run(&mut cx, "count"), "6");
    assert_eq!(next_delay(&cx), Some(4_000));
    assert!(pump(&mut cx, 20_000).is_err());
    assert_eq!(run(&mut cx, "count"), "4102");
}
