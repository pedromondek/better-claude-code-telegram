use super::{Setup, Stop};
use crate::files::FileFailure;
use crate::messages::Messages;
use crate::setup_files::{switch_name, write_auto_update};
use crate::update::{keep_switch_auto_update, registered_marketplace, switch_record_file};

impl Setup<'_> {
    pub(super) fn sync_auto_update(&mut self, on: bool, messages: &Messages) -> Result<(), Stop> {
        let source = registered_marketplace(&self.marketplace_listing());
        let written = write_auto_update(
            &self.paths.settings_file,
            &self.paths.app_dir,
            on,
            source.as_ref(),
            &mut self.journal,
            messages,
        )
        .map_err(|error| Stop::Failed(error.message(messages)))?;

        if written {
            self.output
                .printer(messages)
                .success(&(messages.auto_update_applied)(
                    switch_name(&messages.auto_update, on),
                    &self.paths.settings_file.to_string_lossy(),
                ));
        }

        self.keep_switch_auto_update(on, messages)
    }

    fn keep_switch_auto_update(&mut self, on: bool, messages: &Messages) -> Result<(), Stop> {
        let record = switch_record_file(&self.paths.app_dir);
        let not_saved = |failure: FileFailure| Stop::Failed(failure.message(messages));

        if record.is_file() {
            self.journal
                .track_file(&record)
                .map_err(|_| not_saved(FileFailure::NotSaved(record.clone())))?;
        }

        keep_switch_auto_update(&self.paths.app_dir, on).map_err(not_saved)
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use serde_json::{Value, json};

    use super::*;
    use crate::install::System;
    use crate::locale::Locale;
    use crate::messages::messages_for;

    const RECORD: &str = r#"{"source":"o/r#stable","autoUpdate":true,"plugins":[]}"#;

    fn in_setup<T>(home: &Path, work: impl FnOnce(&mut Setup<'_>) -> T) -> T {
        let var = |_: &str| None::<OsString>;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut setup = Setup::new(
            &var,
            home.to_path_buf(),
            System::new(Vec::new()),
            &mut out,
            &mut err,
        );

        work(&mut setup)
    }

    fn record_in(home: &Path) -> PathBuf {
        switch_record_file(&home.join(".claude/better-claude-code-telegram"))
    }

    fn with_record(home: &Path) -> PathBuf {
        let record = record_in(home);

        fs::create_dir_all(record.parent().unwrap()).unwrap();
        fs::write(&record, RECORD).unwrap();

        record
    }

    #[test]
    fn saves_the_auto_update_in_the_switch_record_and_undoes_it_with_the_setup() {
        let folder = tempfile::tempdir().unwrap();
        let record = with_record(folder.path());

        in_setup(folder.path(), |setup| {
            assert!(
                setup
                    .sync_auto_update(false, messages_for(Locale::EnUs))
                    .is_ok()
            );

            let saved: Value = serde_json::from_str(&fs::read_to_string(&record).unwrap()).unwrap();

            assert_eq!(saved["autoUpdate"], json!(false));

            setup.journal.undo_all(&mut |_| {}, &mut |_, _| {});
        });

        assert_eq!(fs::read_to_string(&record).unwrap(), RECORD);
    }

    #[test]
    fn fails_with_not_saved_when_the_switch_record_cannot_be_read() {
        let folder = tempfile::tempdir().unwrap();
        let record = with_record(folder.path());

        fs::set_permissions(&record, fs::Permissions::from_mode(0o000)).unwrap();

        let result = in_setup(folder.path(), |setup| {
            setup.sync_auto_update(false, messages_for(Locale::EnUs))
        });

        fs::set_permissions(&record, fs::Permissions::from_mode(0o600)).unwrap();

        assert!(matches!(
            result,
            Err(Stop::Failed(text)) if text == format!("Could not save {}.", record.display())
        ));
        assert_eq!(fs::read_to_string(&record).unwrap(), RECORD);
    }

    #[test]
    fn saves_no_switch_record_when_there_is_none() {
        let folder = tempfile::tempdir().unwrap();

        let result = in_setup(folder.path(), |setup| {
            setup.sync_auto_update(false, messages_for(Locale::EnUs))
        });

        assert!(result.is_ok());
        assert!(!record_in(folder.path()).exists());
    }
}
