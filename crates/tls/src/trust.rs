use std::{io, path::Path, process::Command};
pub trait Runner {
    fn run(&mut self, command: Command) -> io::Result<bool>;
}
pub struct System;
impl Runner for System {
    fn run(&mut self, mut command: Command) -> io::Result<bool> {
        Ok(command.status()?.success())
    }
}
fn security(args: &[&str], path: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/security");
    cmd.args(args).arg(path);
    cmd
}
pub fn install_command(path: &Path) -> Command {
    security(
        &[
            "add-trusted-cert",
            "-d",
            "-r",
            "trustRoot",
            "-p",
            "ssl",
            "-k",
            "/Library/Keychains/System.keychain",
        ],
        path,
    )
}
pub fn uninstall_command(path: &Path) -> Command {
    security(&["remove-trusted-cert", "-d"], path)
}
pub fn verify_command(path: &Path) -> Command {
    security(&["verify-cert", "-p", "ssl", "-c"], path)
}
pub fn install_ca(runner: &mut impl Runner, path: &Path) -> io::Result<bool> {
    runner.run(install_command(path))
}
pub fn uninstall_ca(runner: &mut impl Runner, path: &Path) -> io::Result<bool> {
    runner.run(uninstall_command(path))
}
pub fn verify_ca_trusted(runner: &mut impl Runner, path: &Path) -> io::Result<bool> {
    runner.run(verify_command(path))
}
