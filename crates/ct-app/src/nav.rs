#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavTabId {
    Home,
    Files,
    Git,
    Terminal,
    Tasks,
    Docker,
    Ports,
    Review,
    Agents,
    Menu,
}

#[derive(Debug, Clone, Copy)]
pub struct NavTabSpec {
    pub digit: &'static str,
    pub id: NavTabId,
    pub label: &'static str,
}

pub const NAV_TABS: [NavTabSpec; 10] = [
    NavTabSpec {
        digit: "1",
        id: NavTabId::Home,
        label: "Home",
    },
    NavTabSpec {
        digit: "2",
        id: NavTabId::Files,
        label: "Files",
    },
    NavTabSpec {
        digit: "3",
        id: NavTabId::Git,
        label: "Git",
    },
    NavTabSpec {
        digit: "4",
        id: NavTabId::Terminal,
        label: "Terminal",
    },
    NavTabSpec {
        digit: "5",
        id: NavTabId::Tasks,
        label: "Tasks",
    },
    NavTabSpec {
        digit: "6",
        id: NavTabId::Docker,
        label: "Docker",
    },
    NavTabSpec {
        digit: "7",
        id: NavTabId::Ports,
        label: "Ports",
    },
    NavTabSpec {
        digit: "8",
        id: NavTabId::Review,
        label: "Review",
    },
    NavTabSpec {
        digit: "9",
        id: NavTabId::Agents,
        label: "Agents",
    },
    NavTabSpec {
        digit: "0",
        id: NavTabId::Menu,
        label: "Menu",
    },
];

impl NavTabId {
    pub fn spec(self) -> NavTabSpec {
        NAV_TABS
            .iter()
            .copied()
            .find(|tab| tab.id == self)
            .unwrap_or(NAV_TABS[0])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePopover {
    None,
    Profile,
    Layout,
    AgentPicker,
}

pub fn format_spaced_title(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        out.push(ch);
        if chars.peek().is_some() {
            out.push(' ');
        }
    }
    out
}
