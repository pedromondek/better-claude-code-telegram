use std::io;
use std::os::windows::process::CommandExt;
use std::process::Command;

use crate::user_path::{USER_PATH_VARIABLE, UserPath};

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const DETACH_FLAGS: u32 = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;

pub(crate) fn detach(command: &mut Command) {
    command.creation_flags(DETACH_FLAGS);
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RegistryUserPath;

impl UserPath for RegistryUserPath {
    fn read(&self) -> io::Result<Option<String>> {
        windows_env::get(USER_PATH_VARIABLE).map_err(io::Error::other)
    }

    fn write(&self, value: &str) -> io::Result<()> {
        windows_env::set_expand_string(USER_PATH_VARIABLE, value).map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detaches_without_a_console_in_a_new_process_group() {
        assert_eq!(DETACH_FLAGS & 0x0000_0008, 0x0000_0008);
        assert_eq!(DETACH_FLAGS & 0x0000_0200, 0x0000_0200);
    }

    #[test]
    fn reads_the_user_path_of_the_registry() {
        assert!(RegistryUserPath.read().is_ok());
    }
}
