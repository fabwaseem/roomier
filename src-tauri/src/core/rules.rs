// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Explanations of known folders, read from `rules/rules.json`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::tree::{NodeId, ROOT, Tree, flags};

const FILE: &str = include_str!("../../rules/rules.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Safety {
    Rebuilds,
    Check,
    Tool,
    Keep,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct Source {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub dev: Option<String>,
    pub safety: Safety,
    #[serde(rename = "match")]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub beside: Vec<String>,
    #[serde(default)]
    pub inside: Vec<String>,
    pub what: String,
    pub cost: String,
    #[serde(default)]
    pub how: Option<String>,
    pub source: Source,
}

#[derive(Deserialize)]
struct RulesFile {
    rules: Vec<Rule>,
}

/// Rule, pattern parts, anchored at the top of a drive.
type Pattern = (usize, Vec<String>, bool);

pub struct Rules {
    pub list: Vec<Rule>,
    /// Patterns by their last path part, in lower case.
    by_name: HashMap<String, Vec<Pattern>>,
    /// Patterns whose last part ends in `*`, by the text before it.
    by_start: Vec<(String, Pattern)>,
}

impl Rules {
    pub fn load() -> Result<Self, serde_json::Error> {
        let list = serde_json::from_str::<RulesFile>(FILE)?.rules;
        let mut by_name: HashMap<String, Vec<_>> = HashMap::new();
        let mut by_start = Vec::new();
        for (i, rule) in list.iter().enumerate() {
            for p in &rule.patterns {
                let parts: Vec<String> = p
                    .split('/')
                    .filter(|s| !s.is_empty())
                    .map(str::to_lowercase)
                    .collect();
                if let Some(last) = parts.last().cloned() {
                    let entry = (i, parts, p.starts_with('/'));
                    match last.strip_suffix('*') {
                        Some(start) => by_start.push((start.to_owned(), entry)),
                        None => by_name.entry(last).or_default().push(entry),
                    }
                }
            }
        }
        Ok(Self {
            list,
            by_name,
            by_start,
        })
    }

    pub fn matching(&self, tree: &Tree, id: NodeId) -> Option<&Rule> {
        let node = tree.get(id)?;
        if node.has(flags::LINK) {
            return None;
        }
        let name = if id == ROOT {
            tree.root_path.file_name()?.to_string_lossy().to_lowercase()
        } else {
            // Cheap first test: nearly every name fails it.
            let bytes = tree.name_bytes(node);
            std::str::from_utf8(bytes).ok()?.to_lowercase()
        };
        let candidates = self.by_name.get(&name).into_iter().flatten().chain(
            self.by_start
                .iter()
                .filter(|(start, _)| name.starts_with(start.as_str()))
                .map(|(_, c)| c),
        );
        let mut path: Option<Vec<String>> = None;
        for (rule, pattern, anchored) in candidates {
            let rule = &self.list[*rule];
            if pattern.len() > 1 || *anchored {
                let path = path.get_or_insert_with(|| {
                    tree.path(id)
                        .components()
                        .filter_map(|c| match c {
                            std::path::Component::Normal(n) => {
                                Some(n.to_string_lossy().to_lowercase())
                            }
                            _ => None,
                        })
                        .collect()
                });
                if path.len() < pattern.len() || (*anchored && path.len() != pattern.len()) {
                    continue;
                }
                let tail = &path[path.len() - pattern.len()..];
                if !tail
                    .iter()
                    .zip(pattern)
                    .all(|(a, b)| match b.strip_suffix('*') {
                        Some(start) => a.starts_with(start),
                        None => a == b,
                    })
                {
                    continue;
                }
            }
            if !rule.beside.is_empty()
                && (id == ROOT
                    || !rule
                        .beside
                        .iter()
                        .any(|n| tree.child_named(node.parent, n).is_some()))
            {
                continue;
            }
            if !rule.inside.is_empty()
                && !rule
                    .inside
                    .iter()
                    .any(|n| tree.child_named(id, n).is_some())
            {
                continue;
            }
            return Some(rule);
        }
        None
    }

    /// Something inside that must stay, other than a project's own history.
    pub fn must_keep_inside(&self, tree: &Tree, id: NodeId) -> Option<(NodeId, &Rule)> {
        let mut found = None;
        tree.walk(id, |n, _| {
            if found.is_none()
                && let Some(r) = self.matching(tree, n)
                && r.safety == Safety::Keep
                && (r.id != "git" || n == id)
            {
                found = Some((n, r));
            }
        });
        found
    }

    pub fn dev_caches(&self, tree: &Tree) -> Vec<DevCache<'_>> {
        let mut out: Vec<DevCache> = Vec::new();
        let mut stack = vec![ROOT];
        while let Some(id) = stack.pop() {
            let Some(node) = tree.get(id) else { continue };
            if node.has(flags::REMOVED) {
                continue;
            }
            if let Some(rule) = self.matching(tree, id)
                && let Some(tool) = &rule.dev
            {
                let project = if rule.beside.is_empty() && rule.id != "python-venv" {
                    None
                } else {
                    Some(node.parent)
                };
                out.push(DevCache {
                    id,
                    rule,
                    tool,
                    written: node.newest,
                    project_changed: 0,
                    project,
                });
                // Nested copies belong to this one.
                continue;
            }
            if node.is_dir() {
                stack.extend(tree.child_ids(id));
            }
        }
        // When the project itself was last worked on, leaving the caches out.
        let caches: std::collections::HashSet<NodeId> = out.iter().map(|c| c.id).collect();
        for c in &mut out {
            if let Some(project) = c.project {
                c.project_changed = tree
                    .children(project)
                    .filter(|(k, _)| !caches.contains(k))
                    .map(|(_, n)| n.newest)
                    .max()
                    .unwrap_or(0);
            }
        }
        out.sort_by_key(|c| std::cmp::Reverse(tree.get(c.id).map_or(0, |n| n.alloc)));
        out
    }
}

pub struct DevCache<'a> {
    pub id: NodeId,
    pub rule: &'a Rule,
    pub tool: &'a str,
    pub written: i64,
    pub project_changed: i64,
    pub project: Option<NodeId>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sample;

    #[test]
    fn the_rules_file_is_sound() {
        let rules = Rules::load().unwrap();
        let mut ids = std::collections::HashSet::new();
        for r in &rules.list {
            assert!(ids.insert(&r.id), "{} appears twice", r.id);
            assert!(r.source.url.starts_with("https://"), "{}", r.id);
            assert!(!r.patterns.is_empty() && !r.what.is_empty() && !r.cost.is_empty());
            assert!(
                r.patterns
                    .iter()
                    .all(|p| !p.contains('\\') && !p.ends_with("/*") && p != "*"),
                "{}",
                r.id
            );
        }
    }

    #[test]
    fn finds_caches_only_where_they_belong() {
        let rules = Rules::load().unwrap();
        let t = sample::demo(133_000_000_000_000_000);
        let found = rules.dev_caches(&t);
        let has = |id: &str| found.iter().filter(|c| c.rule.id == id).count();
        assert_eq!(has("node-modules"), 3);
        assert_eq!(has("cargo-target"), 2);
        for id in [
            "npm-cache",
            "pip-cache",
            "pnpm-store",
            "docker-disk",
            "gradle-caches",
            "gradle-project",
            "python-venv",
        ] {
            assert_eq!(has(id), 1, "{id}");
        }
        assert!(
            found
                .iter()
                .filter(|c| c.rule.id == "cargo-target")
                .all(|c| c.project_changed > 0)
        );
    }

    #[test]
    fn a_plain_folder_called_target_or_build_is_not_a_cache() {
        let rules = Rules::load().unwrap();
        let fx = crate::core::fixtures::Fixture::new();
        fx.file("holiday/target/list.txt", 10);
        fx.file("holiday/build/plan.txt", 10);
        fx.file("holiday/node_modules/x.txt", 10);
        fx.file("app/Cargo.toml", 10);
        fx.file("app/target/debug/x.o", 10);
        let p = crate::core::platform::native();
        let t = crate::core::scan::scan(&*p, fx.root(), 2, &Default::default())
            .unwrap()
            .tree;
        let found = rules.dev_caches(&t);
        assert_eq!(found.len(), 1);
        assert!(t.relative(found[0].id).starts_with("app"));
    }

    #[test]
    fn whole_linux_and_docker_disks_are_kept() {
        let rules = Rules::load().unwrap();
        let t = sample::demo(0);
        let users = t.child_named(ROOT, "Users").unwrap();
        assert_eq!(
            rules.must_keep_inside(&t, users).unwrap().1.id,
            "docker-disk"
        );
        let code = t.child_named(ROOT, "Code").unwrap();
        assert!(rules.must_keep_inside(&t, code).is_none());
    }

    #[test]
    fn a_work_onedrive_is_known_and_similar_names_are_not() {
        let rules = Rules::load().unwrap();
        let fx = crate::core::fixtures::Fixture::new();
        for d in ["OneDrive - Harbour Ltd", "OneDrive", "OneDriveOld"] {
            fx.file(&format!("Users/ana/{d}/a.txt"), 10);
        }
        let p = crate::core::platform::native();
        let t = crate::core::scan::scan(&*p, fx.root(), 2, &Default::default())
            .unwrap()
            .tree;
        let ana = t
            .child_named(ROOT, "Users")
            .and_then(|u| t.child_named(u, "ana"))
            .unwrap();
        let rule = |n: &str| {
            let id = t.child_named(ana, n).unwrap();
            rules.matching(&t, id).map(|r| r.id.as_str())
        };
        assert_eq!(rule("OneDrive - Harbour Ltd"), Some("onedrive"));
        assert_eq!(rule("OneDrive"), Some("onedrive"));
        assert_eq!(rule("OneDriveOld"), None);
    }

    #[test]
    fn bulk_choice_leaves_out_caches_with_their_own_tool() {
        let rules = Rules::load().unwrap();
        for id in ["uv-cache", "pnpm-store", "go-mod"] {
            let r = rules.list.iter().find(|r| r.id == id).unwrap();
            assert_eq!(r.safety, Safety::Tool, "{id}");
        }
    }
}
