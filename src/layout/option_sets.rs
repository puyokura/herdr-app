use super::{LayoutOption, Node};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Sets(BTreeMap<String, Vec<Patch>>);

#[derive(Clone, Debug, PartialEq)]
struct Patch {
    id: String,
    fields: Vec<(Vec<String>, Value)>,
}

pub(crate) struct Projection {
    pub(crate) tree: Node,
    pub(crate) unavailable: Value,
    applied: Vec<Patch>,
}

impl Sets {
    pub(super) fn read(raw: &Value, option: &LayoutOption) -> Result<Self, String> {
        let values = raw.as_object().ok_or("set must be an object")?;
        values
            .iter()
            .map(|(value, nodes)| {
                let valid = match option {
                    LayoutOption::Switch { .. } => value == "on",
                    LayoutOption::Choice { choices, .. } => {
                        choices.iter().any(|choice| &choice.value == value)
                    }
                };
                if !valid {
                    return Err(format!(
                        "set has an unknown value {value:?} (switches use \"on\")"
                    ));
                }
                let nodes = nodes
                    .as_object()
                    .ok_or_else(|| format!("set {value:?} must map node ids to fields"))?;
                let patches = nodes
                    .iter()
                    .map(|(id, raw)| {
                        let mut fields = Vec::new();
                        read_fields(raw, &mut Vec::new(), &mut fields)
                            .map_err(|error| format!("set {value:?}, node {id:?}: {error}"))?;
                        Ok(Patch {
                            id: id.clone(),
                            fields,
                        })
                    })
                    .collect::<Result<_, String>>()?;
                Ok((value.clone(), patches))
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }

    pub(super) fn remove_target(&mut self, id: &str, raw: &mut Value) {
        for (value, patches) in &mut self.0 {
            patches.retain(|patch| patch.id != id);
            if let Some(nodes) = raw["set"][value].as_object_mut() {
                nodes.remove(id);
            }
        }
    }

    pub(super) fn validate(&self, root: &Node) -> Result<(), String> {
        for (value, patches) in &self.0 {
            for patch in patches {
                let id = &patch.id;
                let mut targets = root
                    .walk()
                    .into_iter()
                    .filter(|node| !id.is_empty() && node.id == *id);
                let target = targets
                    .next()
                    .ok_or_else(|| format!("set {value:?}: unknown node {id:?}"))?;
                if targets.next().is_some() {
                    return Err(format!("set {value:?}: ambiguous node {id:?}"));
                }
                patch
                    .edit(target, |_, _, value| Some(value.clone()))
                    .map_err(|error| format!("set {value:?}, node {id:?}: {error}"))?;
            }
        }
        Ok(())
    }
}

type Field = (Vec<String>, Value);

fn read_fields(raw: &Value, path: &mut Vec<String>, fields: &mut Vec<Field>) -> Result<(), String> {
    let object = raw
        .as_object()
        .ok_or_else(|| format!("{} must be an object", path.join(".")))?;
    for (name, value) in object {
        let parents: Vec<&str> = path.iter().map(String::as_str).collect();
        let branch = matches!(
            (parents.as_slice(), name.as_str()),
            ([], "content") | (["content"], "pane") | (["content", "pane"], "header")
        );
        let allowed = match (parents.as_slice(), name.as_str()) {
            (
                [],
                "hidden"
                | "size"
                | "min"
                | "max"
                | "background"
                | "border"
                | "radius"
                | "corners"
                | "shadow"
                | "padding"
                | "focus"
                | "gap"
                | "divider"
                | "theme"
                | "colors"
                | "font"
                | "font_size"
                | "font_weight"
                | "font_weight_bold"
                | "terminal_line_height"
                | "terminal_cell_width"
                | "terminal_scroll_speed"
                | "ui_font"
                | "terminal_padding"
                | "terminal_opacity",
            ) => true,
            (
                ["content", "pane"],
                "gap" | "background" | "shadow" | "border" | "focus" | "focus_lone" | "veil"
                | "radius" | "lone",
            ) => true,
            (
                ["content", "pane", "header"],
                "height" | "position" | "reveal" | "program_background",
            ) => true,
            _ => false,
        };
        path.push(name.clone());
        if branch {
            if !value.as_object().is_some_and(|object| !object.is_empty()) {
                return Err(format!("{} must contain fields", path.join(".")));
            }
            read_fields(value, path, fields)?;
        } else if allowed {
            if value.is_null() && matches!(name.as_str(), "hidden" | "lone" | "program_background")
            {
                return Err(format!("{} must be a boolean", path.join(".")));
            }
            validate_literal(path, value)
                .map_err(|error| format!("{}: {error}", path.join(".")))?;
            fields.push((path.clone(), value.clone()));
        } else {
            return Err(format!("field {} cannot be set", path.join(".")));
        }
        path.pop();
    }
    Ok(())
}

fn validate_literal(path: &[String], value: &Value) -> Result<(), &'static str> {
    let field = path.last().unwrap().as_str();
    let Some(object) = value.as_object() else {
        return Ok(());
    };
    let allowed: &[&str] = match field {
        "size" if object.len() == 1 => &["px", "weight"],
        "background" if object.contains_key("gradient") => &["gradient", "angle"],
        "background" if object.contains_key("image") => &["image", "fit"],
        "border" => &["width", "color"],
        "focus" if path.len() == 1 => {
            if let Some(border) = object.get("border") {
                validate_literal(&["border".into()], border)?;
            }
            &["border", "background"]
        }
        "focus" => &["width", "color"],
        "corners" => &["radii", "outside"],
        "divider" => &["width", "color", "hover", "active"],
        "colors" => return Ok(()),
        _ => return Err("invalid object"),
    };
    if object.keys().all(|key| allowed.contains(&key.as_str())) {
        Ok(())
    } else {
        Err("unknown field or incompatible fields")
    }
}

impl Patch {
    fn edit(
        &self,
        target: &Node,
        mut replacement: impl FnMut(&[String], Option<&Value>, &Value) -> Option<Value>,
    ) -> Result<Node, String> {
        use super::Content;
        let mut node = target.clone();
        let children = node.children_mut().map(std::mem::take);
        let options = node.options.take();
        let mut json = serde_json::to_value(&node).map_err(|error| error.to_string())?;
        for (path, value) in &self.fields {
            let Some(replace) = replacement(path, get(&json, path), value) else {
                continue;
            };
            if path.len() > 1 && !matches!(node.content(), Some(Content::Context { .. })) {
                return Err("content.pane requires a tab block".into());
            }
            if path.len() == 4 && json.pointer("/content/pane/header").is_none() {
                return Err("content.pane.header requires an existing pane header".into());
            }
            put(&mut json, path, replace);
        }
        let mut edited: Node = serde_json::from_value(json).map_err(|error| error.to_string())?;
        if let (Some(children), Some(slot)) = (children, edited.children_mut()) {
            *slot = children;
        }
        edited.options = options;
        Ok(edited)
    }

    fn apply(&self, root: &mut Node) {
        if let Some(target) = root.find_mut(&self.id)
            && let Ok(edited) = self.edit(target, |_, _, value| Some(value.clone()))
        {
            *target = edited;
        }
    }
}

fn get<'a>(mut value: &'a Value, path: &[String]) -> Option<&'a Value> {
    for key in path {
        value = value.get(key)?;
    }
    Some(value)
}

fn put(value: &mut Value, path: &[String], replacement: Value) {
    let (key, parents) = path.split_last().unwrap();
    let mut parent = value;
    for segment in parents {
        parent = &mut parent[segment];
    }
    if replacement.is_null() {
        if let Some(object) = parent.as_object_mut() {
            object.remove(key);
        }
    } else {
        parent[key] = replacement;
    }
}

impl Node {
    pub(crate) fn has_option_sets(&self) -> bool {
        self.option_entries()
            .any(|entry| entry.sets.0.values().any(|patches| !patches.is_empty()))
    }

    pub(crate) fn project_options(
        &self,
        authored: &Node,
        values: &Value,
        missing: impl Fn(&Node) -> BTreeSet<String>,
    ) -> Option<Projection> {
        if !self.has_option_sets() {
            return None;
        }
        let mut base = authored.clone();
        let mut tree = self.clone();
        let mut unavailable = Map::new();
        let mut applied = Vec::new();
        for entry in self.option_entries() {
            let Some(option) = &entry.supported else {
                continue;
            };
            let default = match option {
                LayoutOption::Switch { default: true, .. } => "on",
                LayoutOption::Switch { .. } => "off",
                LayoutOption::Choice { default, .. } => default,
            };
            let selected = match &values[&entry.key] {
                Value::Bool(true) => "on",
                Value::Bool(false) => "off",
                Value::String(value) => value,
                _ => default,
            };
            let patches_for = |value: &str| entry.sets.0.get(value).map_or(&[][..], Vec::as_slice);
            let mut blocked = Vec::new();
            if entry
                .sets
                .0
                .values()
                .flatten()
                .any(|patch| patch.fields.iter().any(|(path, _)| path[0] == "hidden"))
            {
                let missing_after = |value| {
                    let mut trial = base.clone();
                    for patch in patches_for(value) {
                        patch.apply(&mut trial);
                    }
                    missing(&trial)
                };
                let authored_missing = missing(&base);
                let default_missing = missing_after(default);
                let choices = match option {
                    LayoutOption::Switch { .. } => vec!["off", "on"],
                    LayoutOption::Choice { choices, .. } => {
                        choices.iter().map(|choice| choice.value.as_str()).collect()
                    }
                };
                for value in choices {
                    let required = missing_after(value);
                    if !required.is_subset(&authored_missing)
                        || !required.is_subset(&default_missing)
                    {
                        blocked.push(value);
                    }
                }
            }
            let active = if blocked.contains(&selected) {
                default
            } else {
                selected
            };
            if !blocked.contains(&active) {
                let patches = patches_for(active);
                for patch in patches {
                    patch.apply(&mut base);
                    patch.apply(&mut tree);
                    applied.push(patch.clone());
                }
            }
            if !blocked.is_empty() {
                unavailable.insert(entry.key.clone(), serde_json::json!(blocked));
            }
        }
        Some(Projection {
            tree,
            unavailable: Value::Object(unavailable),
            applied,
        })
    }
}

impl Projection {
    pub(crate) fn binds(&self, node: &str, field: &str) -> bool {
        self.applied
            .iter()
            .any(|patch| patch.id == node && patch.fields.iter().any(|(path, _)| path[0] == field))
    }

    pub(crate) fn restore_authored_fields(
        &self,
        source: &Node,
        edited: &mut Node,
    ) -> Result<(), String> {
        for patch in &self.applied {
            let (Some(file), Some(shown), Some(target)) = (
                source.find(&patch.id),
                self.tree.find(&patch.id),
                edited.find_mut(&patch.id),
            ) else {
                continue;
            };
            let file = serde_json::to_value(file).map_err(|error| error.to_string())?;
            let shown = serde_json::to_value(shown).map_err(|error| error.to_string())?;
            let is_tab = matches!(target.content(), Some(super::Content::Context { .. }));
            let has_header = matches!(target.content(), Some(super::Content::Context {
                pane: Some(pane), ..
            }) if pane.header.is_some());
            *target = patch.edit(target, |path, current, _| {
                if (path.len() > 1 && !is_tab) || (path.len() == 4 && !has_header) {
                    return None;
                }
                let authored = get(&file, path);
                (current == get(&shown, path) && (current.is_some() || authored.is_some()))
                    .then(|| authored.cloned().unwrap_or(Value::Null))
            })?;
            if file.pointer("/content/pane").is_none()
                && let super::Kind::Block {
                    content: super::Content::Context { pane, .. },
                } = &mut target.kind
                && pane.as_ref() == Some(&super::PaneFrame::default())
            {
                *pane = None;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layout() -> Value {
        json!({
            "id": "root", "type": "row", "children": [
                {"id": "main", "type": "block", "content": {"tab": "active", "pane": {"gap": 1}}},
                {"id": "side", "type": "block", "hidden": true, "content": {"mod": "meter"}}
            ],
            "options": {
                "spacing": {"kind": "choice", "label": "Spacing", "default": "tight",
                    "choices": [{"value": "tight", "label": "Tight"}, {"value": "wide", "label": "Wide"}],
                    "set": {"wide": {"main": {"content": {"pane": {"gap": 6}}}}}},
                "meter": {"kind": "switch", "label": "Meter", "default": false,
                    "set": {"on": {"side": {"hidden": false, "size": {"px": 160}}}}}
            }
        })
    }

    #[test]
    fn sets_reject_unknown_nodes_and_nonvisual_or_invalid_fields() {
        for (sets, expected) in [
            (json!({"on": {"unknown": {"hidden": true}}}), "unknown node"),
            (
                json!({"on": {"side": {"content": {"mod": "another"}}}}),
                "content.mod",
            ),
            (json!({"on": {"root": {"children": []}}}), "children"),
            (json!({"on": {"side": {"type": "row"}}}), "type"),
            (json!({"off": {"side": {"hidden": false}}}), "unknown value"),
            (
                json!({"on": {"side": {"size": {"px": 60, "weight": 2}}}}),
                "size",
            ),
            (
                json!({"on": {"side": {"content": {"pane": {"gap": 4}}}}}),
                "requires a tab block",
            ),
            (
                json!({"on": {"main": {"content": {"pane": {"header": {"height": 10}}}}}}),
                "existing pane header",
            ),
        ] {
            let mut source = layout();
            source["options"]["meter"]["set"] = sets;
            let error = serde_json::from_value::<Node>(source)
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("meter") && error.contains(expected),
                "{error}"
            );
        }
    }

    #[test]
    fn selection_masks_clicks_and_missing_mods_only_block_values_that_reveal_them() {
        let authored: Node = serde_json::from_value(layout()).unwrap();
        let mut clicks = authored.clone();
        clicks.find_mut("side").unwrap().size = Some(super::super::Size::Px { px: 80.0 });
        let saved = json!({"spacing":"wide", "meter":true});
        let values = authored.resolve_options(&saved);
        let missing = |node: &Node| {
            (!node.find("side").unwrap().hidden)
                .then(|| "meter".to_owned())
                .into_iter()
                .collect()
        };
        let blocked = clicks.project_options(&authored, &values, missing).unwrap();
        assert!(blocked.tree.find("side").unwrap().hidden);
        assert_eq!(blocked.unavailable, json!({"meter":["on"]}));
        assert_eq!(
            serde_json::to_value(&blocked.tree).unwrap()["children"][0]["content"]["pane"]["gap"],
            6.0
        );

        let shown = clicks
            .project_options(&authored, &values, |_| BTreeSet::new())
            .unwrap();
        assert!(!shown.tree.find("side").unwrap().hidden);
        assert_eq!(
            shown.tree.find("side").unwrap().size,
            Some(super::super::Size::Px { px: 160.0 })
        );
        let off = clicks
            .project_options(&authored, &authored.resolve_options(&Value::Null), |_| {
                BTreeSet::new()
            })
            .unwrap();
        assert_eq!(off.tree, clicks);

        let mut edit = shown.tree.clone();
        edit.title = Some("Renamed".into());
        shown.restore_authored_fields(&authored, &mut edit).unwrap();
        assert_eq!(edit.children(), authored.children());
        assert_eq!(edit.title.as_deref(), Some("Renamed"));
    }

    #[test]
    fn a_default_that_hides_a_missing_mod_blocks_switching_it_off() {
        let mut source = layout();
        source["children"][1]["hidden"] = json!(false);
        source["options"]["meter"]["default"] = json!(true);
        source["options"]["meter"]["set"] = json!({"on": {"side": {"hidden": true}}});
        let authored: Node = serde_json::from_value(source).unwrap();
        let values = authored.resolve_options(&json!({"meter": false}));
        let shown = authored
            .project_options(&authored, &values, |node| {
                (!node.find("side").unwrap().hidden)
                    .then(|| "meter".to_owned())
                    .into_iter()
                    .collect()
            })
            .unwrap();
        assert!(shown.tree.find("side").unwrap().hidden);
        assert_eq!(shown.unavailable, json!({"meter": ["off"]}));
    }
}
