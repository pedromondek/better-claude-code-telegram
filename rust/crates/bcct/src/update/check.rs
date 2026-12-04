use super::shown_source;
use crate::messages::UpdateTexts;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CheckPlan<'a> {
    pub(super) current: &'a str,
    pub(super) target: &'a str,
    pub(super) lagging_plugins: Option<&'a str>,
    pub(super) switch: Option<(Option<&'a str>, &'a str)>,
}

impl CheckPlan<'_> {
    pub(super) fn line(&self, texts: &UpdateTexts) -> String {
        let moves_binary = self.current != self.target;
        let moves_plugins = self.lagging_plugins.is_some() || self.switch.is_some();

        match (moves_binary, self.lagging_plugins, self.switch) {
            (true, _, _) if moves_plugins => (texts.check)(self.current, self.target),
            (true, _, _) => (texts.check_binary)(self.current, self.target),
            (false, Some(from), _) => (texts.check_plugins)(from, self.target),
            (false, None, Some((Some(from), to))) => {
                (texts.check_switch)(&shown_source(from), &shown_source(to))
            }
            (false, None, Some((None, to))) => (texts.check_switch_to)(&shown_source(to)),
            (false, None, None) => (texts.check_mode)(self.target),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::EN_US;

    const STABLE: &str = "o/r#stable";
    const UNSTABLE: &str = "o/r#unstable";

    fn plan<'a>(
        current: &'a str,
        lagging_plugins: Option<&'a str>,
        switch: Option<(Option<&'a str>, &'a str)>,
    ) -> String {
        CheckPlan {
            current,
            target: "0.3.0",
            lagging_plugins,
            switch,
        }
        .line(&EN_US.update)
    }

    #[test]
    fn says_plugins_and_binary_only_when_both_move() {
        let both = "Would update from 0.2.1 to 0.3.0 (plugins and binary).";

        assert_eq!(plan("0.2.1", Some("0.2.1"), None), both);
        assert_eq!(plan("0.2.1", None, Some((Some(STABLE), UNSTABLE))), both);
        assert_eq!(
            plan("0.2.1", None, None),
            "Would update the binary from 0.2.1 to 0.3.0."
        );
    }

    #[test]
    fn says_only_the_plugins_or_the_channel_when_the_binary_stays() {
        assert_eq!(
            plan("0.3.0", Some("0.2.1"), Some((Some(STABLE), UNSTABLE))),
            "Would update the plugins from 0.2.1 to 0.3.0."
        );
        assert_eq!(
            plan("0.3.0", None, Some((Some(STABLE), UNSTABLE))),
            "Would switch the channel: #stable → #unstable."
        );
        assert_eq!(
            plan("0.3.0", None, Some((None, STABLE))),
            "Would switch the channel to #stable."
        );
        assert_eq!(
            plan("0.3.0", None, None),
            "Would turn the update mode unstable, since 0.3.0 is a test version."
        );
    }
}
