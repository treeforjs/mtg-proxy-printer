//! The system's own programs the app runs: CUPS's `lp` and `lpstat`, and SANE's `scanimage`.
//! Inside a Flatpak they aren't in the sandbox, so they run on the system through
//! `flatpak-spawn --host`, and files they read go to them on their input instead.

use std::io::Write;
use std::process::{Command, Output, Stdio};

/// Whether the app is running in a Flatpak sandbox.
pub fn in_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

/// The program and arguments to run `program` with: itself, or through flatpak-spawn.
pub fn command_line(program: &str, flatpak: bool) -> (String, Vec<String>) {
    if flatpak { ("flatpak-spawn".into(), vec!["--host".into(), program.into()]) } else { (program.into(), Vec::new()) }
}

/// A command that runs `program` on the system.
pub fn command(program: &str) -> Command {
    let (cmd, first) = command_line(program, in_flatpak());
    let mut c = Command::new(cmd);
    c.args(first);
    c
}

/// Run `program` with `args`, with `input` on its standard input.
pub fn run(program: &str, args: &[String], input: Option<&[u8]>) -> std::io::Result<Output> {
    let mut c = command(program);
    c.args(args);
    let Some(input) = input else { return c.output() };
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input)?;
    }
    child.wait_with_output()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_programs_run_outside_a_flatpak() {
        assert_eq!(command_line("lp", false), ("lp".to_owned(), Vec::new()));
        assert_eq!(command_line("lp", true), ("flatpak-spawn".to_owned(), vec!["--host".to_owned(), "lp".to_owned()]));
    }
}
