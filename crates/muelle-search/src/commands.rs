//! Spotlight's local command palette. User input only selects a known page.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Windows,
    Control,
    Plugins,
    Spaces,
    Notifications,
    Settings,
}

impl Command {
    const ALL: [Self; 6] = [
        Self::Windows,
        Self::Control,
        Self::Plugins,
        Self::Spaces,
        Self::Notifications,
        Self::Settings,
    ];

    pub fn keyword(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Control => "control",
            Self::Plugins => "plugins",
            Self::Spaces => "spaces",
            Self::Notifications => "notifications",
            Self::Settings => "settings",
        }
    }

    pub fn argument(self) -> String {
        format!("--center={}", self.keyword())
    }

    pub fn title<'a>(self, titles: &[&'a str; 6]) -> &'a str {
        titles[self as usize]
    }

    fn aliases(self) -> &'static [&'static str] {
        match self {
            Self::Windows => &[
                "окна",
                "окно",
                "переключение окон",
                "обзор окон",
                "переключатель окон",
                "window switcher",
                "mission control",
                "exposé",
                "expose",
                "alt tab",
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
            Self::Spaces => &["пространства", "рабочие столы", "desktops", "workspaces"],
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
pub fn matches(text: &str, titles: &[&str; 6]) -> Vec<Command> {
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

    const TITLES: [&str; 6] = [
        "Window Switcher",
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
            "--center=control",
            "--center=plugins",
            "--center=spaces",
            "--center=notifications",
            "--center=settings",
        ]) {
            assert_eq!(page.argument(), arg);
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
            ("рабочие столы", Command::Spaces),
            ("Настройки", Command::Settings),
            ("plug", Command::Plugins),
            ("стол", Command::Spaces),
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
            "Kontrollzentrum",
            "Plugins",
            "Spaces",
            "Mitteilungen",
            "Einstellungen",
        ];
        assert_eq!(matches("Einstell", &german), vec![Command::Settings]);
    }
}
