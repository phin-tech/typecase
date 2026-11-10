//! The leader key: a tree of named actions behind one key, in the style of Spacemacs and Doom Emacs.
//!
//! The app supplies the tree as [`Binding`]s and hands each key to a [`Leader`], which says whether the
//! menu stays open or which action to run. [`Leader::menu`] is what a which-key panel shows. Nothing here
//! draws or knows about windows, so a headless editor can use it and it tests without one.

/// One key in the tree: a group of further keys, or a named action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binding {
    Group {
        label: String,
        children: Vec<(char, Binding)>,
    },
    Action {
        label: String,
        /// What the app runs. The leader never interprets it.
        name: String,
    },
}

impl Binding {
    pub fn group(label: &str, children: Vec<(char, Binding)>) -> Self {
        Self::Group {
            label: label.to_string(),
            children,
        }
    }

    pub fn action(label: &str, name: &str) -> Self {
        Self::Action {
            label: label.to_string(),
            name: name.to_string(),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Group { label, .. } | Self::Action { label, .. } => label,
        }
    }

    pub fn is_group(&self) -> bool {
        matches!(self, Self::Group { .. })
    }

    /// What `key` leads to from here.
    pub fn child(&self, key: char) -> Option<&Binding> {
        match self {
            Self::Group { children, .. } => children
                .iter()
                .find(|(candidate, _)| *candidate == key)
                .map(|(_, binding)| binding),
            Self::Action { .. } => None,
        }
    }

    /// Every action's name, in the order the tree lists them, so an app can check it knows each one.
    pub fn action_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        self.collect_names(&mut names);
        names
    }

    /// Every action with the keys that reach it, in the order the tree lists them, for a list of them all such as a
    /// command palette or a help sheet.
    pub fn entries(&self) -> Vec<Entry> {
        let mut entries = Vec::new();
        self.collect_entries(&mut Vec::new(), &mut Vec::new(), &mut entries);
        entries
    }

    fn collect_entries(
        &self,
        keys: &mut Vec<char>,
        groups: &mut Vec<String>,
        entries: &mut Vec<Entry>,
    ) {
        match self {
            Self::Group { children, .. } => {
                for (key, child) in children {
                    keys.push(*key);
                    if let Self::Group { label, .. } = child {
                        groups.push(label.clone());
                    }
                    child.collect_entries(keys, groups, entries);
                    if child.is_group() {
                        groups.pop();
                    }
                    keys.pop();
                }
            }
            Self::Action { label, name } => entries.push(Entry {
                keys: keys.clone(),
                label: label.clone(),
                name: name.clone(),
                groups: groups.clone(),
            }),
        }
    }

    fn collect_names(&self, names: &mut Vec<String>) {
        match self {
            Self::Group { children, .. } => children
                .iter()
                .for_each(|(_, child)| child.collect_names(names)),
            Self::Action { name, .. } => names.push(name.clone()),
        }
    }
}

/// An action in the tree and how to reach it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Entry {
    /// The keys after the leader.
    pub keys: Vec<char>,
    pub label: String,
    pub name: String,
    /// The labels of the groups it's in, outermost first, without the tree's own.
    pub groups: Vec<String>,
}

impl Entry {
    /// The keys as they're written, after `leader`: `SPC f s`. A space is `SPC`, as Spacemacs writes it.
    pub fn shortcut(&self, leader: &str) -> String {
        std::iter::once(leader.to_string())
            .chain(self.keys.iter().map(|key| match key {
                ' ' => "SPC".to_string(),
                key => key.to_string(),
            }))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// One line of the which-key panel.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Item {
    pub key: char,
    pub label: String,
    pub is_group: bool,
}

/// What the which-key panel shows at the current point in the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Menu {
    /// The keys pressed so far after the leader.
    pub path: String,
    pub items: Vec<Item>,
}

/// What a key pressed in the open menu did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    /// It opened a group, and the menu stays open.
    Pending,
    /// It chose an action, and the menu has closed.
    Run(String),
    /// Nothing is bound to it, so the menu has closed, as which-key's does.
    Unbound,
}

/// The leader menu's state: the tree and how far into it the keys have gone.
#[derive(Clone, Debug, Default)]
pub struct Leader {
    root: Option<Binding>,
    /// The keys pressed since the leader, while the menu is open.
    path: Option<Vec<char>>,
}

impl Leader {
    pub fn new(root: Binding) -> Self {
        Self {
            root: Some(root),
            path: None,
        }
    }

    pub fn root(&self) -> Option<&Binding> {
        self.root.as_ref()
    }

    /// Replaces the tree and closes the menu, since the keys pressed may not mean anything in the new one.
    pub fn set_root(&mut self, root: Binding) {
        self.root = Some(root);
        self.path = None;
    }

    /// Opens the menu at the top of the tree. Without a tree there is nothing to show, so it stays shut
    /// and this says so.
    pub fn open(&mut self) -> bool {
        self.path = self.root.as_ref().map(|_| Vec::new());
        self.is_open()
    }

    pub fn is_open(&self) -> bool {
        self.path.is_some()
    }

    pub fn close(&mut self) {
        self.path = None;
    }

    /// Takes a key while the menu is open.
    pub fn press(&mut self, key: char) -> Press {
        let Some(path) = self.path.as_mut() else {
            return Press::Unbound;
        };
        path.push(key);
        match self.node().cloned() {
            Some(Binding::Group { .. }) => Press::Pending,
            Some(Binding::Action { name, .. }) => {
                self.close();
                Press::Run(name)
            }
            None => {
                self.close();
                Press::Unbound
            }
        }
    }

    /// Goes up one group, closing the menu from the top. Says whether it is still open.
    pub fn back(&mut self) -> bool {
        if let Some(path) = self.path.as_mut()
            && path.pop().is_none()
        {
            self.close();
        }
        self.is_open()
    }

    /// The which-key panel's contents, while the menu is open.
    pub fn menu(&self) -> Option<Menu> {
        let path = self.path.as_ref()?;
        let Binding::Group { children, .. } = self.node()? else {
            return None;
        };
        Some(Menu {
            path: path.iter().collect(),
            items: children
                .iter()
                .map(|(key, binding)| Item {
                    key: *key,
                    label: binding.label().to_string(),
                    is_group: binding.is_group(),
                })
                .collect(),
        })
    }

    fn node(&self) -> Option<&Binding> {
        let mut node = self.root.as_ref()?;
        for key in self.path.as_ref()? {
            node = node.child(*key)?;
        }
        Some(node)
    }
}

#[cfg(test)]
mod tests {
    use super::{Binding, Leader, Press};

    fn tree() -> Binding {
        Binding::group(
            "leader",
            vec![
                (
                    'f',
                    Binding::group(
                        "file",
                        vec![
                            ('s', Binding::action("save", "file.save")),
                            ('o', Binding::action("open", "file.open")),
                        ],
                    ),
                ),
                ('q', Binding::action("quit", "app.quit")),
            ],
        )
    }

    #[test]
    fn a_group_then_an_action_runs_the_action_and_closes_the_menu() {
        let mut leader = Leader::new(tree());
        assert!(leader.open());
        assert_eq!(leader.press('f'), Press::Pending);
        assert_eq!(leader.menu().unwrap().path, "f");
        assert_eq!(leader.press('s'), Press::Run("file.save".into()));
        assert!(!leader.is_open());
        assert_eq!(leader.menu(), None);
    }

    #[test]
    fn the_menu_lists_the_keys_at_the_current_group_and_marks_groups() {
        let mut leader = Leader::new(tree());
        leader.open();
        let menu = leader.menu().unwrap();
        assert_eq!(menu.path, "");
        let keys: Vec<_> = menu
            .items
            .iter()
            .map(|item| (item.key, item.label.as_str(), item.is_group))
            .collect();
        assert_eq!(keys, [('f', "file", true), ('q', "quit", false)]);
    }

    #[test]
    fn an_unbound_key_closes_the_menu_and_runs_nothing() {
        let mut leader = Leader::new(tree());
        leader.open();
        assert_eq!(leader.press('x'), Press::Unbound);
        assert!(!leader.is_open());
    }

    #[test]
    fn back_goes_up_a_group_and_then_closes_the_menu() {
        let mut leader = Leader::new(tree());
        leader.open();
        leader.press('f');
        assert!(leader.back());
        assert_eq!(leader.menu().unwrap().path, "");
        assert!(!leader.back());
        assert!(!leader.is_open());
    }

    #[test]
    fn without_a_tree_the_menu_never_opens() {
        let mut leader = Leader::default();
        assert!(!leader.open());
        assert_eq!(leader.press('f'), Press::Unbound);
        assert_eq!(leader.menu(), None);
    }

    #[test]
    fn every_action_name_is_listed_in_tree_order() {
        assert_eq!(
            tree().action_names(),
            ["file.save", "file.open", "app.quit"]
        );
    }

    #[test]
    fn entries_list_each_action_with_its_keys_and_groups() {
        let entries = tree().entries();
        let shown: Vec<_> = entries
            .iter()
            .map(|entry| {
                (
                    entry.shortcut("SPC"),
                    entry.name.as_str(),
                    entry.groups.clone(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("SPC f s".to_string(), "file.save", vec!["file".to_string()]),
                ("SPC f o".to_string(), "file.open", vec!["file".to_string()]),
                ("SPC q".to_string(), "app.quit", vec![]),
            ]
        );
        let space = Binding::group("leader", vec![(' ', Binding::action("find", "file.find"))]);
        assert_eq!(space.entries()[0].shortcut(","), ", SPC");
    }

    #[test]
    fn a_new_tree_closes_the_open_menu() {
        let mut leader = Leader::new(tree());
        leader.open();
        leader.press('f');
        leader.set_root(tree());
        assert!(!leader.is_open());
    }
}
