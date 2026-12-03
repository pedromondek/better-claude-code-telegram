#[macro_export]
macro_rules! npm_package {
    () => {
        "@pedromondek/better-claude-code-telegram"
    };
}

#[macro_export]
macro_rules! setup_command {
    () => {
        concat!("npx ", $crate::npm_package!())
    };
}

#[macro_export]
macro_rules! repository_url {
    () => {
        "https://github.com/pedromondek/better-claude-code-telegram"
    };
}

pub const NPM_PACKAGE: &str = crate::npm_package!();
pub const SETUP_COMMAND: &str = crate::setup_command!();
pub const BCCT_SETUP_COMMAND: &str = "bcct setup";
pub const SKILL_PREFIX: &str = "/bcct:";
pub const REPOSITORY_URL: &str = crate::repository_url!();
pub const INSTALL_SCRIPT_POSIX: &str = "install.sh";
pub const INSTALL_SCRIPT_WINDOWS: &str = "install.ps1";

#[cfg(test)]
mod tests {
    use super::{
        BCCT_SETUP_COMMAND, INSTALL_SCRIPT_POSIX, INSTALL_SCRIPT_WINDOWS, NPM_PACKAGE,
        REPOSITORY_URL, SETUP_COMMAND, SKILL_PREFIX,
    };

    #[test]
    fn names_the_skills_after_the_bcct_plugin_and_the_setup_after_the_command() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../plugins/bcct/.claude-plugin/plugin.json"
        );
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

        assert_eq!(
            SKILL_PREFIX,
            format!("/{}:", manifest["name"].as_str().unwrap())
        );
        assert_eq!(BCCT_SETUP_COMMAND, "bcct setup");
        assert_eq!(
            crate::update::UPDATE_COMMAND.split(' ').next(),
            BCCT_SETUP_COMMAND.split(' ').next()
        );
    }

    #[test]
    fn finds_each_install_script_in_the_install_folder() {
        for name in [INSTALL_SCRIPT_POSIX, INSTALL_SCRIPT_WINDOWS] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../install")
                .join(name);

            assert!(path.is_file(), "{name}");
        }
    }

    #[test]
    fn the_repository_url_is_the_one_in_the_root_package_json() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../package.json");
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let url = manifest["repository"]["url"].as_str().unwrap();

        assert_eq!(
            url.trim_start_matches("git+").trim_end_matches(".git"),
            REPOSITORY_URL
        );
    }

    #[test]
    fn the_npm_package_is_the_name_in_the_root_package_json() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../package.json");
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

        assert_eq!(manifest["name"], NPM_PACKAGE);
    }

    #[test]
    fn the_setup_command_runs_the_package_through_npx() {
        assert_eq!(SETUP_COMMAND, format!("npx {NPM_PACKAGE}"));
    }
}
