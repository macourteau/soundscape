use std::{
    env,
    io::{Write, stderr},
    process::Command,
};

/// Runs a program that reads a file independently of our libraries, and returns what it prints.
/// Without the program there is nothing to compare: the test says so and goes on, except on the
/// build server, which has to have it.
pub(crate) fn run(program: &str, arguments: &[&str]) -> Option<Vec<u8>> {
    let Ok(output) = Command::new(program).args(arguments).output() else {
        assert!(env::var_os("CI").is_none(), "{program} is not installed");
        // Unlike `eprintln`, this is shown for tests that pass.
        writeln!(stderr(), "SKIPPED: {program} is not installed").expect("standard error");
        return None;
    };
    let complaint = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{program}: {complaint}");
    Some(output.stdout)
}
