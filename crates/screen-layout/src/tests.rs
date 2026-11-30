use super::*;

fn mon(id: &str, x: i32, y: i32, w: i32, h: i32, primary: bool) -> Monitor {
    Monitor {
        id: id.into(),
        rect: Rect::new(x, y, w, h),
        dpi: 96,
        primary,
    }
}

/// Host: 2560x1440 primary at 0,0 plus 1920x1080 on the LEFT at negative coords.
/// Laptop: 1920x1200 placed to the right of the host primary.
fn desk_and_laptop() -> Layout {
    let host = MachineScreens {
        monitors: vec![
            mon("H1", 0, 0, 2560, 1440, true),
            mon("H2", -1920, 180, 1920, 1080, false),
        ],
        offset: (0, 0),
    };
    let laptop = MachineScreens {
        monitors: vec![mon("L1", 0, 0, 1920, 1200, true)],
        offset: (2560, 100),
    };
    Layout::new(vec![host, laptop], LayoutOptions::default())
}

#[test]
fn local_right_edge_transitions_to_laptop_preserving_y() {
    let l = desk_and_laptop();
    let t = l
        .local_edge_transition(HOST, (2558, 600), (2559, 600))
        .expect("transition");
    assert_eq!(t.to_machine, 1);
    // world y 600 -> laptop local y 500; placed 1px inside left edge
    assert_eq!((t.x, t.y), (1, 500));
}

#[test]
fn no_transition_where_edges_do_not_overlap() {
    let l = desk_and_laptop();
    // y=50 is above the laptop (laptop world y starts at 100) => wall
    assert!(l
        .local_edge_transition(HOST, (2558, 50), (2559, 50))
        .is_none());
    // y=1350 is below the laptop bottom (100+1200=1300)
    assert!(l
        .local_edge_transition(HOST, (2558, 1350), (2559, 1350))
        .is_none());
}

#[test]
fn moving_away_from_edge_does_not_transition() {
    let l = desk_and_laptop();
    assert!(l
        .local_edge_transition(HOST, (2559, 600), (2559, 600))
        .is_some());
    // moved left onto... still on edge pixel? no: x decreased → away
    assert!(l
        .local_edge_transition(HOST, (2559, 600), (2558, 600))
        .is_none());
}

#[test]
fn internal_edges_between_local_monitors_never_transition() {
    let l = desk_and_laptop();
    // Left edge of H1 at x=0 continues into H2 for y in 180..1260
    assert!(l.local_edge_transition(HOST, (1, 500), (0, 500)).is_none());
    // left edge of H2 (negative coordinates) has no neighbour → none
    assert!(l
        .local_edge_transition(HOST, (-1919, 500), (-1920, 500))
        .is_none());
}

#[test]
fn remote_cursor_moves_and_returns_to_host() {
    let l = desk_and_laptop();
    // On laptop at (1,500), moving left by 5 crosses its left edge → back to host at world y 600
    match l.move_remote(1, (1, 500), (-5, 0)) {
        MoveOutcome::Transition(t) => {
            assert_eq!(t.to_machine, HOST);
            assert_eq!((t.x, t.y), (2558, 600)); // 1px inside the host's right edge pixel
        }
        o => panic!("{o:?}"),
    }
    // Moving right is clamped (no machine on the right)
    assert_eq!(
        l.move_remote(1, (1900, 500), (100, 0)),
        MoveOutcome::Moved { x: 1919, y: 500 }
    );
    // Vertical clamp
    assert_eq!(
        l.move_remote(1, (500, 10), (0, -50)),
        MoveOutcome::Moved { x: 500, y: 0 }
    );
}

#[test]
fn entry_point_does_not_bounce_back_immediately() {
    let l = desk_and_laptop();
    let t = l
        .local_edge_transition(HOST, (2558, 600), (2559, 600))
        .unwrap();
    // A purely vertical move right after entering must not return to the host.
    assert!(matches!(
        l.move_remote(1, (t.x, t.y), (0, 3)),
        MoveOutcome::Moved { .. }
    ));
    // Returning host entry point sits 1px inside the edge: vertical motion there is no transition.
    let back = match l.move_remote(1, (t.x, t.y), (-2, 0)) {
        MoveOutcome::Transition(b) => b,
        o => panic!("{o:?}"),
    };
    assert!(l
        .local_edge_transition(HOST, (back.x, back.y), (back.x, back.y + 1))
        .is_none());
}

#[test]
fn laptop_above_and_below() {
    let host = MachineScreens {
        monitors: vec![mon("H1", 0, 0, 1920, 1080, true)],
        offset: (0, 0),
    };
    let above = MachineScreens {
        monitors: vec![mon("A", 0, 0, 1280, 800, true)],
        offset: (320, -800),
    };
    let below = MachineScreens {
        monitors: vec![mon("B", -100, -100, 1920, 1080, true)], // negative local coords
        offset: (100, 1180),
    };
    let l = Layout::new(vec![host, above, below], LayoutOptions::default());
    let t = l.local_edge_transition(HOST, (1000, 1), (1000, 0)).unwrap();
    assert_eq!(t.to_machine, 1);
    assert_eq!((t.x, t.y), (680, 798));
    let t = l
        .local_edge_transition(HOST, (1000, 1078), (1000, 1079))
        .unwrap();
    assert_eq!(t.to_machine, 2);
    // world (1000, 1080) → below local (1000-100, 1080-1180) = (900,-100) → +1 inset
    assert_eq!((t.x, t.y), (900, -99));
    // From "below" going up returns to the host
    match l.move_remote(2, (900, -99), (0, -3)) {
        MoveOutcome::Transition(t) => {
            assert_eq!(t.to_machine, HOST);
            assert_eq!((t.x, t.y), (1000, 1078));
        }
        o => panic!("{o:?}"),
    }
    // Outside the overlap of "above" (x < 320 world) there is no link.
    assert!(l.local_edge_transition(HOST, (100, 1), (100, 0)).is_none());
}

#[test]
fn remote_multi_monitor_and_gaps() {
    // Client with two monitors side by side, the second lower: gap in the top-right area.
    let host = MachineScreens {
        monitors: vec![mon("H", 0, 0, 1920, 1080, true)],
        offset: (0, 0),
    };
    let client = MachineScreens {
        monitors: vec![
            mon("C1", 0, 0, 1920, 1080, true),
            mon("C2", 1920, 500, 1280, 1024, false),
        ],
        offset: (1920, 0),
    };
    let l = Layout::new(vec![host, client], LayoutOptions::default());
    // Crossing from C1 into C2 at y=600 works (within C2).
    assert_eq!(
        l.move_remote(1, (1910, 600), (20, 0)),
        MoveOutcome::Moved { x: 1930, y: 600 }
    );
    // At y=100 there is no C2: gap behaves like a wall.
    assert_eq!(
        l.move_remote(1, (1910, 100), (20, 0)),
        MoveOutcome::Moved { x: 1919, y: 100 }
    );
    // Moving down inside C2 past C1's bottom stays in C2.
    assert_eq!(
        l.move_remote(1, (2000, 1000), (0, 400)),
        MoveOutcome::Moved { x: 2000, y: 1400 }
    );
}

#[test]
fn mixed_dpi_and_resolution_mapping_preserves_world_position() {
    let host = MachineScreens {
        monitors: vec![mon("4K", 0, 0, 3840, 2160, true)],
        offset: (0, 0),
    };
    let mut laptop_mon = mon("L", 0, 0, 2880, 1800, true);
    laptop_mon.dpi = 192;
    let laptop = MachineScreens {
        monitors: vec![laptop_mon],
        offset: (-2880, 360),
    };
    let l = Layout::new(vec![host, laptop], LayoutOptions::default());
    let t = l.local_edge_transition(HOST, (1, 1000), (0, 1000)).unwrap();
    assert_eq!((t.to_machine, t.x, t.y), (1, 2878, 640));
}

#[test]
fn corner_dead_zone_and_disabled_edges() {
    let mut l = desk_and_laptop();
    l.options.corner_dead_zone = 20;
    assert!(l
        .local_edge_transition(HOST, (2558, 5), (2559, 5))
        .is_none());
    assert!(l
        .local_edge_transition(HOST, (2558, 600), (2559, 600))
        .is_some());
    let l = l.with_disabled_edges(&[EdgeRef {
        machine: HOST,
        monitor_id: "H1".into(),
        side: Side::Right,
    }]);
    assert!(l
        .local_edge_transition(HOST, (2558, 600), (2559, 600))
        .is_none());
}

#[test]
fn adjacency_tolerance_bridges_small_gaps() {
    let mut l = desk_and_laptop();
    l.machines[1].offset = (2565, 100); // 5px gap
    assert!(l
        .local_edge_transition(HOST, (2558, 600), (2559, 600))
        .is_some());
    l.machines[1].offset = (2600, 100); // 40px gap: not touching
    assert!(l
        .local_edge_transition(HOST, (2558, 600), (2559, 600))
        .is_none());
}

#[test]
fn default_offset_places_new_machine_on_the_right() {
    let l = Layout::new(
        vec![MachineScreens {
            monitors: vec![
                mon("H1", 0, 0, 2560, 1440, true),
                mon("H2", -1920, 0, 1920, 1080, false),
            ],
            offset: (0, 0),
        }],
        LayoutOptions::default(),
    );
    let laptop = MachineScreens {
        monitors: vec![mon("L", 0, 0, 1920, 1200, true)],
        offset: (0, 0),
    };
    assert_eq!(l.default_offset(&laptop), (2560, 0));
}

#[test]
fn huge_deltas_do_not_overflow_or_escape() {
    let l = desk_and_laptop();
    assert_eq!(
        l.move_remote(1, (100, 100), (0, i32::MAX)),
        MoveOutcome::Moved { x: 100, y: 1199 }
    );
    // Starting outside any monitor is clamped first.
    assert!(matches!(
        l.move_remote(1, (-50_000, 50_000), (1, 0)),
        MoveOutcome::Moved { .. } | MoveOutcome::Transition(_)
    ));
}

/// The Mac case: a remote PC's two screens placed on both sides of the host, each converted
/// to the host's pixels (×1.5 here, as the host builder does for a Mac screen at 150 %).
fn split_mac() -> Layout {
    let host = MachineScreens {
        monitors: vec![mon("W", 0, 0, 3840, 2160, true)],
        offset: (0, 0),
    };
    let mac = MachineScreens {
        monitors: vec![
            mon("M1", 0, 0, 1920, 1080, true),    // external, points
            mon("M2", 1920, 0, 1470, 956, false), // built-in, points
        ],
        offset: (0, 0),
    };
    let mut l = Layout::new(vec![host, mac], LayoutOptions::default());
    // M2 on the left of the host, M1 on the right; sizes ×1.5.
    l.place_monitor(1, 1, Rect::new(-2205, 300, 2205, 1434));
    l.place_monitor(1, 0, Rect::new(3840, 0, 2880, 1620));
    l
}

#[test]
fn remote_screens_split_around_the_host() {
    let l = split_mac();
    // Host right edge → M1 (local x 0), y scaled by 1/1.5.
    let t = l
        .local_edge_transition(HOST, (3838, 900), (3839, 900))
        .unwrap();
    assert_eq!((t.to_machine, t.to_monitor), (1, 0));
    assert_eq!((t.x, t.y), (0, 600));
    // Host left edge → M2, whose local rect starts at x 1920.
    let t = l.local_edge_transition(HOST, (1, 900), (0, 900)).unwrap();
    assert_eq!((t.to_machine, t.to_monitor), (1, 1));
    assert_eq!(t.y, 400); // (900 - 300) / 1.5
    assert!(t.x >= 1920 + 1468 - 1 && t.x <= 1920 + 1469);
    // Moving right on M2 returns to the host, not into M1 (they are apart in the world).
    match l.move_remote_world(1, (t.wx, t.wy), (5, 0)) {
        WorldMove::Transition(b) => assert_eq!(b.to_machine, HOST),
        o => panic!("{o:?}"),
    }
}

#[test]
fn scaled_motion_is_not_lost_to_rounding() {
    let l = split_mac();
    let mut w = (3840 + 300, 300);
    // 300 single-unit steps in world = 200 Mac points.
    for _ in 0..300 {
        match l.move_remote_world(1, w, (1, 0)) {
            WorldMove::Moved { wx, wy, .. } => w = (wx, wy),
            o => panic!("{o:?}"),
        }
    }
    match l.move_remote_world(1, w, (0, 0)) {
        WorldMove::Moved { x, .. } => assert_eq!(x, 400),
        o => panic!("{o:?}"),
    }
}

/// Second screenshot: a laptop under the host's left and centre screens, touching only the
/// centre one. With `cross_gaps` the left screen reaches it too.
#[test]
fn cross_gaps_reaches_screens_that_line_up() {
    let host = MachineScreens {
        monitors: vec![
            mon("C", 0, 0, 3840, 2160, true),
            mon("L", -1920, 400, 1920, 1080, false),
        ],
        offset: (0, 0),
    };
    let laptop = MachineScreens {
        monitors: vec![mon("P", 0, 0, 1920, 1200, true)],
        offset: (-1000, 2160),
    };
    let mut l = Layout::new(vec![host, laptop], LayoutOptions::default());
    // Off: the left screen's bottom edge is a wall.
    assert!(l
        .local_edge_transition(HOST, (-500, 1478), (-500, 1479))
        .is_none());
    l.options.cross_gaps = true;
    let t = l
        .local_edge_transition(HOST, (-500, 1478), (-500, 1479))
        .unwrap();
    assert_eq!((t.to_machine, t.x, t.y), (1, 500, 1));
    // And back up from under the left screen lands on it.
    match l.move_remote(1, (500, 1), (0, -5)) {
        MoveOutcome::Transition(b) => {
            assert_eq!(b.to_machine, HOST);
            assert_eq!(b.to_monitor, 1);
            assert_eq!((b.x, b.y), (-500, 1478));
        }
        o => panic!("{o:?}"),
    }
    // Under the centre screen it still goes to the centre screen.
    match l.move_remote(1, (1500, 1), (0, -5)) {
        MoveOutcome::Transition(b) => assert_eq!(b.to_monitor, 0),
        o => panic!("{o:?}"),
    }
}

#[test]
fn cross_gaps_never_skips_over_a_nearer_own_screen() {
    // Host screens stacked with a gap; a remote below both: from the top screen, the lower
    // host screen is nearer, so the OS keeps the pointer (no jump past it).
    let host = MachineScreens {
        monitors: vec![
            mon("A", 0, 0, 1920, 1080, true),
            mon("B", 0, 1200, 1920, 1080, false),
        ],
        offset: (0, 0),
    };
    let remote = MachineScreens {
        monitors: vec![mon("R", 0, 0, 1920, 1080, true)],
        offset: (0, 2280),
    };
    let mut l = Layout::new(vec![host, remote], LayoutOptions::default());
    l.options.cross_gaps = true;
    assert!(l
        .local_edge_transition(HOST, (500, 1078), (500, 1079))
        .is_none());
    assert!(l
        .local_edge_transition(HOST, (500, 2278), (500, 2279))
        .is_some());
}

#[test]
fn machines_are_numbered_left_to_right_and_jumps_land_on_the_primary_center() {
    let l = desk_and_laptop();
    // The host's left screen starts at x=-1920, the laptop at x=2560.
    assert_eq!(l.order_left_to_right(), vec![HOST, 1]);
    let t = l.jump_target(1).unwrap();
    assert_eq!((t.to_machine, t.x, t.y), (1, 960, 600));
    assert_eq!((t.wx, t.wy), (2560 + 960, 100 + 600));
    assert!(l.jump_target(7).is_none());
}
