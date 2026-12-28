//! The runner run for real: this program runs itself again as a test program of each kind (`KOMPOZ_TEST_RUNNER_CASE`
//! says which) and checks what that one printed and how it ended — the tests the arguments name, a failure's exit
//! code, and a test past its deadline: the program ended with its name, its last step and, where the platform
//! reads them, the stacks of the test's thread and of another, each at the function it waits in.

use kompoz_test_runner::{Runner, TIMED_OUT_EXIT_CODE, step};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

const CASE: &str = "KOMPOZ_TEST_RUNNER_CASE";

// ---- The programs run again ----

fn passes() {}

fn fails() {
    panic!("as it should");
}

#[inline(never)]
fn waits_for_what_never_comes() {
    step("waiting for what never comes");
    loop {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[inline(never)]
fn a_helper_parked_for_good() {
    loop {
        std::thread::park();
    }
}

fn hangs() {
    let _ = std::thread::Builder::new().name("helper".into()).spawn(a_helper_parked_for_good);
    waits_for_what_never_comes();
}

fn child(case: &str) {
    match case {
        "mixed" => kompoz_test_runner::run(&[("passes", passes), ("fails", fails), ("passes_too", passes)]),
        "hangs" => {
            let runner = Runner::new().deadline(Duration::from_secs(60)).deadline_of("hangs", Duration::from_secs(1));
            runner.run(&[("passes", passes), ("hangs", hangs), ("never_reached", passes)]).exit_if_failed();
        }
        "driven" => {
            // (a program that drives its run: a closure over its own state, a skip, a failure of its own)
            let mut seen = Vec::new();
            let mut run = Runner::new().start();
            run.test("first", || seen.push(1));
            run.skip("second", "no tool for it here");
            run.test("third", || seen.push(3));
            if seen != [1, 3] {
                run.fail("the tests ran in order");
            }
            run.fail("a requirement of the whole program");
            run.finish().exit_if_failed();
        }
        other => panic!("no such case: {other}"),
    }
}

// ---- The checks ----

fn again(case: &str, arguments: &[&str]) -> (Output, String, String) {
    let program = std::env::current_exe().expect("this program's path");
    let output = Command::new(program)
        .args(arguments)
        .env(CASE, case)
        .env_remove(kompoz_test_runner::DEADLINE_ENV)
        .output()
        .expect("this program run again");
    let (out, err) = (String::from_utf8_lossy(&output.stdout).into(), String::from_utf8_lossy(&output.stderr).into());
    (output, out, err)
}

fn tests_run_in_order_and_a_failure_exits_with_1() {
    let (output, out, _) = again("mixed", &[]);
    assert_eq!(output.status.code(), Some(1), "{out}");
    assert_eq!(out, "ok     passes\nFAILED fails\nok     passes_too\n\n3 run, 1 failed\n");
}

fn the_arguments_name_the_tests_to_run() {
    let (output, out, _) = again("mixed", &["passes", "--nocapture"]);
    assert_eq!(output.status.code(), Some(0), "{out}");
    assert_eq!(out, "ok     passes\nok     passes_too\n\n2 run, 0 failed\n");
    let (output, out, _) = again("mixed", &["none_of_them"]);
    assert_eq!((output.status.code(), out.as_str()), (Some(0), "\n0 run, 0 failed\n"));
}

fn a_program_drives_its_own_run() {
    let (output, out, _) = again("driven", &[]);
    assert_eq!(output.status.code(), Some(1), "{out}");
    assert_eq!(
        out,
        "ok     first\nskipped second: no tool for it here\nok     third\n\
         FAILED a requirement of the whole program\n\n2 run, 1 failed\n"
    );
}

fn a_test_past_its_deadline_ends_the_program_with_its_threads() {
    let started = Instant::now();
    let (output, out, err) = again("hangs", &[]);
    let took = started.elapsed();
    println!("{err}");
    assert_eq!(output.status.code(), Some(TIMED_OUT_EXIT_CODE), "{out}\n{err}");
    // (the tests before it ran; none after it)
    assert_eq!(out, "ok     passes\n");
    assert!(err.contains("TIMED OUT hangs: still running after 1 s"), "{err}");
    assert!(err.contains("its last step: waiting for what never comes"), "{err}");
    // (its own deadline, not the program's 60 s; the dump waits 2 s at most for a thread)
    assert!(took >= Duration::from_secs(1) && took < Duration::from_secs(40), "{took:?}");
    if !kompoz_test_runner::THREAD_STACKS {
        assert!(err.contains("the threads' stacks aren't read"), "{err}");
        return;
    }
    assert!(err.contains("the test's thread"), "{err}");
    let named = ["waits_for_what_never_comes", "a_helper_parked_for_good"].map(|function| err.contains(function));
    // On Linux each stack names the function its thread waits in. macOS's unwinder isn't promised to cross a
    // signal's frame on every version: what it gave is printed above, and said here.
    if cfg!(target_os = "macos") {
        println!("  (macOS: the stacks name the test's function: {}, the helper's: {})", named[0], named[1]);
    } else {
        assert_eq!(named, [true, true], "{err}");
        assert!(err.contains("\"helper\""), "{err}");
    }
}

fn main() {
    if let Ok(case) = std::env::var(CASE) {
        return child(&case);
    }
    // (Miri runs no other program)
    if cfg!(miri) {
        return println!("skipped: the runner's checks run it as a program");
    }
    kompoz_test_runner::run(&[
        ("tests_run_in_order_and_a_failure_exits_with_1", tests_run_in_order_and_a_failure_exits_with_1),
        ("the_arguments_name_the_tests_to_run", the_arguments_name_the_tests_to_run),
        ("a_program_drives_its_own_run", a_program_drives_its_own_run),
        (
            "a_test_past_its_deadline_ends_the_program_with_its_threads",
            a_test_past_its_deadline_ends_the_program_with_its_threads,
        ),
    ]);
}
