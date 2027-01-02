use super::*;
use crate::Realm;
use serde_json::json;

fn document() -> Realm {
    Realm::new(&json!({"virtualTime":true,"selectors":{}, "nodes":[]})).unwrap()
}

fn eval(cx: &mut Context, code: &str) -> String {
    let value = cx.eval(Source::from_bytes(code)).unwrap();
    cx.run_jobs().unwrap();
    value.to_string(cx).unwrap().to_std_string_escaped()
}

#[test]
fn timeline_samples_once_per_task_without_requesting_frames() {
    let cx = &mut document().cx;
    eval(
        cx,
        r#"
        const timestamps=[];
        for (const ms of [1,16,17,32,34,250]) {
            setTimeout(()=>{
                const value=document.timeline.currentTime;
                timestamps.push(value);
                queueMicrotask(()=>{if (document.timeline.currentTime!==value) timestamps.push(-1)});
            },ms);
        }
    "#,
    );
    pump(cx, 250).unwrap();
    assert_eq!(next_delay(cx), None);
    assert_eq!(
        eval(cx, "timestamps.map(Math.round).join(',')"),
        "0,0,17,17,33,250"
    );
}

#[test]
fn microtasks_cancel_an_entry_in_the_snapshot_and_defer_new_entries() {
    let cx = &mut document().cx;
    eval(
        cx,
        r#"
        const log = [];
        requestAnimationFrame(function(t) {
            'use strict';
            if(this === undefined && document.timeline.currentTime === t) log.push('A');
            requestAnimationFrame(() => log.push('G'));
            Promise.resolve().then(() => {
                log.push('B');
                cancelAnimationFrame(id);
                requestAnimationFrame(() => log.push('H'));
            });
            queueMicrotask(() => log.push('C'));
            setTimeout(() => log.push('F'),0);
        });
        const id = requestAnimationFrame(() => log.push('X'));
        const f = () => log.push('D');
        requestAnimationFrame(f);
        requestAnimationFrame(f);
        requestAnimationFrame(() => log.push('E'));
    "#,
    );
    assert_eq!(next_delay(cx), Some(16666));
    pump(cx, 16).unwrap();
    assert_eq!(eval(cx, "log.length"), "0");
    pump(cx, 17).unwrap();
    assert_eq!(eval(cx, "log.join('')"), "ABCDDEF");
    pump(cx, 34).unwrap();
    assert_eq!(eval(cx, "log.join('')"), "ABCDDEFGH");
    assert_eq!(next_delay(cx), None);
}

#[test]
fn timer_between_frames_and_legacy_time_origin() {
    let cx = &mut document().cx;
    eval(
        cx,
        r#"
        let log = "", standard;
        setTimeout(() => log += "T", 17);
        requestAnimationFrame(t => {
            standard = t;
            if (t === performance.now() && t === document.timeline.currentTime) log += "A";
            setTimeout(() => log += "U", 1);
            requestAnimationFrame(t => { if (t > standard) log += "B" });
        });
        webkitRequestAnimationFrame(t => {
            if (Math.abs(t - performance.timeOrigin - standard) < 0.001) log += "L"
        });
        webkitCancelAnimationFrame(requestAnimationFrame(() => log += 'X'));
    "#,
    );
    pump(cx, 17).unwrap();
    assert_eq!(next_delay(cx), Some(666));
    assert_eq!(eval(cx, "log"), "ALT");
    pump(cx, 18).unwrap();
    assert_eq!(eval(cx, "log"), "ALTU");
    pump(cx, 34).unwrap();
    assert_eq!(eval(cx, "log"), "ALTUB");
}

#[test]
fn hidden_document_runs_timers_and_resumes_one_frame() {
    let mut page = document();
    eval(
        &mut page.cx,
        r#"
        let seen = [];
        document.addEventListener('visibilitychange', () => seen.push(document.visibilityState));
        requestAnimationFrame(() => seen.push(document.hidden ? "bad" : "frame"));
        setTimeout(() => seen.push(document.hidden ? "timer" : "bad"), 85);
    "#,
    );
    for visible in [false, false] {
        page.execute(&json!({"visible":visible})).unwrap();
    }
    assert_eq!(next_delay(&page.cx), Some(85000));
    pump(&mut page.cx, 85).unwrap();
    assert_eq!(next_delay(&page.cx), None);
    page.execute(&json!({"visible":true})).unwrap();
    pump(&mut page.cx, 100).unwrap();
    assert_eq!(eval(&mut page.cx, "seen"), "hidden,timer,visible,frame");
}

#[test]
fn exceptions_are_reported_without_skipping_following_callbacks() {
    let cx = &mut document().cx;
    eval(
        cx,
        r#"
        const failure = new Error("bad frame");
        let count = 0;
        window.addEventListener('error', e => {
            if(e.error === failure && e.target === window) count++;
            throw Error("nested");
        });
        window.onerror = (message, url, line, column, error) => { if(error === failure) count++; };
        requestAnimationFrame(()=>{throw failure});
        requestAnimationFrame(()=>count++);
    "#,
    );
    pump(cx, 17).unwrap();
    assert_eq!(eval(cx, "count"), "3");
}

#[test]
fn argument_checks_and_id_coercion() {
    let cx = &mut document().cx;
    for code in [
        "requestAnimationFrame()",
        "requestAnimationFrame('bad')",
        "cancelAnimationFrame()",
        "cancelAnimationFrame(1n)",
    ] {
        assert!(cx.eval(Source::from_bytes(code)).is_err(), "{code}");
    }
    assert_eq!(
        eval(
            cx,
            "[requestAnimationFrame.length, cancelAnimationFrame.length, requestAnimationFrame(()=>{})]"
        ),
        "1,1,1"
    );
    eval(cx, "cancelAnimationFrame(4294967297.9)");
    assert_eq!(next_delay(cx), None);
}
