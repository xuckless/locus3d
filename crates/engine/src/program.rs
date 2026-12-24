//! Programs of the person's own that the engine starts. A variable of the machine names each. No file of a project can, as
//! opening a stranger's project would then run any program.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The program as the variable names it. It is not in the project, whichever way it is named and wherever its links lead.
pub fn outside(variable: &str, program: &Path, project: &Path) -> Result<PathBuf, String> {
    let failed = |why: &str| format!("{variable} names {}, {why}", program.display());
    if !program.is_absolute() {
        return Err(failed("which has to be a whole path"));
    }
    let whole = |path: &Path| path.canonicalize().ok();
    let found = whole(program).filter(|found| found.is_file());
    let found = found.ok_or_else(|| failed("which is not there"))?;
    let project = whole(project).ok_or("the project's directory is gone")?;
    let place = program.parent().and_then(whole);
    if found.starts_with(&project) || place.is_some_and(|place| place.starts_with(&project)) {
        return Err(failed(
            "which is within the project: no program of a project is started",
        ));
    }
    Ok(found)
}

/// It is to end with the thread that starts it, however that ends.
pub fn tie(command: &mut Command) {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        use std::os::unix::process::CommandExt;

        use rustix::process::{Signal, set_parent_process_death_signal};
        // SAFETY: between fork and exec only this one system call is made.
        unsafe {
            command.pre_exec(|| Ok(set_parent_process_death_signal(Some(Signal::KILL))?));
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let _ = command;
}
