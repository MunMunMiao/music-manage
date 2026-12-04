//! Dock groups, split layout, and opaque plugin tab records.

use crate::DockZoneId;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SplitAxis {
    /// Children are arranged side by side.
    Horizontal,
    Vertical,
}

/// Logical drop edges. The UI maps them to visual edges in RTL layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DropEdge {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DockNode {
    Split {
        id: String,
        axis: SplitAxis,
        children: Vec<DockNode>,
        weights: Vec<u32>,
    },
    Group {
        id: String,
        tab_ids: Vec<String>,
        active_tab_id: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockZone {
    pub open: bool,
    pub size: i64,
    // Flat workspace documents have no root field.
    #[serde(deserialize_with = "Option::deserialize")]
    pub root: Option<DockNode>,
    pub active_group_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockZones {
    pub left: DockZone,
    pub right: DockZone,
    pub bottom: DockZone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabRecord {
    pub id: String,
    pub plugin: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub state: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabLocation {
    pub zone: DockZoneId,
    pub group_id: String,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Placement {
    /// Appends to the active group or creates a root group in an empty zone.
    ActiveGroup { new_group_id: String },
    Into {
        group_id: String,
        index: Option<usize>,
    },
    Split {
        group_id: String,
        edge: DropEdge,
        new_group_id: String,
        new_split_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DockTreeError {
    #[error("duplicate dock node ID {0:?}")]
    DuplicateNodeId(String),
    #[error("dock split {0:?} must have at least two children")]
    SplitTooFewChildren(String),
    #[error("dock split {0:?} must have one weight per child")]
    WeightsMismatch(String),
    #[error("dock split {0:?} has a zero weight")]
    ZeroWeight(String),
    #[error("dock split {0:?} has the same axis as its parent")]
    NestedSameAxis(String),
    #[error("dock group {0:?} has no tabs")]
    EmptyGroup(String),
    #[error("duplicate dock tab ID {0:?}")]
    DuplicateTab(String),
    #[error("the active tab of dock group {0:?} is missing")]
    InvalidActiveTab(String),
    #[error("the active group of the {0:?} dock zone is missing")]
    InvalidActiveGroup(DockZoneId),
    #[error("dock group {0:?} does not exist")]
    UnknownGroup(String),
    #[error("dock split {0:?} does not exist")]
    UnknownSplit(String),
}

impl DockZones {
    pub fn zone(&self, zone: DockZoneId) -> &DockZone {
        match zone {
            DockZoneId::Left => &self.left,
            DockZoneId::Right => &self.right,
            DockZoneId::Bottom => &self.bottom,
        }
    }

    pub fn zone_mut(&mut self, zone: DockZoneId) -> &mut DockZone {
        match zone {
            DockZoneId::Left => &mut self.left,
            DockZoneId::Right => &mut self.right,
            DockZoneId::Bottom => &mut self.bottom,
        }
    }

    pub fn locate(&self, tab_id: &str) -> Option<TabLocation> {
        DockZoneId::ALL.into_iter().find_map(|zone| {
            self.groups(zone).into_iter().find_map(|group| {
                let (group_id, tabs) = group.as_group()?;
                let index = tabs.iter().position(|tab| tab == tab_id)?;
                Some(TabLocation {
                    zone,
                    group_id: group_id.to_owned(),
                    index,
                })
            })
        })
    }

    pub fn group_tabs(&self, group_id: &str) -> Option<&[String]> {
        DockZoneId::ALL.into_iter().find_map(|zone| {
            let (_, tabs) = self.zone(zone).root.as_ref()?.find_group(Some(group_id))?;
            Some(tabs)
        })
    }

    /// Moves or inserts a tab. Failed placements leave both zones intact.
    pub fn place(
        &mut self,
        tab_id: String,
        zone: DockZoneId,
        placement: Placement,
    ) -> Result<TabLocation, DockTreeError> {
        let mut next = self.clone();
        let source = next.detach(&tab_id);
        let target = next.zone_mut(zone);
        let (group_id, index) = match placement {
            Placement::ActiveGroup { new_group_id } => {
                if let Some(group_id) = target.active_group().map(str::to_owned) {
                    let index = target.insert_tab(&group_id, None, tab_id)?;
                    (group_id, index)
                } else {
                    target.root = Some(DockNode::new_group(&new_group_id, tab_id));
                    (new_group_id, 0)
                }
            }
            Placement::Into { group_id, index } => {
                let index = target.insert_tab(&group_id, index, tab_id)?;
                (group_id, index)
            }
            Placement::Split {
                group_id,
                edge,
                new_group_id,
                new_split_id,
            } => {
                let Some(root) = &mut target.root else {
                    return Err(DockTreeError::UnknownGroup(group_id));
                };
                if let Some(location) = &source
                    && location.zone == zone
                    && location.group_id == group_id
                    && root
                        .find_group(Some(&group_id))
                        .is_some_and(|(_, tabs)| tabs.is_empty())
                {
                    return Ok(location.clone());
                }
                let group = DockNode::new_group(&new_group_id, tab_id);
                if !root.split_group(&group_id, edge, &group, &new_split_id) {
                    return Err(DockTreeError::UnknownGroup(group_id));
                }
                (new_group_id, 0)
            }
        };
        target.open = true;
        target.active_group_id = Some(group_id.clone());
        target.normalize();
        if let Some(source) = source
            && source.zone != zone
        {
            next.zone_mut(source.zone).normalize();
        }
        next.validate()?;
        *self = next;
        Ok(TabLocation {
            zone,
            group_id,
            index,
        })
    }

    pub fn remove(&mut self, tab_id: &str) -> Option<TabLocation> {
        let location = self.detach(tab_id)?;
        self.zone_mut(location.zone).normalize();
        Some(location)
    }

    pub fn activate(&mut self, tab_id: &str) -> bool {
        let Some(location) = self.locate(tab_id) else {
            return false;
        };
        let zone = self.zone_mut(location.zone);
        let Some(DockNode::Group { active_tab_id, .. }) = zone.node_mut(&location.group_id) else {
            return false;
        };
        *active_tab_id = Some(tab_id.to_owned());
        zone.active_group_id = Some(location.group_id);
        zone.open = true;
        true
    }

    /// Moves a tab to its final index in the same group.
    pub fn reorder(&mut self, group_id: &str, from: usize, to: usize) -> bool {
        let Some(DockNode::Group { tab_ids, .. }) = self.node_mut(group_id) else {
            return false;
        };
        if from >= tab_ids.len() || to >= tab_ids.len() || from == to {
            return false;
        }
        let tab = tab_ids.remove(from);
        tab_ids.insert(to, tab);
        true
    }

    pub fn set_weights(&mut self, split_id: &str, weights: Vec<u32>) -> Result<(), DockTreeError> {
        let Some(DockNode::Split {
            children,
            weights: current,
            ..
        }) = self.node_mut(split_id)
        else {
            return Err(DockTreeError::UnknownSplit(split_id.to_owned()));
        };
        validate_weights(split_id, children.len(), &weights)?;
        *current = weights;
        Ok(())
    }

    pub fn tab_ids(&self) -> Vec<&str> {
        DockZoneId::ALL
            .into_iter()
            .flat_map(|zone| self.groups(zone))
            .filter_map(DockNode::as_group)
            .flat_map(|(_, tabs)| tabs.iter().map(String::as_str))
            .collect()
    }

    /// Returns leaf groups in depth-first layout order.
    pub fn groups(&self, zone: DockZoneId) -> Vec<&DockNode> {
        let mut groups = Vec::new();
        if let Some(root) = &self.zone(zone).root {
            root.collect_groups(&mut groups);
        }
        groups
    }

    pub fn validate(&self) -> Result<(), DockTreeError> {
        let mut node_ids = HashSet::new();
        let mut tab_ids = HashSet::new();
        for zone_id in DockZoneId::ALL {
            let zone = self.zone(zone_id);
            if let Some(root) = &zone.root {
                root.validate(None, &mut node_ids, &mut tab_ids)?;
            }
            match (&zone.root, zone.active_group_id.as_deref()) {
                (None, None) => {}
                (Some(root), Some(group_id)) if root.find_group(Some(group_id)).is_some() => {}
                _ => return Err(DockTreeError::InvalidActiveGroup(zone_id)),
            }
        }
        Ok(())
    }

    fn detach(&mut self, tab_id: &str) -> Option<TabLocation> {
        DockZoneId::ALL.into_iter().find_map(|zone| {
            let (group_id, index) = self.zone_mut(zone).root.as_mut()?.detach(tab_id)?;
            Some(TabLocation {
                zone,
                group_id,
                index,
            })
        })
    }

    fn node_mut(&mut self, id: &str) -> Option<&mut DockNode> {
        [&mut self.left, &mut self.right, &mut self.bottom]
            .into_iter()
            .find_map(|zone| zone.node_mut(id))
    }
}

impl DockZone {
    fn active_group(&self) -> Option<&str> {
        let root = self.root.as_ref()?;
        root.find_group(self.active_group_id.as_deref())
            .or_else(|| root.find_group(None))
            .map(|(id, _)| id)
    }

    fn node_mut(&mut self, id: &str) -> Option<&mut DockNode> {
        self.root.as_mut()?.find_mut(id)
    }

    fn insert_tab(
        &mut self,
        group_id: &str,
        index: Option<usize>,
        tab_id: String,
    ) -> Result<usize, DockTreeError> {
        let Some(DockNode::Group {
            tab_ids,
            active_tab_id,
            ..
        }) = self.node_mut(group_id)
        else {
            return Err(DockTreeError::UnknownGroup(group_id.to_owned()));
        };
        let index = index.unwrap_or(tab_ids.len()).min(tab_ids.len());
        tab_ids.insert(index, tab_id.clone());
        *active_tab_id = Some(tab_id);
        Ok(index)
    }

    fn normalize(&mut self) {
        self.root = self.root.take().and_then(DockNode::normalize);
        self.active_group_id = self.active_group().map(str::to_owned);
        if self.root.is_none() {
            self.open = false;
        }
    }
}

impl DockNode {
    fn new_group(id: &str, tab_id: String) -> Self {
        Self::Group {
            id: id.to_owned(),
            tab_ids: vec![tab_id.clone()],
            active_tab_id: Some(tab_id),
        }
    }

    fn id(&self) -> &str {
        match self {
            Self::Group { id, .. } | Self::Split { id, .. } => id,
        }
    }

    fn as_group(&self) -> Option<(&str, &[String])> {
        match self {
            Self::Group { id, tab_ids, .. } => Some((id, tab_ids)),
            Self::Split { .. } => None,
        }
    }

    fn find_group(&self, group_id: Option<&str>) -> Option<(&str, &[String])> {
        match self {
            Self::Split { children, .. } => {
                children.iter().find_map(|child| child.find_group(group_id))
            }
            Self::Group { .. } => self
                .as_group()
                .filter(|(id, _)| group_id.is_none_or(|group_id| *id == group_id)),
        }
    }

    fn find_mut(&mut self, id: &str) -> Option<&mut Self> {
        if self.id() == id {
            return Some(self);
        }
        match self {
            Self::Split { children, .. } => {
                children.iter_mut().find_map(|child| child.find_mut(id))
            }
            Self::Group { .. } => None,
        }
    }

    fn collect_groups<'a>(&'a self, groups: &mut Vec<&'a Self>) {
        match self {
            Self::Group { .. } => groups.push(self),
            Self::Split { children, .. } => {
                for child in children {
                    child.collect_groups(groups);
                }
            }
        }
    }

    fn detach(&mut self, tab_id: &str) -> Option<(String, usize)> {
        match self {
            Self::Group {
                id,
                tab_ids,
                active_tab_id,
            } => {
                let index = tab_ids.iter().position(|tab| tab == tab_id)?;
                tab_ids.remove(index);
                if active_tab_id.as_deref() == Some(tab_id) {
                    *active_tab_id = tab_ids.get(index).or_else(|| tab_ids.last()).cloned();
                }
                Some((id.clone(), index))
            }
            Self::Split { children, .. } => {
                children.iter_mut().find_map(|child| child.detach(tab_id))
            }
        }
    }

    fn split_group(
        &mut self,
        group_id: &str,
        edge: DropEdge,
        new_group: &Self,
        split_id: &str,
    ) -> bool {
        let (split_axis, before) = match edge {
            DropEdge::Left => (SplitAxis::Horizontal, true),
            DropEdge::Right => (SplitAxis::Horizontal, false),
            DropEdge::Top => (SplitAxis::Vertical, true),
            DropEdge::Bottom => (SplitAxis::Vertical, false),
        };
        match self {
            Self::Group { id, .. } if id == group_id => {
                let mut children = vec![self.clone(), new_group.clone()];
                if before {
                    children.swap(0, 1);
                }
                *self = Self::Split {
                    id: split_id.to_owned(),
                    axis: split_axis,
                    children,
                    weights: vec![1, 1],
                };
                true
            }
            Self::Group { .. } => false,
            Self::Split {
                axis,
                children,
                weights,
                ..
            } => {
                if *axis == split_axis
                    && weights.len() == children.len()
                    && let Some(index) = children
                        .iter()
                        .position(|child| matches!(child, Self::Group { id, .. } if id == group_id))
                {
                    if weights[index] == 1 {
                        for weight in weights.iter_mut() {
                            // shortcut: doubling saturates at u32::MAX, widen weights if exact ratios are needed there.
                            *weight = weight.saturating_mul(2);
                        }
                    }
                    let new_weight = weights[index] / 2;
                    weights[index] -= new_weight;
                    let insert_at = if before { index } else { index + 1 };
                    children.insert(insert_at, new_group.clone());
                    weights.insert(insert_at, new_weight);
                    return true;
                }
                children
                    .iter_mut()
                    .any(|child| child.split_group(group_id, edge, new_group, split_id))
            }
        }
    }

    fn normalize(self) -> Option<Self> {
        match self {
            Self::Group {
                id,
                tab_ids,
                mut active_tab_id,
            } => {
                let first = tab_ids.first()?;
                if !active_tab_id
                    .as_ref()
                    .is_some_and(|active| tab_ids.contains(active))
                {
                    active_tab_id = Some(first.clone());
                }
                Some(Self::Group {
                    id,
                    tab_ids,
                    active_tab_id,
                })
            }
            Self::Split {
                id,
                axis,
                children,
                weights,
            } if children.len() == weights.len() && !weights.contains(&0) => {
                let mut remaining: Vec<_> = children
                    .into_iter()
                    .zip(weights)
                    .filter_map(|(child, weight)| Some((child.normalize()?, weight)))
                    .collect();
                if remaining.len() < 2 {
                    return remaining.pop().map(|(child, _)| child);
                }
                let mut children = Vec::with_capacity(remaining.len());
                let mut weights = Vec::with_capacity(remaining.len());
                let mut remaining = remaining.into_iter();
                while let Some((child, weight)) = remaining.next() {
                    match child {
                        Self::Split {
                            axis: child_axis,
                            children: nested,
                            weights: nested_weights,
                            ..
                        } if child_axis == axis
                            && nested.len() == nested_weights.len()
                            && !nested_weights.contains(&0) =>
                        {
                            let expanded = flatten_weights(
                                weight,
                                &nested_weights,
                                &mut weights,
                                remaining.as_mut_slice(),
                            );
                            weights.extend(expanded);
                            children.extend(nested);
                        }
                        child => {
                            children.push(child);
                            weights.push(weight);
                        }
                    }
                }
                Some(Self::Split {
                    id,
                    axis,
                    children,
                    weights,
                })
            }
            // Leave malformed weight lists to validation so normalization never discards their nodes.
            node => Some(node),
        }
    }

    fn validate<'a>(
        &'a self,
        parent_axis: Option<SplitAxis>,
        node_ids: &mut HashSet<&'a str>,
        all_tabs: &mut HashSet<&'a str>,
    ) -> Result<(), DockTreeError> {
        if !node_ids.insert(self.id()) {
            return Err(DockTreeError::DuplicateNodeId(self.id().to_owned()));
        }
        match self {
            Self::Split {
                id,
                axis,
                children,
                weights,
            } => {
                if children.len() < 2 {
                    return Err(DockTreeError::SplitTooFewChildren(id.clone()));
                }
                validate_weights(id, children.len(), weights)?;
                if parent_axis == Some(*axis) {
                    return Err(DockTreeError::NestedSameAxis(id.clone()));
                }
                for child in children {
                    child.validate(Some(*axis), node_ids, all_tabs)?;
                }
            }
            Self::Group {
                id,
                tab_ids,
                active_tab_id,
            } => {
                if tab_ids.is_empty() {
                    return Err(DockTreeError::EmptyGroup(id.clone()));
                }
                for tab_id in tab_ids {
                    if !all_tabs.insert(tab_id) {
                        return Err(DockTreeError::DuplicateTab(tab_id.clone()));
                    }
                }
                if active_tab_id
                    .as_ref()
                    .is_none_or(|active| !tab_ids.contains(active))
                {
                    return Err(DockTreeError::InvalidActiveTab(id.clone()));
                }
            }
        }
        Ok(())
    }
}

fn validate_weights(id: &str, child_count: usize, weights: &[u32]) -> Result<(), DockTreeError> {
    if weights.len() != child_count {
        return Err(DockTreeError::WeightsMismatch(id.to_owned()));
    }
    if weights.contains(&0) {
        return Err(DockTreeError::ZeroWeight(id.to_owned()));
    }
    Ok(())
}

fn flatten_weights(
    slot_weight: u32,
    child_weights: &[u32],
    before: &mut [u32],
    after: &mut [(DockNode, u32)],
) -> Vec<u32> {
    let total = child_weights
        .iter()
        .copied()
        .try_fold(0u32, u32::checked_add);
    // Scale both levels by the child's weight total to keep every sibling's share.
    if let Some(total) = total
        && before
            .iter()
            .chain(after.iter().map(|(_, weight)| weight))
            .all(|&weight| weight.checked_mul(total).is_some())
        && let Some(expanded) = child_weights
            .iter()
            .map(|&weight| slot_weight.checked_mul(weight))
            .collect::<Option<Vec<_>>>()
    {
        for weight in before
            .iter_mut()
            .chain(after.iter_mut().map(|(_, weight)| weight))
        {
            *weight *= total;
        }
        return expanded;
    }
    proportional_weights(slot_weight, child_weights)
}

fn proportional_weights(weight: u32, weights: &[u32]) -> Vec<u32> {
    let budget = u128::from(weight);
    if budget < weights.len() as u128 {
        return vec![1; weights.len()];
    }
    let total: u128 = weights.iter().copied().map(u128::from).sum();
    let mut prefix = 0;
    let mut assigned = 0;
    weights
        .iter()
        .enumerate()
        .map(|(index, &child_weight)| {
            prefix += u128::from(child_weight);
            // Round cumulative shares while reserving at least one unit for each remaining child.
            let remaining = (weights.len() - index - 1) as u128;
            let end = (budget * prefix / total).clamp(assigned + 1, budget - remaining);
            let share = u32::try_from(end - assigned)
                .expect("a child share fits in its parent's u32 weight");
            assigned = end;
            share
        })
        .collect()
}

#[cfg(test)]
mod tests;
