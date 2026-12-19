//! Spotlight's local command palette. Input only selects a built-in action.

pub const COUNT: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Windows,
    Mission,
    Control,
    Plugins,
    Spaces,
    Notifications,
    Settings,
}

impl Command {
    const ALL: [Self; COUNT] = [
        Self::Windows,
        Self::Mission,
        Self::Control,
        Self::Plugins,
        Self::Spaces,
        Self::Notifications,
        Self::Settings,
    ];

    pub fn keyword(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Mission => "mission",
            Self::Control => "control",
            Self::Plugins => "plugins",
            Self::Spaces => "spaces",
            Self::Notifications => "notifications",
            Self::Settings => "settings",
        }
    }

    /// Keep the executable paired with its flag. Do not pass the typed query.
    pub fn target(self) -> (&'static str, String) {
        match self {
            Self::Mission => ("muelle.exe", "--mission-control".into()),
            _ => (
                "muelle-settings.exe",
                format!("--center={}", self.keyword()),
            ),
        }
    }

    pub fn title<'a>(self, titles: &[&'a str; COUNT]) -> &'a str {
        titles[self as usize]
    }

    fn aliases(self) -> &'static [&'static str] {
        match self {
            Self::Windows => &[
                "окна",
                "окно",
                "переключение окон",
                "переключатель окон",
                "window switcher",
                "alt tab",
            ],
            Self::Mission => &[
                "обзор",
                "обзор окон",
                "все окна",
                "рабочие столы",
                "виртуальные столы",
                "mission control",
                "overview",
                "all windows",
                "desktops",
                "task view",
                "exposé",
                "expose",
            ],
            Self::Control => &[
                "центр",
                // Accept the Latin p at the end when switching keyboard layouts.
                "центp",
                "центр управления",
                "пункт управления",
                "панель управления",
                "center",
                "control center",
                "control centre",
                "quick settings",
            ],
            Self::Plugins => &["плагины", "расширения", "extensions", "add-ons"],
            Self::Spaces => &["пространства", "раскладки", "workspaces", "layouts"],
            Self::Notifications => &[
                "уведомления",
                "центр уведомлений",
                "виджеты",
                "notification center",
                "notification centre",
                "widgets",
                "alerts",
            ],
            Self::Settings => &["настройки", "параметры", "preferences", "options"],
        }
    }
}

fn score(label: &str, query: &str) -> Option<u8> {
    if label == query {
        Some(0)
    } else if label.starts_with(query) {
        Some(1)
    } else if label.split_whitespace().any(|word| word.starts_with(query)) {
        Some(2)
    } else {
        label.contains(query).then_some(3)
    }
}

/// Keep the default order on equal scores, including for a bare `>`.
pub fn matches(text: &str, titles: &[&str; COUNT]) -> Vec<Command> {
    let query = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let mut ranked: Vec<_> = Command::ALL
        .into_iter()
        .filter_map(|command| {
            let title = command.title(titles).to_lowercase();
            let rank = [title.as_str(), command.keyword()]
                .into_iter()
                .chain(command.aliases().iter().copied())
                .filter_map(|label| score(label, &query))
                .min()?;
            Some((rank, command))
        })
        .collect();
    ranked.sort_by_key(|&(rank, _)| rank);
    ranked.into_iter().map(|(_, command)| command).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TITLES: [&str; 7] = [
        "Window Switcher",
        "Mission Control",
        "Control Center",
        "Plugins",
        "Spaces",
        "Notification Center",
        "Settings",
    ];

    #[test]
    fn discover_all_and_launch_only_known_pages() {
        assert_eq!(matches("", &TITLES), Command::ALL);
        for (page, arg) in Command::ALL.into_iter().zip([
            "--center=windows",
            "--mission-control",
            "--center=control",
            "--center=plugins",
            "--center=spaces",
            "--center=notifications",
            "--center=settings",
        ]) {
            let (program, argument) = page.target();
            assert_eq!(argument, arg);
            assert_eq!(
                program,
                if page == Command::Mission {
                    "muelle.exe"
                } else {
                    "muelle-settings.exe"
                }
            );
            assert_eq!(matches(page.keyword(), &TITLES)[0], page);
            assert_eq!(matches(page.title(&TITLES), &TITLES)[0], page);
        }
    }

    #[test]
    fn normalises_aliases_and_prefers_exact_over_word_or_substring_matches() {
        for (text, page) in [
            ("ОкнА", Command::Windows),
            ("switch", Command::Windows),
            ("центр", Command::Control),
            ("центp", Command::Control),
            ("center", Command::Control),
            ("центр   УВЕД", Command::Notifications),
            ("widget", Command::Notifications),
            ("плагины", Command::Plugins),
            ("пространства", Command::Spaces),
            ("workspaces", Command::Spaces),
            ("рабочие столы", Command::Mission),
            ("стол", Command::Mission),
            ("desktops", Command::Mission),
            ("Обзор", Command::Mission),
            ("обзор окон", Command::Mission),
            ("MISSION control", Command::Mission),
            ("exposé", Command::Mission),
            ("Настройки", Command::Settings),
            ("plug", Command::Plugins),
        ] {
            assert_eq!(matches(text, &TITLES)[0], page, "{text}");
        }
        assert_eq!(
            matches("center", &TITLES),
            [Command::Control, Command::Notifications]
        );
        for bad in [
            "cmd.exe",
            "--center=control",
            "--mission-control",
            "mission --quit",
            "mission && cmd.exe",
            "settings && foo",
            "окна;exit",
        ] {
            assert!(matches(bad, &TITLES).is_empty());
        }
    }

    #[test]
    fn also_matches_localised_title() {
        let german = [
            "Fenster",
            "Fensterübersicht",
            "Kontrollzentrum",
            "Plugins",
            "Spaces",
            "Mitteilungen",
            "Einstellungen",
        ];
        assert_eq!(matches("Einstell", &german), vec![Command::Settings]);
    }
}
