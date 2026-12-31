//! What fills the disk, folder by folder (#615).
//!
//! A map is measured once and then only read. It never says that anything may
//! be deleted: a place neati knows points at the page that has its own rules.

use std::ops::Range;

use serde::{Deserialize, Serialize};

/// The most one folder shows. The rest is one number.
const MOST_ITEMS: usize = 60;
/// How many levels inside its items a view also carries.
const LEVELS_INSIDE: usize = 2;
/// What is less than this part of the folder is too small to point at, so it
/// is not carried from inside an item. It also bounds how much a view holds.
const LEAST_PART_INSIDE: u64 = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum DiskEntryKind {
    Folder,
    /// A folder Finder shows as one thing, such as an app.
    Package,
    File,
}

/// Something measured, with the largest things inside it.
#[derive(Debug)]
pub struct Measured {
    pub name: String,
    pub kind: DiskEntryKind,
    pub bytes: u64,
    /// Folders at or below it that could not be read.
    pub unread: u64,
    pub children: Vec<Measured>,
}

/// A place whose contents can be said in plain words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum KnownPlace {
    Caches,
    ToolCaches,
    Trash,
    Docker,
    Models,
    Apps,
    AppData,
    Homebrew,
    RustToolchains,
    Xcode,
    AgentSessions,
    ProjectPackages,
    DeviceBackups,
    Messages,
    Mail,
    SwapFiles,
}

/// Paths below the home folder.
const AT_HOME: &[(&str, KnownPlace)] = &[
    ("Library/Caches", KnownPlace::Caches),
    (".Trash", KnownPlace::Trash),
    ("Library/Containers/com.docker.docker", KnownPlace::Docker),
    (".orbstack", KnownPlace::Docker),
    (".colima", KnownPlace::Docker),
    (".ollama", KnownPlace::Models),
    (".lmstudio", KnownPlace::Models),
    (".cache/huggingface", KnownPlace::Models),
    (".rustup", KnownPlace::RustToolchains),
    (".cargo", KnownPlace::ToolCaches),
    (".cache", KnownPlace::ToolCaches),
    (".npm", KnownPlace::ToolCaches),
    (".gradle", KnownPlace::ToolCaches),
    (".m2", KnownPlace::ToolCaches),
    ("Library/pnpm", KnownPlace::ToolCaches),
    ("Library/Developer", KnownPlace::Xcode),
    (".claude", KnownPlace::AgentSessions),
    (".codex", KnownPlace::AgentSessions),
    ("Applications", KnownPlace::Apps),
    (
        "Library/Application Support/MobileSync",
        KnownPlace::DeviceBackups,
    ),
    ("Library/Application Support", KnownPlace::AppData),
    ("Library/Containers", KnownPlace::AppData),
    ("Library/Group Containers", KnownPlace::AppData),
    ("Library/Messages", KnownPlace::Messages),
    ("Library/Mail", KnownPlace::Mail),
];

/// One of the places a map starts from.
#[derive(Debug)]
pub struct Place {
    pub is_home: bool,
    pub known: Option<KnownPlace>,
    pub measured: Measured,
}

#[derive(Debug)]
struct Node {
    name: String,
    kind: DiskEntryKind,
    bytes: u64,
    unread: u64,
    known: Option<KnownPlace>,
    parent: usize,
    children: Range<usize>,
    /// The place it is in, by the order the places were given.
    place: usize,
    /// It is that place, not something inside it.
    is_place: bool,
}

/// Node 0 is the Mac. What is in the home folder stands beside the other
/// places right below it: one "home" that is nearly everything says nothing.
#[derive(Debug)]
pub struct DiskMap {
    nodes: Vec<Node>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Item<'a> {
    pub index: usize,
    pub name: &'a str,
    pub kind: DiskEntryKind,
    pub bytes: u64,
    pub known: Option<KnownPlace>,
    /// There is something inside to look at.
    pub opens: bool,
    /// The large things in it, for the levels a view carries.
    pub inside: Vec<Item<'a>>,
}

#[derive(Debug)]
pub struct FolderView<'a> {
    /// From the Mac down to this folder.
    pub trail: Vec<(usize, &'a str)>,
    pub bytes: u64,
    pub known: Option<KnownPlace>,
    pub unread: u64,
    pub items: Vec<Item<'a>>,
    /// What is inside and not in `items`.
    pub rest_bytes: u64,
}

/// Something that still needs its node.
struct Waiting {
    parent: usize,
    measured: Measured,
    known: Option<KnownPlace>,
    /// Its path below the home folder, when it is in there.
    at_home: Option<String>,
    place: usize,
    is_place: bool,
}

impl DiskMap {
    pub fn new(name: String, places: Vec<Place>) -> Self {
        let mut nodes = vec![Node {
            name,
            kind: DiskEntryKind::Folder,
            bytes: places.iter().map(|place| place.measured.bytes).sum(),
            // Elsewhere only an administrator may read some folders, and nothing
            // the person can turn on changes that.
            unread: places
                .iter()
                .filter(|place| place.is_home)
                .map(|place| place.measured.unread)
                .sum(),
            known: None,
            parent: 0,
            children: 1..1,
            place: 0,
            is_place: false,
        }];
        let mut top: Vec<Waiting> = Vec::new();
        for (index, place) in places.into_iter().enumerate() {
            if place.is_home {
                top.extend(place.measured.children.into_iter().map(|child| Waiting {
                    parent: 0,
                    known: known_at_home(&child.name),
                    at_home: Some(child.name.clone()),
                    measured: child,
                    place: index,
                    is_place: false,
                }));
            } else {
                top.push(Waiting {
                    parent: 0,
                    known: place.known,
                    at_home: None,
                    measured: place.measured,
                    place: index,
                    is_place: true,
                });
            }
        }
        top.sort_by_key(|waiting| std::cmp::Reverse(waiting.measured.bytes));
        nodes[0].children = 1..1 + top.len();
        // Breadth first keeps the children of a folder side by side.
        let mut waiting = std::collections::VecDeque::from(top);
        while let Some(Waiting {
            parent,
            measured,
            known,
            at_home,
            place,
            is_place,
        }) = waiting.pop_front()
        {
            let index = nodes.len();
            let first = index + waiting.len() + 1;
            nodes.push(Node {
                name: measured.name,
                kind: measured.kind,
                bytes: measured.bytes,
                unread: measured.unread,
                known,
                parent,
                children: first..first + measured.children.len(),
                place,
                is_place,
            });
            for child in measured.children {
                let path = at_home
                    .as_ref()
                    .map(|above| format!("{above}/{}", child.name));
                let known = path
                    .as_deref()
                    .and_then(known_at_home)
                    .or_else(|| known_by_name(&child));
                waiting.push_back(Waiting {
                    parent: index,
                    measured: child,
                    known,
                    at_home: path,
                    place,
                    is_place: false,
                });
            }
        }
        Self { nodes }
    }

    pub fn view(&self, index: usize) -> Option<FolderView<'_>> {
        let node = self.nodes.get(index)?;
        let items = self.items(
            node,
            node.bytes.div_ceil(LEAST_PART_INSIDE).max(1),
            LEVELS_INSIDE,
        );
        let mut trail = vec![(index, node.name.as_str())];
        let mut above = index;
        while above != 0 {
            above = self.nodes[above].parent;
            trail.push((above, &self.nodes[above].name));
        }
        trail.reverse();
        Some(FolderView {
            trail,
            bytes: node.bytes,
            known: node.known,
            unread: node.unread,
            rest_bytes: node
                .bytes
                .saturating_sub(items.iter().map(|item| item.bytes).sum()),
            items,
        })
    }

    fn items(&self, node: &Node, least_inside: u64, levels: usize) -> Vec<Item<'_>> {
        node.children
            .clone()
            .take(MOST_ITEMS)
            .map(|index| {
                let child = &self.nodes[index];
                let opens = child.kind == DiskEntryKind::Folder && !child.children.is_empty();
                let mut inside = Vec::new();
                if opens && levels > 0 && child.bytes >= least_inside {
                    inside = self.items(child, least_inside, levels - 1);
                    inside.retain(|item| item.bytes >= least_inside);
                }
                Item {
                    index,
                    name: &child.name,
                    kind: child.kind,
                    bytes: child.bytes,
                    known: child.known,
                    opens,
                    inside,
                }
            })
            .collect()
    }

    /// The number of the place it is in, and the names from there to it.
    pub fn locate(&self, index: usize) -> Option<(usize, Vec<&str>)> {
        if index == 0 {
            return None;
        }
        let mut names = Vec::new();
        let mut at = index;
        loop {
            let node = self.nodes.get(at)?;
            if !node.is_place {
                names.push(node.name.as_str());
            }
            if node.parent == 0 {
                names.reverse();
                return Some((node.place, names));
            }
            at = node.parent;
        }
    }
}

fn known_at_home(path: &str) -> Option<KnownPlace> {
    AT_HOME
        .iter()
        .find(|(known, _)| *known == path)
        .map(|(_, place)| *place)
}

fn known_by_name(measured: &Measured) -> Option<KnownPlace> {
    (measured.kind == DiskEntryKind::Folder && measured.name == "node_modules")
        .then_some(KnownPlace::ProjectPackages)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, own: u64, children: Vec<Measured>) -> Measured {
        Measured {
            name: name.into(),
            kind: DiskEntryKind::Folder,
            bytes: own + children.iter().map(|child| child.bytes).sum::<u64>(),
            unread: children.iter().map(|child| child.unread).sum(),
            children,
        }
    }

    fn file(name: &str, bytes: u64) -> Measured {
        Measured {
            name: name.into(),
            kind: DiskEntryKind::File,
            bytes,
            unread: 0,
            children: vec![],
        }
    }

    fn map() -> DiskMap {
        let shop = folder(
            "shop",
            1,
            vec![folder("node_modules", 40, vec![]), file("a.mov", 9)],
        );
        let mut closed = folder("Mail", 0, vec![]);
        closed.unread = 1;
        let library = folder("Library", 0, vec![folder("Caches", 30, vec![]), closed]);
        DiskMap::new(
            "This Mac".into(),
            vec![
                Place {
                    is_home: true,
                    known: None,
                    measured: folder("me", 2, vec![folder("code", 0, vec![shop]), library]),
                },
                Place {
                    is_home: false,
                    known: Some(KnownPlace::Apps),
                    measured: folder("Applications", 5, vec![folder("Caches", 5, vec![])]),
                },
            ],
        )
    }

    #[test]
    fn every_level_adds_up_and_leads_back() {
        let map = map();
        for index in 0..map.nodes.len() {
            let view = map.view(index).unwrap();
            let shown: u64 = view.items.iter().map(|item| item.bytes).sum();
            assert_eq!(shown + view.rest_bytes, view.bytes, "{index}");
            assert_eq!(view.trail[0], (0, "This Mac"));
            for item in &view.items {
                assert_eq!(map.nodes[item.index].parent, index);
            }
        }
        let shop = (0..map.nodes.len())
            .find(|index| map.nodes[*index].name == "shop")
            .unwrap();
        let view = map.view(shop).unwrap();
        let names: Vec<_> = view.trail.iter().map(|(_, name)| *name).collect();
        assert_eq!(names, ["This Mac", "code", "shop"]);
        assert_eq!(view.rest_bytes, 1);
        assert_eq!(map.locate(shop), Some((0, vec!["code", "shop"])));
        let apps = (0..map.nodes.len())
            .find(|index| map.nodes[*index].name == "Applications")
            .unwrap();
        assert_eq!(map.locate(apps), Some((1, vec![])));
        // What lies loose in the home folder is the rest of the Mac.
        assert_eq!(map.view(0).unwrap().rest_bytes, 2);
        assert_eq!(map.locate(0), None);
        assert!(map.view(999).is_none() && map.locate(999).is_none());
    }

    #[test]
    fn a_place_is_known_by_where_it_is_and_not_by_its_name_alone() {
        let map = map();
        let known: Vec<_> = map
            .nodes
            .iter()
            .filter_map(|node| Some((node.name.as_str(), node.known?)))
            .collect();
        assert_eq!(
            known,
            [
                ("Applications", KnownPlace::Apps),
                ("Caches", KnownPlace::Caches),
                ("Mail", KnownPlace::Mail),
                ("node_modules", KnownPlace::ProjectPackages),
            ]
        );
        assert_eq!(map.view(0).unwrap().unread, 1);
    }

    #[test]
    fn an_item_carries_the_large_things_two_levels_inside_it() {
        let deep = folder("deep", 0, vec![file("deepest", 600)]);
        let shop = folder("shop", 0, vec![deep, file("speck", 1)]);
        let map = DiskMap::new(
            "This Mac".into(),
            vec![Place {
                is_home: true,
                known: None,
                measured: folder("me", 0, vec![folder("code", 0, vec![shop])]),
            }],
        );
        let view = map.view(0).unwrap();
        let shop = &view.items[0].inside[0];
        assert_eq!((view.items[0].name, shop.name), ("code", "shop"));
        // The speck is not worth pointing at, and the third level is not carried.
        let inside: Vec<_> = shop.inside.iter().map(|item| item.name).collect();
        assert_eq!(inside, ["deep"]);
        assert!(shop.inside[0].opens && shop.inside[0].inside.is_empty());
        // It is an item of the map like any other: it can be opened.
        assert_eq!(map.view(shop.inside[0].index).unwrap().bytes, 600);
    }

    #[test]
    fn a_crowded_folder_shows_the_first_and_counts_the_rest() {
        let many = (0..MOST_ITEMS as u64 + 5)
            .map(|n| file(&n.to_string(), 100 - n))
            .collect();
        let map = DiskMap::new(
            "This Mac".into(),
            vec![Place {
                is_home: false,
                known: None,
                measured: folder("x", 0, many),
            }],
        );
        let view = map.view(1).unwrap();
        assert_eq!(view.items.len(), MOST_ITEMS);
        assert_eq!(view.rest_bytes, (36..=40).sum::<u64>());
        assert!(!view.items[0].opens);
    }
}
