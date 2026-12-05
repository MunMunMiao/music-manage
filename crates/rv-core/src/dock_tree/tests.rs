use super::*;
use serde_json::json;

fn group(id: &str, tabs: &[&str]) -> DockNode {
    DockNode::Group {
        id: id.into(),
        tab_ids: tabs.iter().map(|tab| (*tab).into()).collect(),
        active_tab_id: tabs.first().map(|tab| (*tab).into()),
    }
}

fn split(id: &str, axis: SplitAxis, children: Vec<DockNode>, weights: &[u32]) -> DockNode {
    DockNode::Split {
        id: id.into(),
        axis,
        children,
        weights: weights.to_vec(),
    }
}

fn docks(root: DockNode, active: &str) -> DockZones {
    DockZones {
        left: DockZone {
            open: false,
            size: 300,
            root: None,
            active_group_id: None,
        },
        right: DockZone {
            open: true,
            size: 360,
            root: Some(root),
            active_group_id: Some(active.into()),
        },
        bottom: DockZone {
            open: false,
            size: 240,
            root: None,
            active_group_id: None,
        },
    }
}

fn split_at(group_id: &str, edge: DropEdge, new_group_id: &str, new_split_id: &str) -> Placement {
    Placement::Split {
        group_id: group_id.into(),
        edge,
        new_group_id: new_group_id.into(),
        new_split_id: new_split_id.into(),
    }
}

fn location(zone: DockZoneId, group_id: &str, index: usize) -> TabLocation {
    TabLocation {
        zone,
        group_id: group_id.into(),
        index,
    }
}

#[test]
fn place_split_right_wraps_group_in_horizontal_split() {
    let mut zones = docks(group("g1", &["a", "b"]), "g1");
    let placed = zones.place(
        "b".into(),
        DockZoneId::Right,
        split_at("g1", DropEdge::Right, "g2", "s1"),
    );

    assert_eq!(placed, Ok(location(DockZoneId::Right, "g2", 0)));
    assert_eq!(
        zones.right.root,
        Some(split(
            "s1",
            SplitAxis::Horizontal,
            vec![group("g1", &["a"]), group("g2", &["b"])],
            &[1, 1],
        ))
    );
    assert_eq!(zones.right.active_group_id.as_deref(), Some("g2"));
    assert_eq!(zones.tab_ids(), ["a", "b"]);
    assert_eq!(zones.validate(), Ok(()));
}

#[test]
fn place_split_left_and_top_wrap_with_the_new_group_first() {
    for (edge, axis) in [
        (DropEdge::Left, SplitAxis::Horizontal),
        (DropEdge::Top, SplitAxis::Vertical),
    ] {
        let mut zones = docks(group("g1", &["a", "b"]), "g1");
        assert_eq!(
            zones.place(
                "b".into(),
                DockZoneId::Right,
                split_at("g1", edge, "g2", "s1")
            ),
            Ok(location(DockZoneId::Right, "g2", 0))
        );
        assert_eq!(
            zones.right.root,
            Some(split(
                "s1",
                axis,
                vec![group("g2", &["b"]), group("g1", &["a"])],
                &[1, 1]
            ))
        );
        assert_eq!(zones.validate(), Ok(()));
    }
}

#[test]
fn place_split_cross_axis_wraps_a_nested_group() {
    let first = group("g1", &["a"]);
    let mut zones = docks(
        split(
            "s1",
            SplitAxis::Horizontal,
            vec![first.clone(), group("g2", &["b", "c"])],
            &[2, 3],
        ),
        "g2",
    );
    assert_eq!(
        zones.place(
            "c".into(),
            DockZoneId::Right,
            split_at("g2", DropEdge::Bottom, "g3", "s2")
        ),
        Ok(location(DockZoneId::Right, "g3", 0))
    );
    let wrapped = split(
        "s2",
        SplitAxis::Vertical,
        vec![group("g2", &["b"]), group("g3", &["c"])],
        &[1, 1],
    );
    assert_eq!(
        zones.right.root,
        Some(split(
            "s1",
            SplitAxis::Horizontal,
            vec![first, wrapped],
            &[2, 3]
        ))
    );
    assert_eq!(zones.validate(), Ok(()));
}

#[test]
fn place_split_same_axis_inserts_sibling_and_halves_weight() {
    let mut zones = docks(
        split(
            "s1",
            SplitAxis::Horizontal,
            vec![group("g1", &["a"]), group("g2", &["b", "c"])],
            &[2, 2],
        ),
        "g2",
    );
    let placed = zones.place(
        "c".into(),
        DockZoneId::Right,
        split_at("g2", DropEdge::Right, "g3", "unused"),
    );

    assert_eq!(placed, Ok(location(DockZoneId::Right, "g3", 0)));
    assert_eq!(
        zones.right.root,
        Some(split(
            "s1",
            SplitAxis::Horizontal,
            vec![
                group("g1", &["a"]),
                group("g2", &["b"]),
                group("g3", &["c"])
            ],
            &[2, 1, 1],
        ))
    );
    assert_eq!(zones.validate(), Ok(()));
}

#[test]
fn place_into_own_edge_is_noop() {
    let original = docks(group("g1", &["a"]), "g1");
    let mut zones = original.clone();
    let placed = zones.place(
        "a".into(),
        DockZoneId::Right,
        split_at("g1", DropEdge::Left, "g2", "s1"),
    );

    assert_eq!(placed, Ok(location(DockZoneId::Right, "g1", 0)));
    assert_eq!(zones, original);
}

#[test]
fn removing_last_tab_collapses_and_closes_zone() {
    let mut zones = docks(
        split(
            "s1",
            SplitAxis::Horizontal,
            vec![group("g1", &["a"]), group("g2", &["b"])],
            &[1, 1],
        ),
        "g2",
    );

    assert_eq!(
        zones.remove("b"),
        Some(location(DockZoneId::Right, "g2", 0))
    );
    assert_eq!(zones.right.root, Some(group("g1", &["a"])));
    assert_eq!(zones.right.active_group_id.as_deref(), Some("g1"));
    assert!(zones.right.open);
    assert_eq!(
        zones.remove("a"),
        Some(location(DockZoneId::Right, "g1", 0))
    );
    assert_eq!(zones.right.root, None);
    assert_eq!(zones.right.active_group_id, None);
    assert!(!zones.right.open);
    assert_eq!(zones.remove("a"), None);
    assert_eq!(zones.validate(), Ok(()));
}

#[test]
fn moving_across_zones_opens_target_and_sets_active_group() {
    let mut zones = docks(group("g1", &["a"]), "g1");

    let placed = zones.place(
        "a".into(),
        DockZoneId::Bottom,
        Placement::ActiveGroup {
            new_group_id: "g2".into(),
        },
    );
    assert_eq!(placed, Ok(location(DockZoneId::Bottom, "g2", 0)));
    assert_eq!(zones.bottom.root, Some(group("g2", &["a"])));
    assert_eq!(zones.bottom.active_group_id.as_deref(), Some("g2"));
    assert!(zones.bottom.open);
    assert_eq!(zones.right.root, None);
    assert_eq!(zones.right.active_group_id, None);
    assert!(!zones.right.open);
    assert_eq!(zones.validate(), Ok(()));
}

#[test]
fn placing_a_new_tab_seeds_the_open_empty_zone() {
    let mut zones = docks(group("g1", &["a"]), "g1");
    zones.right.root = None;
    zones.right.active_group_id = None;
    assert!(zones.right.open);
    assert_eq!(zones.validate(), Ok(()));

    assert_eq!(
        zones.place(
            "b".into(),
            DockZoneId::Right,
            Placement::ActiveGroup {
                new_group_id: "g2".into()
            }
        ),
        Ok(location(DockZoneId::Right, "g2", 0))
    );
    assert_eq!(zones.right.root, Some(group("g2", &["b"])));
    assert_eq!(zones.right.active_group_id.as_deref(), Some("g2"));
    assert_eq!(zones.validate(), Ok(()));
}

#[test]
fn moving_from_a_multi_tab_group_seeds_an_empty_zone() {
    let mut zones = docks(group("g1", &["a", "b"]), "g1");

    assert_eq!(
        zones.place(
            "a".into(),
            DockZoneId::Left,
            Placement::ActiveGroup {
                new_group_id: "g2".into()
            }
        ),
        Ok(location(DockZoneId::Left, "g2", 0))
    );
    assert_eq!(zones.left.root, Some(group("g2", &["a"])));
    assert_eq!(zones.right.root, Some(group("g1", &["b"])));
    assert_eq!(zones.left.active_group_id.as_deref(), Some("g2"));
    assert!(zones.left.open);
    assert!(zones.right.open);
    assert_eq!(zones.validate(), Ok(()));
}

#[test]
fn placing_the_last_tab_of_a_group_into_its_sibling_collapses_the_split() {
    let mut zones = docks(
        split(
            "s1",
            SplitAxis::Horizontal,
            vec![group("g1", &["a"]), group("g2", &["b"])],
            &[1, 1],
        ),
        "g2",
    );
    assert_eq!(
        zones.place(
            "b".into(),
            DockZoneId::Right,
            Placement::Into {
                group_id: "g1".into(),
                index: Some(0)
            }
        ),
        Ok(location(DockZoneId::Right, "g1", 0))
    );
    assert_eq!(zones.right.root, Some(group("g1", &["b", "a"])));
    assert_eq!(zones.right.active_group_id.as_deref(), Some("g1"));
    assert_eq!(zones.validate(), Ok(()));
}

#[test]
fn validate_rejects_each_broken_invariant() {
    use DockTreeError::*;
    use SplitAxis::Horizontal;

    let children = vec![group("g1", &["a"]), group("g2", &["b"])];
    let cases = [
        (
            split("g1", Horizontal, children.clone(), &[1, 1]),
            "g1",
            DuplicateNodeId("g1".into()),
        ),
        (
            split("s1", Horizontal, vec![group("g1", &["a"])], &[1]),
            "g1",
            SplitTooFewChildren("s1".into()),
        ),
        (
            split("s1", Horizontal, children.clone(), &[1]),
            "g1",
            WeightsMismatch("s1".into()),
        ),
        (
            split("s1", Horizontal, children.clone(), &[0, 1]),
            "g1",
            ZeroWeight("s1".into()),
        ),
        (
            split(
                "s1",
                Horizontal,
                vec![
                    split("s2", Horizontal, children.clone(), &[1, 1]),
                    group("g3", &["c"]),
                ],
                &[1, 1],
            ),
            "g1",
            NestedSameAxis("s2".into()),
        ),
        (group("g1", &[]), "g1", EmptyGroup("g1".into())),
        (group("g1", &["a", "a"]), "g1", DuplicateTab("a".into())),
        (
            DockNode::Group {
                id: "g1".into(),
                tab_ids: vec!["a".into()],
                active_tab_id: Some("missing".into()),
            },
            "g1",
            InvalidActiveTab("g1".into()),
        ),
        (
            DockNode::Group {
                id: "g1".into(),
                tab_ids: vec!["a".into()],
                active_tab_id: None,
            },
            "g1",
            InvalidActiveTab("g1".into()),
        ),
        (
            split("s1", Horizontal, children, &[1, 1]),
            "s1",
            InvalidActiveGroup(DockZoneId::Right),
        ),
    ];
    for (root, active, error) in cases {
        assert_eq!(docks(root, active).validate(), Err(error));
    }

    let mut zones = docks(group("g1", &["a"]), "g1");
    zones.right.active_group_id = None;
    assert_eq!(zones.validate(), Err(InvalidActiveGroup(DockZoneId::Right)));
    zones.right.active_group_id = Some("g1".into());
    zones.left.root = Some(group("g1", &["b"]));
    zones.left.active_group_id = Some("g1".into());
    assert_eq!(zones.validate(), Err(DuplicateNodeId("g1".into())));
    zones.left.root = Some(group("g2", &["a"]));
    zones.left.active_group_id = Some("g2".into());
    assert_eq!(zones.validate(), Err(DuplicateTab("a".into())));
}

#[test]
fn serde_roundtrip_uses_camel_case_tags() {
    let value = json!({
        "open": true,
        "size": 360,
        "activeGroupId": "g2",
        "root": {
            "type": "split",
            "id": "s1",
            "axis": "horizontal",
            "children": [
                {"type": "group", "id": "g1", "tabIds": ["a"], "activeTabId": "a"},
                {"type": "group", "id": "g2", "tabIds": ["b"], "activeTabId": "b"},
            ],
            "weights": [1, 1],
        }
    });
    let zone: DockZone = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(zone).unwrap(), value);

    let value =
        json!({"id": "a", "plugin": "example", "title": "Example", "state": {"customKey": [1, 2]}});
    let tab: TabRecord = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(tab).unwrap(), value);
    let minimal: TabRecord =
        serde_json::from_value(json!({"id": "a", "plugin": "example"})).unwrap();
    assert_eq!(minimal.title, None);
    assert!(minimal.state.is_null());
}

#[test]
fn place_split_before_unit_weight_doubles_siblings() {
    for (sibling, doubled) in [(3, 6), (u32::MAX, u32::MAX)] {
        let mut zones = docks(
            split(
                "s1",
                SplitAxis::Vertical,
                vec![group("g1", &["a"]), group("g2", &["b", "c"])],
                &[sibling, 1],
            ),
            "g2",
        );
        zones
            .place(
                "c".into(),
                DockZoneId::Right,
                split_at("g2", DropEdge::Top, "g3", "unused"),
            )
            .unwrap();

        assert_eq!(
            zones.right.root,
            Some(split(
                "s1",
                SplitAxis::Vertical,
                vec![
                    group("g1", &["a"]),
                    group("g3", &["c"]),
                    group("g2", &["b"])
                ],
                &[doubled, 1, 1],
            ))
        );
        assert_eq!(zones.validate(), Ok(()));
    }
}

#[test]
fn removing_a_group_flattens_new_same_axis_siblings_proportionally() {
    for (sibling, incoming, nested_weights, expected) in [
        (4, 10, [1, 2], [12, 10, 20]),
        (4, 1, [1, 2], [12, 1, 2]),
        (u32::MAX, 10, [1, 2], [u32::MAX, 3, 7]),
        (1, u32::MAX, [1, 2], [1, u32::MAX / 3, u32::MAX / 3 * 2]),
        (4, 10, [u32::MAX, 1], [4, 9, 1]),
    ] {
        let first = group("g0", &["a"]);
        let second = group("g1", &["b"]);
        let third = group("g2", &["c"]);
        let mut zones = docks(
            split(
                "outer",
                SplitAxis::Horizontal,
                vec![
                    first.clone(),
                    split(
                        "middle",
                        SplitAxis::Vertical,
                        vec![
                            split(
                                "inner",
                                SplitAxis::Horizontal,
                                vec![second.clone(), third.clone()],
                                &nested_weights,
                            ),
                            group("gone", &["d"]),
                        ],
                        &[1, 1],
                    ),
                ],
                &[sibling, incoming],
            ),
            "gone",
        );

        assert_eq!(zones.validate(), Ok(()));
        assert_eq!(
            zones.groups(DockZoneId::Right),
            [&first, &second, &third, &group("gone", &["d"])]
        );
        assert_eq!(
            zones.remove("d"),
            Some(location(DockZoneId::Right, "gone", 0))
        );
        assert_eq!(
            zones.right.root,
            Some(split(
                "outer",
                SplitAxis::Horizontal,
                vec![first, second, third],
                &expected
            ))
        );
        assert_eq!(zones.right.active_group_id.as_deref(), Some("g0"));
        assert_eq!(zones.tab_ids(), ["a", "b", "c"]);
        assert_eq!(zones.validate(), Ok(()));
    }
}

#[test]
fn flattening_default_splits_keeps_the_untouched_groups_share() {
    let first = group("g1", &["a"]);
    let second = group("g3", &["c"]);
    let third = group("g4", &["d"]);
    let middle = split(
        "middle",
        SplitAxis::Vertical,
        vec![
            group("g2", &["b"]),
            split(
                "inner",
                SplitAxis::Horizontal,
                vec![second.clone(), third.clone()],
                &[1, 1],
            ),
        ],
        &[1, 1],
    );
    for (children, expected_children, expected_weights) in [
        (
            vec![first.clone(), middle.clone()],
            vec![first.clone(), second.clone(), third.clone()],
            [2, 1, 1],
        ),
        (
            vec![middle, first.clone()],
            vec![second, third, first],
            [1, 1, 2],
        ),
    ] {
        let mut zones = docks(
            split("outer", SplitAxis::Horizontal, children, &[1, 1]),
            "g2",
        );
        assert_eq!(
            zones.remove("b"),
            Some(location(DockZoneId::Right, "g2", 0))
        );
        assert_eq!(
            zones.right.root,
            Some(split(
                "outer",
                SplitAxis::Horizontal,
                expected_children,
                &expected_weights
            ))
        );
        assert_eq!(zones.validate(), Ok(()));
    }
}

#[test]
fn removing_active_tabs_selects_the_same_index_or_the_last_tab() {
    let mut zones = docks(group("g1", &["a", "b", "c"]), "g1");
    let original = zones.clone();
    assert!(!zones.activate("unknown"));
    assert_eq!(zones, original);

    assert!(zones.activate("b"));
    assert_eq!(
        zones.remove("b"),
        Some(location(DockZoneId::Right, "g1", 1))
    );
    assert_eq!(
        zones.right.root,
        Some(DockNode::Group {
            id: "g1".into(),
            tab_ids: vec!["a".into(), "c".into()],
            active_tab_id: Some("c".into()),
        })
    );
    assert_eq!(
        zones.remove("c"),
        Some(location(DockZoneId::Right, "g1", 1))
    );
    assert_eq!(zones.right.root, Some(group("g1", &["a"])));
}

#[test]
fn into_inserts_at_an_index_and_rejects_unknown_groups() {
    let mut zones = docks(group("g1", &["a", "b"]), "g1");
    let original = zones.clone();
    let into = |group_id: &str, index| Placement::Into {
        group_id: group_id.into(),
        index,
    };

    for zone in [DockZoneId::Left, DockZoneId::Right] {
        assert_eq!(
            zones.place("a".into(), zone, into("missing", None)),
            Err(DockTreeError::UnknownGroup("missing".into()))
        );
        assert_eq!(zones, original);
    }
    assert_eq!(
        zones.place("c".into(), DockZoneId::Right, into("g1", Some(0))),
        Ok(location(DockZoneId::Right, "g1", 0))
    );
    assert_eq!(zones.group_tabs("g1").unwrap(), ["c", "a", "b"]);
    assert_eq!(
        zones.place("c".into(), DockZoneId::Right, into("g1", Some(20))),
        Ok(location(DockZoneId::Right, "g1", 2))
    );
    assert_eq!(zones.group_tabs("g1").unwrap(), ["a", "b", "c"]);
    assert!(zones.reorder("g1", 2, 0));
    assert!(!zones.reorder("g1", 3, 0));
    assert!(!zones.reorder("g1", 0, 3));
    assert_eq!(zones.tab_ids(), ["c", "a", "b"]);
    assert_eq!(zones.validate(), Ok(()));
}

#[test]
fn activating_a_tab_selects_its_group_for_active_group_placement() {
    let mut zones = docks(
        split(
            "s1",
            SplitAxis::Horizontal,
            vec![group("g1", &["a"]), group("g2", &["b"])],
            &[1, 1],
        ),
        "g1",
    );
    zones.right.open = false;

    assert!(zones.activate("b"));
    assert!(zones.right.open);
    assert_eq!(zones.right.active_group_id.as_deref(), Some("g2"));
    assert_eq!(
        zones.place(
            "c".into(),
            DockZoneId::Right,
            Placement::ActiveGroup {
                new_group_id: "g1".into()
            }
        ),
        Ok(location(DockZoneId::Right, "g2", 1))
    );
    assert_eq!(zones.group_tabs("g2").unwrap(), ["b", "c"]);
}

#[test]
fn invalid_placements_preserve_the_original_tab_and_tree() {
    let original = docks(group("g1", &["a", "b"]), "g1");
    let mut zones = original.clone();
    assert_eq!(
        zones.place(
            "b".into(),
            DockZoneId::Right,
            split_at("missing", DropEdge::Left, "g2", "s1")
        ),
        Err(DockTreeError::UnknownGroup("missing".into()))
    );
    assert_eq!(
        zones.place(
            "b".into(),
            DockZoneId::Bottom,
            Placement::ActiveGroup {
                new_group_id: "g1".into()
            },
        ),
        Err(DockTreeError::DuplicateNodeId("g1".into()))
    );
    assert_eq!(
        zones.place(
            "b".into(),
            DockZoneId::Right,
            split_at("g1", DropEdge::Bottom, "g1", "s1")
        ),
        Err(DockTreeError::DuplicateNodeId("g1".into()))
    );
    assert_eq!(zones, original);
}

#[test]
fn set_weights_validates_the_split_and_the_new_weights() {
    let root = split(
        "s1",
        SplitAxis::Horizontal,
        vec![group("g1", &["a"]), group("g2", &["b"])],
        &[1, 1],
    );
    let original = docks(root, "g1");
    let mut zones = original.clone();
    assert_eq!(
        zones.set_weights("g1", vec![3, 5]),
        Err(DockTreeError::UnknownSplit("g1".into()))
    );
    assert_eq!(
        zones.set_weights("s1", vec![3]),
        Err(DockTreeError::WeightsMismatch("s1".into()))
    );
    assert_eq!(
        zones.set_weights("s1", vec![0, 5]),
        Err(DockTreeError::ZeroWeight("s1".into()))
    );
    assert_eq!(zones, original);
    assert_eq!(zones.set_weights("s1", vec![3, 5]), Ok(()));
    assert!(matches!(zones.right.root, Some(DockNode::Split { weights, .. }) if weights == [3, 5]));
}
