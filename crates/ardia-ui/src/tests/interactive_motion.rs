use ardia_state::{Action, ProfileId};
use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px};

use super::support::{Browser, SteppedClock};

fn with_work_profile(cx: &mut TestAppContext) -> (Browser, ProfileId, ProfileId) {
    let browser = Browser::open(cx);
    let home = browser
        .state()
        .window(browser.window.as_str())
        .expect("window")
        .profile_id
        .clone();
    browser.new_tab(cx, "https://home.test/");
    browser.act(
        cx,
        Action::CreateProfile {
            name: "Work".into(),
            color: Some(ardia_theme::ProfileColor::Green),
            icon: None,
        },
    );
    let work = browser
        .state()
        .profile_order
        .iter()
        .find(|p| **p != home)
        .cloned()
        .expect("the work profile");
    browser.redraw(cx);
    browser.settle_rows(cx);
    (browser, home, work)
}

fn end_input_hold(browser: &Browser, cx: &mut TestAppContext) {
    browser
        .handle
        .update(cx, |_, window, _| window.end_interactive_motion())
        .expect("open");
}

fn holds_interactive_motion(browser: &Browser, cx: &mut TestAppContext) -> bool {
    browser
        .handle
        .update(cx, |_, window, _| window.holds_interactive_motion())
        .expect("open")
}

#[gpui::test]
fn a_profile_switch_from_the_keyboard_slides_on_interactive_frames(cx: &mut TestAppContext) {
    let (browser, _, work) = with_work_profile(cx);
    end_input_hold(&browser, cx);
    browser.act(
        cx,
        Action::SwitchProfile {
            window: browser.window.clone(),
            profile: work,
        },
    );
    browser.redraw(cx);
    assert!(
        holds_interactive_motion(&browser, cx),
        "the profile slide and the sidebar page it follows draw past the power caps"
    );
}

#[gpui::test]
fn a_released_partial_sidebar_swipe_settles_on_interactive_frames(cx: &mut TestAppContext) {
    let (browser, home, _) = with_work_profile(cx);
    let at = browser.bounds(cx, "sidebar").expect("the sidebar").center();
    let mut visual = VisualTestContext::from_window(browser.handle.into(), cx);
    let swipe = |dx: f32, phase, step: u64| gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(px(dx), px(0.))),
        gesture_phase: phase,
        modifiers: Modifiers::none(),
        timestamp: Some(std::time::Duration::from_millis(200 * step)),
        ..gpui::ScrollEvent::default()
    };
    visual.simulate_mouse_move(at, None, Modifiers::none());
    visual.simulate_event(swipe(0.0, gpui::ScrollPhase::Began, 1));
    for step in 2..5 {
        visual.simulate_event(swipe(-20.0, gpui::ScrollPhase::Changed, step));
    }
    visual.simulate_event(swipe(0.0, gpui::ScrollPhase::Ended, 5));
    visual.run_until_parked();
    assert_eq!(
        browser
            .state()
            .window(browser.window.as_str())
            .expect("window")
            .profile_id,
        home,
        "a slow partial swipe springs back to the page it started on"
    );
    let window = browser.window.as_str().to_owned();
    assert!(
        crate::sidebar::pager::with_pager(&window, |pager| pager.animating()),
        "the released swipe springs back"
    );
    end_input_hold(&browser, cx);
    browser.redraw(cx);
    assert!(
        holds_interactive_motion(&browser, cx),
        "the pager's spring after a released swipe draws past the power caps"
    );
}

#[gpui::test]
fn dock_slide_resizes_the_native_page_with_the_card(cx: &mut TestAppContext) {
    use crate::sidebar::motion_clock;
    use ardia_state::model::SidebarSide;
    use std::time::Duration;

    let _clock = SteppedClock::start();
    for side in [SidebarSide::Left, SidebarSide::Right] {
        let browser = Browser::open(cx);
        browser.act(
            cx,
            Action::UpdateSettings {
                patch: ardia_state::settings::SettingsPatch::new().set("sidebarSide", side),
                from_sync: false,
            },
        );
        browser.host.set_native_views(
            browser.active(),
            Some(ardia_engine::NativeViewHandle(
                0x4400_0100 as *mut std::ffi::c_void,
            )),
            None,
        );
        let render = |cx: &mut TestAppContext| {
            browser.redraw(cx);
            browser
                .handle
                .update(cx, |_, window, _| {
                    let scene = window.rendered_scene().flatten_groups();
                    let page = scene.attached_native_views().next().expect("native page");
                    (
                        page.layout_size.width.0,
                        page.bounds
                            .intersect(&page.content_mask.bounds)
                            .size
                            .width
                            .0,
                    )
                })
                .expect("open")
        };
        let toggle = |cx: &mut TestAppContext| {
            browser.act(
                cx,
                Action::ToggleSidebar {
                    window: browser.window.clone(),
                },
            );
        };
        let docked = render(cx);
        assert_eq!(docked.0, docked.1);
        toggle(cx);
        assert_eq!(render(cx), docked);
        let mut last_width = docked.0;
        for _ in 0..3 {
            motion_clock::advance(Duration::from_millis(28));
            let (width, visible) = render(cx);
            assert_eq!(
                width, visible,
                "the undocking page isn't resized with the card"
            );
            assert!(
                width > last_width,
                "the undocking page didn't grow with the card"
            );
            last_width = width;
        }
        let page = browser.bounds(cx, "page").expect("page clip");
        let (covered, exposed) = if side == SidebarSide::Left {
            (page.left() - px(5.0), page.left() + px(5.0))
        } else {
            (page.right() + px(5.0), page.right() - px(5.0))
        };
        assert!(
            cx.hit_test_native_view(browser.handle.into(), point(covered, page.center().y))
                .is_none()
        );
        assert!(
            cx.hit_test_native_view(browser.handle.into(), point(exposed, page.center().y))
                .is_some()
        );
        let corner = if side == SidebarSide::Left {
            page.left() + px(1.0)
        } else {
            page.right() - px(1.0)
        };
        assert!(
            cx.hit_test_native_view(
                browser.handle.into(),
                point(corner, page.bottom() - px(1.0))
            )
            .is_none()
        );
        toggle(cx);
        assert_eq!(render(cx), (last_width, last_width));
        for _ in 0..3 {
            motion_clock::advance(Duration::from_millis(30));
            let (width, visible) = render(cx);
            assert_eq!(
                width, visible,
                "the docking page isn't resized with the card"
            );
            assert!(
                width < last_width,
                "the docking page didn't shrink with the sidebar"
            );
            last_width = width;
        }
        motion_clock::advance(Duration::from_millis(200));
        assert_eq!(render(cx), docked);
        toggle(cx);
        motion_clock::advance(Duration::from_millis(200));
        let expanded = render(cx);
        assert_eq!(expanded.0, expanded.1);
        assert!(expanded.0 > last_width);
        browser
            .handle
            .update(cx, |_, window, _| window.remove_window())
            .expect("open");
    }
}

#[gpui::test]
fn dock_slide_holds_a_slow_page_at_one_width_and_resizes_it_once_at_the_end(
    cx: &mut TestAppContext,
) {
    use super::usage_sharing::{Sharing, sharing_on};
    use crate::sidebar::motion_clock;
    use std::time::Duration;

    let sharing = sharing_on("dock-slide-held-page");
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    browser.host.set_native_views(
        browser.active(),
        Some(ardia_engine::NativeViewHandle(
            0x4400_0200 as *mut std::ffi::c_void,
        )),
        None,
    );
    let render = |cx: &mut TestAppContext| {
        browser.redraw(cx);
        browser
            .handle
            .update(cx, |_, window, _| {
                let scene = window.rendered_scene().flatten_groups();
                let page = scene.attached_native_views().next().expect("native page");
                (
                    page.layout_size.width.0,
                    page.bounds
                        .intersect(&page.content_mask.bounds)
                        .size
                        .width
                        .0,
                )
            })
            .expect("open")
    };
    let slide = |cx: &mut TestAppContext| {
        browser.act(
            cx,
            Action::ToggleSidebar {
                window: browser.window.clone(),
            },
        );
        let mut frames = vec![render(cx)];
        for _ in 0..8 {
            motion_clock::advance(Duration::from_millis(30));
            frames.push(render(cx));
        }
        frames
    };
    let widths = |frames: &[(f32, f32)]| {
        let mut widths: Vec<f32> = frames.iter().map(|frame| frame.0).collect();
        widths.dedup();
        widths
    };

    browser
        .host
        .set_resize_ack_latency(browser.active(), Some(Duration::from_millis(40)));
    let docked = render(cx);
    assert_eq!(docked.0, docked.1);
    let out = slide(cx);
    assert!(
        widths(&out).len() >= 5,
        "a page that lays out fast isn't resized on every frame: {out:?}"
    );
    assert!(
        out.iter().all(|(width, visible)| width == visible),
        "{out:?}"
    );
    let expanded = *out.last().expect("frames");
    assert!(expanded.0 > docked.0);
    let back = slide(cx);
    assert!(
        widths(&back).len() >= 5,
        "a page that lays out fast isn't resized on every frame: {back:?}"
    );
    assert_eq!(*back.last().expect("frames"), docked);
    let counts = sharing.taken();
    assert_eq!(Sharing::count_of(&counts, "sidebar_slides"), 2);
    assert_eq!(
        Sharing::count_of(&counts, "sidebar_slides_held_page_width"),
        0
    );
    let timings = sharing.timings_taken();
    assert_eq!(
        Sharing::count_of(&timings, "sidebar_slide_page_resize_ack_n"),
        2
    );
    assert_eq!(
        Sharing::count_of(&timings, "sidebar_slide_page_resize_ack_max"),
        40
    );

    browser
        .host
        .set_resize_ack_latency(browser.active(), Some(Duration::from_millis(450)));
    let out = slide(cx);
    assert_eq!(
        widths(&out),
        vec![expanded.0],
        "a page that lays out slowly is resized more than once as the sidebar leaves"
    );
    assert!(
        out[..6].iter().all(|(width, visible)| visible < width),
        "the held page isn't clipped to the card: {out:?}"
    );
    assert_eq!(*out.last().expect("frames"), expanded);
    let back = slide(cx);
    assert_eq!(
        widths(&back),
        vec![expanded.0, docked.0],
        "a page that lays out slowly isn't held until the sidebar lands"
    );
    assert!(
        back[..6].iter().all(|(width, _)| *width == expanded.0),
        "{back:?}"
    );
    assert_eq!(*back.last().expect("frames"), docked);
    let counts = sharing.taken();
    assert_eq!(Sharing::count_of(&counts, "sidebar_slides"), 2);
    assert_eq!(
        Sharing::count_of(&counts, "sidebar_slides_held_page_width"),
        2
    );
    let timings = sharing.timings_taken();
    assert_eq!(
        Sharing::count_of(&timings, "sidebar_slide_page_resize_ack_n"),
        2
    );
    assert_eq!(
        Sharing::count_of(&timings, "sidebar_slide_page_resize_ack_max"),
        450
    );
    browser
        .handle
        .update(cx, |_, window, _| window.remove_window())
        .expect("open");
}

#[gpui::test]
fn dock_slide_keeps_a_pending_page_paint_at_the_fixed_edge(cx: &mut TestAppContext) {
    use crate::sidebar::motion_clock;
    use ardia_state::settings::SettingsPatch;
    use std::time::Duration;

    let _clock = SteppedClock::start();
    let sharing = super::usage_sharing::sharing_on("dock-slide-paced-page");
    let display = cx.update(|cx| cx.primary_display().expect("display").id());
    let tick = Duration::from_secs(1) / 120;
    cx.simulate_display_refresh_interval_change(display, Some(tick));
    for (side, address, latency, paced) in [
        ("right", "sidebar", 40, true),
        ("left", "toolbar", 24, true),
        ("right", "toolbar", 450, false),
    ] {
        let browser = Browser::open(cx);
        let visual = VisualTestContext::from_window(browser.handle.into(), cx);
        visual.simulate_resize(gpui::size(px(1492.0), px(929.0)));
        visual.simulate_scale_factor_change(1.5);
        browser.act(
            cx,
            Action::UpdateSettings {
                patch: SettingsPatch::new()
                    .set("sidebarWidth", 230)
                    .set("sidebarSide", side)
                    .set("addressBar", address),
                from_sync: false,
            },
        );
        browser.host.set_native_views(
            browser.active(),
            Some(ardia_engine::NativeViewHandle(
                0x4400_0900 as *mut std::ffi::c_void,
            )),
            None,
        );
        for ms in [latency, 8, latency] {
            browser
                .host
                .set_resize_ack_latency(browser.active(), Some(Duration::from_millis(ms)));
        }
        let toggle = |cx: &mut TestAppContext| {
            browser.act(
                cx,
                Action::ToggleSidebar {
                    window: browser.window.clone(),
                },
            );
        };
        let draw = |cx: &mut TestAppContext| {
            browser.redraw(cx);
            let (width, visible, card) = browser
                .handle
                .update(cx, |_, window, _| {
                    let scene = window.rendered_scene().flatten_groups();
                    let page = scene.attached_native_views().next().expect("native page");
                    let clip = page.bounds.intersect(&page.content_mask.bounds);
                    let card = window.debug_bounds("page").expect("page");
                    assert!(!page.is_transformed());
                    assert_eq!(page.layout_size, page.bounds.size);
                    let fixed_edge = |bounds: gpui::Bounds<gpui::ScaledPixels>| {
                        if side == "right" {
                            bounds.left().0
                        } else {
                            bounds.right().0
                        }
                    };
                    assert!(
                        (fixed_edge(page.bounds) - fixed_edge(clip)).abs() <= 0.51,
                        "a delayed paint would slide away from the stationary edge: {page:?}"
                    );
                    for (edge, expected) in
                        [(clip.left(), card.left()), (clip.right(), card.right())]
                    {
                        assert!(
                            (edge.0 - f32::from(expected) * window.scale_factor()).abs() <= 0.51,
                            "{page:?} {card:?}"
                        );
                    }
                    (page.layout_size.width.0, clip.size.width.0, card)
                })
                .expect("open");
            if width > visible + 20.0 {
                let hit = |x| {
                    cx.hit_test_native_view(browser.handle.into(), point(x, card.center().y))
                        .is_some()
                };
                assert!(!hit(card.left() - px(3.0)) && !hit(card.right() + px(3.0)));
                assert!(hit(card.left() + px(5.0)) && hit(card.right() - px(5.0)));
            }
            (width, visible)
        };
        let docked = draw(cx);
        for expanding in [true, false] {
            toggle(cx);
            let mut frames = vec![draw(cx)];
            for _ in 0..22 {
                motion_clock::advance(tick);
                frames.push(draw(cx));
            }
            let mut widths = frames.iter().map(|frame| frame.0).collect::<Vec<_>>();
            widths.dedup();
            let moving = frames
                .windows(2)
                .filter(|pair| pair[0].1 != pair[1].1)
                .count();
            assert!(moving >= 15 && widths.len() < moving, "{frames:?}");
            for pair in frames.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                assert!(if expanding { a.1 <= b.1 } else { a.1 >= b.1 });
                assert!(
                    if expanding { a.0 <= b.0 } else { a.0 >= b.0 },
                    "{frames:?}"
                );
            }
            if paced {
                assert!((4..=10).contains(&widths.len()), "{widths:?}");
                assert!((frames[19].0 - frames[22].0).abs() < 5.0, "{frames:?}");
            } else {
                assert_eq!(widths.len(), if expanding { 1 } else { 2 });
            }
        }
        assert_eq!(draw(cx), docked);
        assert_eq!(
            sharing.take_one("sidebar_slides_paced_page_width"),
            if paced { 2 } else { 0 }
        );
        toggle(cx);
        motion_clock::advance(tick * 6);
        let turning = draw(cx);
        toggle(cx);
        assert_eq!(draw(cx), turning);
        motion_clock::advance(Duration::from_millis(200));
        assert_eq!(draw(cx), docked);
        let _ = sharing.taken();
        browser
            .handle
            .update(cx, |_, window, _| window.remove_window())
            .expect("open");
    }
}

#[gpui::test]
fn dock_slide_resizes_split_viewports_with_the_card_and_follows_live_window_resize(
    cx: &mut TestAppContext,
) {
    use crate::sidebar::motion_clock;
    use ardia_state::model::Orientation;
    use std::time::Duration;

    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    let first = browser.active();
    let second = browser.new_tab(cx, "https://second.test/");
    for (i, tab) in [first.clone(), second.clone()].into_iter().enumerate() {
        browser.host.set_native_views(
            tab,
            Some(ardia_engine::NativeViewHandle(
                (0x4400_0300 + i * 32) as *mut std::ffi::c_void,
            )),
            None,
        );
    }
    browser.act(
        cx,
        Action::SplitTabs {
            tabs: vec![first, second],
            orientation: Orientation::Horizontal,
        },
    );
    let visual = VisualTestContext::from_window(browser.handle.into(), cx);
    visual.simulate_resize(gpui::size(px(1150.0), px(820.0)));
    visual.simulate_scale_factor_change(1.5);
    let widths = |cx: &mut TestAppContext| {
        browser.redraw(cx);
        let pages = browser
            .handle
            .update(cx, |_, window, _| {
                let scene = window.rendered_scene().flatten_groups();
                scene
                    .attached_native_views()
                    .map(|page| page.layout_size.width.0)
                    .collect::<Vec<_>>()
            })
            .expect("open");
        assert_eq!(pages.len(), 2, "a split pane went missing");
        assert!(
            pages.iter().all(|width| width.is_finite() && *width > 0.0),
            "a split pane lost its width: {pages:?}"
        );
        pages
    };
    let toggle = |cx: &mut TestAppContext| {
        browser.act(
            cx,
            Action::ToggleSidebar {
                window: browser.window.clone(),
            },
        );
    };
    let docked = widths(cx);
    let all =
        |a: &[f32], b: &[f32], f: fn(f32, f32) -> bool| a.iter().zip(b).all(|(x, y)| f(*x, *y));
    toggle(cx);
    motion_clock::advance(Duration::from_millis(55));
    let growing = widths(cx);
    assert!(
        all(&growing, &docked, |x, y| x > y),
        "undocking split panes aren't resized with the card"
    );
    visual.simulate_resize(gpui::size(px(1030.0), px(730.0)));
    let resized = widths(cx);
    assert!(all(&resized, &growing, |x, y| x < y));
    motion_clock::advance(Duration::from_millis(55));
    let later = widths(cx);
    assert!(all(&later, &resized, |x, y| x > y));
    motion_clock::advance(Duration::from_millis(150));
    let expanded = widths(cx);
    motion_clock::advance(Duration::from_millis(50));
    assert_eq!(widths(cx), expanded);
    toggle(cx);
    motion_clock::advance(Duration::from_millis(55));
    let docking = widths(cx);
    assert!(
        all(&docking, &expanded, |x, y| x < y),
        "docking split panes aren't resized with the card"
    );
    motion_clock::advance(Duration::from_millis(200));
    assert!(all(&widths(cx), &docking, |x, y| x < y));
}

#[gpui::test]
fn dock_slide_rechecks_the_hold_when_the_shown_tab_changes_or_the_slide_turns_back(
    cx: &mut TestAppContext,
) {
    use super::usage_sharing::{Sharing, sharing_on};
    use crate::sidebar::motion_clock;
    use std::time::Duration;

    let sharing = sharing_on("dock-slide-held-switch");
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    let fast = browser.active();
    let slow = browser.new_tab(cx, "https://slow-layout.test/");
    for (i, tab) in [fast.clone(), slow.clone()].into_iter().enumerate() {
        browser.host.set_native_views(
            tab,
            Some(ardia_engine::NativeViewHandle(
                (0x4400_0500 + i * 32) as *mut std::ffi::c_void,
            )),
            None,
        );
    }
    browser
        .host
        .set_resize_ack_latency(fast.clone(), Some(Duration::from_millis(40)));
    browser
        .host
        .set_resize_ack_latency(slow.clone(), Some(Duration::from_millis(450)));
    let show = |cx: &mut TestAppContext, tab: &ardia_state::TabId| {
        browser.act(cx, Action::ActivateTab { tab: tab.clone() });
    };
    let width = |cx: &mut TestAppContext| {
        browser.redraw(cx);
        browser
            .handle
            .update(cx, |_, window, _| {
                let scene = window.rendered_scene().flatten_groups();
                scene
                    .attached_native_views()
                    .next()
                    .expect("native page")
                    .layout_size
                    .width
                    .0
            })
            .expect("open")
    };
    let toggle = |cx: &mut TestAppContext| {
        browser.act(
            cx,
            Action::ToggleSidebar {
                window: browser.window.clone(),
            },
        );
    };
    let step = |cx: &mut TestAppContext| {
        motion_clock::advance(Duration::from_millis(30));
        width(cx)
    };

    show(cx, &fast);
    let docked = width(cx);
    toggle(cx);
    motion_clock::advance(Duration::from_millis(400));
    let undocked = width(cx);
    toggle(cx);
    motion_clock::advance(Duration::from_millis(400));
    assert_eq!(width(cx), docked);
    assert!(undocked > docked);
    let _ = sharing.taken();
    let _ = sharing.timings_taken();

    toggle(cx);
    let mut fast_widths = vec![width(cx), step(cx), step(cx)];
    fast_widths.dedup();
    assert_eq!(
        fast_widths.len(),
        3,
        "the fast page isn't resized every frame before the switch: {fast_widths:?}"
    );
    show(cx, &slow);
    let mut after_switch = vec![width(cx)];
    for _ in 0..4 {
        after_switch.push(step(cx));
    }
    assert!(
        after_switch.iter().all(|w| *w == undocked),
        "switching to a slow page mid-slide didn't hold it at the undocked width: {after_switch:?}"
    );
    motion_clock::advance(Duration::from_millis(200));
    assert_eq!(width(cx), undocked);

    toggle(cx);
    let held = [width(cx), step(cx)];
    assert_eq!(
        held,
        [undocked, undocked],
        "the slow page isn't held as the sidebar docks"
    );
    show(cx, &fast);
    let mut after_switch = vec![width(cx)];
    for _ in 0..3 {
        after_switch.push(step(cx));
    }
    assert!(
        after_switch.windows(2).all(|pair| pair[1] < pair[0]),
        "switching to a fast page mid-slide didn't let it resize every frame: {after_switch:?}"
    );
    assert!(after_switch[0] < undocked);
    motion_clock::advance(Duration::from_millis(200));
    assert_eq!(width(cx), docked);

    let counts = sharing.taken();
    assert_eq!(Sharing::count_of(&counts, "sidebar_slides"), 2);
    assert_eq!(
        Sharing::count_of(&counts, "sidebar_slides_held_page_width"),
        2,
        "a slide that turns held mid-way counts once, and so does one held from its start"
    );

    show(cx, &slow);
    assert_eq!(width(cx), docked);
    toggle(cx);
    let mut outgoing = vec![width(cx), step(cx), step(cx)];
    toggle(cx);
    outgoing.push(width(cx));
    for _ in 0..2 {
        outgoing.push(step(cx));
    }
    assert!(
        outgoing.iter().all(|w| *w == undocked),
        "a slide turned back mid-way changed the slow page's width before it landed: {outgoing:?}"
    );
    motion_clock::advance(Duration::from_millis(300));
    assert_eq!(
        width(cx),
        docked,
        "the turned-back slide didn't resize the page once it landed"
    );
    let counts = sharing.taken();
    assert_eq!(Sharing::count_of(&counts, "sidebar_slides"), 2);
    assert_eq!(
        Sharing::count_of(&counts, "sidebar_slides_held_page_width"),
        2
    );

    toggle(cx);
    let mut held_through = vec![width(cx), step(cx)];
    browser
        .host
        .set_resize_ack_latency(slow, Some(Duration::from_millis(20)));
    for _ in 0..4 {
        held_through.push(step(cx));
    }
    assert!(
        held_through.iter().all(|w| *w == undocked),
        "a fast ack for the same page mid-slide released its hold: {held_through:?}"
    );
    motion_clock::advance(Duration::from_millis(200));
    assert_eq!(width(cx), undocked);
    toggle(cx);
    let next_slide = [width(cx), step(cx), step(cx)];
    assert!(
        next_slide[1] < next_slide[0] && next_slide[2] < next_slide[1],
        "the next slide didn't use the page's new fast ack: {next_slide:?}"
    );
    motion_clock::advance(Duration::from_millis(300));
    assert_eq!(width(cx), docked);
    let counts = sharing.taken();
    assert_eq!(Sharing::count_of(&counts, "sidebar_slides"), 2);
    assert_eq!(
        Sharing::count_of(&counts, "sidebar_slides_held_page_width"),
        1
    );
    browser
        .handle
        .update(cx, |_, window, _| window.remove_window())
        .expect("open");
}

#[gpui::test]
fn dock_slide_holds_slow_split_panes_at_their_undocked_widths(cx: &mut TestAppContext) {
    use crate::sidebar::motion_clock;
    use ardia_state::model::Orientation;
    use std::time::Duration;

    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    let first = browser.active();
    let second = browser.new_tab(cx, "https://second-slow.test/");
    for (i, tab) in [first.clone(), second.clone()].into_iter().enumerate() {
        browser.host.set_native_views(
            tab,
            Some(ardia_engine::NativeViewHandle(
                (0x4400_0700 + i * 32) as *mut std::ffi::c_void,
            )),
            None,
        );
    }
    browser
        .host
        .set_resize_ack_latency(first.clone(), Some(Duration::from_millis(30)));
    browser
        .host
        .set_resize_ack_latency(second.clone(), Some(Duration::from_millis(600)));
    browser.act(
        cx,
        Action::SplitTabs {
            tabs: vec![first, second],
            orientation: Orientation::Horizontal,
        },
    );
    let widths = |cx: &mut TestAppContext| {
        browser.redraw(cx);
        let pages = browser
            .handle
            .update(cx, |_, window, _| {
                let scene = window.rendered_scene().flatten_groups();
                scene
                    .attached_native_views()
                    .map(|page| page.layout_size.width.0)
                    .collect::<Vec<_>>()
            })
            .expect("open");
        assert_eq!(pages.len(), 2, "a split pane went missing");
        assert!(
            pages.iter().all(|width| width.is_finite() && *width > 0.0),
            "a split pane lost its width: {pages:?}"
        );
        pages
    };
    let toggle = |cx: &mut TestAppContext| {
        browser.act(
            cx,
            Action::ToggleSidebar {
                window: browser.window.clone(),
            },
        );
    };
    let docked = widths(cx);
    toggle(cx);
    motion_clock::advance(Duration::from_millis(400));
    let undocked = widths(cx);
    assert!(undocked.iter().zip(&docked).all(|(u, d)| u > d));
    toggle(cx);
    motion_clock::advance(Duration::from_millis(400));
    assert_eq!(widths(cx), docked);

    toggle(cx);
    let mut frames = vec![widths(cx)];
    for _ in 0..5 {
        motion_clock::advance(Duration::from_millis(30));
        frames.push(widths(cx));
    }
    assert!(
        frames.iter().all(|panes| *panes == undocked),
        "split panes with a slow page aren't held at their undocked widths: {frames:?}"
    );
    motion_clock::advance(Duration::from_millis(100));
    assert_eq!(widths(cx), undocked);

    toggle(cx);
    let mut frames = vec![widths(cx)];
    for _ in 0..5 {
        motion_clock::advance(Duration::from_millis(30));
        frames.push(widths(cx));
    }
    assert!(
        frames.iter().all(|panes| *panes == undocked),
        "split panes with a slow page resized before the sidebar landed: {frames:?}"
    );
    motion_clock::advance(Duration::from_millis(100));
    assert_eq!(widths(cx), docked);
}

#[gpui::test]
fn both_sidebars_follow_the_dia_rise_in_each_direction_and_turn_back_mid_slide(
    cx: &mut TestAppContext,
) {
    use crate::sidebar::motion_clock;
    use ardia_state::model::EffectiveLayout;
    use ardia_state::settings::SettingsPatch;
    use std::time::Duration;

    let _clock = SteppedClock::start();
    let display = cx.update(|cx| cx.primary_display().expect("display").id());
    let tick = Duration::from_secs(1) / 120;
    cx.simulate_display_refresh_interval_change(display, Some(tick));
    let layouts = [
        (
            "addressBar",
            serde_json::json!("sidebar"),
            EffectiveLayout::ArcSidebar,
        ),
        (
            "minimalismMode",
            serde_json::json!(true),
            EffectiveLayout::ArcSidebar,
        ),
        (
            "addressBar",
            serde_json::json!("toolbar"),
            EffectiveLayout::Sidebar,
        ),
    ];
    for (key, value, layout) in layouts {
        let browser = Browser::open(cx);
        browser.act(
            cx,
            Action::UpdateSettings {
                patch: SettingsPatch::new().set(key, value),
                from_sync: false,
            },
        );
        assert_eq!(
            browser.state().effective_layout(browser.window.as_str()),
            layout
        );
        browser.host.set_native_views(
            browser.active(),
            Some(ardia_engine::NativeViewHandle(
                0x4400_0500 as *mut std::ffi::c_void,
            )),
            None,
        );
        let width = |cx: &mut TestAppContext| {
            browser.redraw(cx);
            browser
                .handle
                .update(cx, |_, window, _| {
                    let scene = window.rendered_scene().flatten_groups();
                    let page = scene.attached_native_views().next().expect("native page");
                    page.layout_size.width.0
                })
                .expect("open")
        };
        let toggle = |cx: &mut TestAppContext| {
            browser.act(
                cx,
                Action::ToggleSidebar {
                    window: browser.window.clone(),
                },
            );
        };
        let at = |cx: &mut TestAppContext, ms: u64| {
            let mut remaining = Duration::from_millis(ms);
            while remaining > tick {
                motion_clock::advance(tick);
                width(cx);
                remaining -= tick;
            }
            motion_clock::advance(remaining);
            width(cx)
        };
        let docked = width(cx);
        toggle(cx);
        motion_clock::advance(Duration::from_millis(400));
        let hidden = width(cx);
        assert!(hidden > docked, "{layout:?}: hiding didn't widen the page");
        toggle(cx);
        motion_clock::advance(Duration::from_millis(400));
        assert_eq!(
            width(cx),
            docked,
            "{layout:?}: the sidebar didn't come back"
        );

        toggle(cx);
        for (start, end) in [(docked, hidden), (hidden, docked)] {
            for (dt, expected) in [(17, 0.09), (33, 0.49), (50, 0.90), (70, 1.0)] {
                let progress = (at(cx, dt) - start) / (end - start);
                assert!(
                    (progress - expected).abs() < 0.016,
                    "{layout:?}: {progress} vs {expected}"
                );
            }
            assert_eq!(width(cx), end);
            toggle(cx);
        }
        for (start, end) in [(docked, hidden), (hidden, docked)] {
            let before = at(cx, 17);
            motion_clock::advance(Duration::from_millis(33));
            let after = width(cx);
            let step = (after - before) / (end - start);
            assert!(
                (0.07..0.14).contains(&step),
                "{layout:?}: missed refresh jumped {step}"
            );
            let mut last = after;
            for _ in 0..15 {
                motion_clock::advance(Duration::from_millis(8));
                let next = width(cx);
                let step = (next - last) / (end - start);
                assert!(
                    (0.0..0.14).contains(&step),
                    "{layout:?}: recovery jumped {step}"
                );
                last = next;
            }
            assert_eq!(last, end);
            toggle(cx);
        }
        let turned_at = at(cx, 30);
        assert!(
            turned_at > docked && turned_at < hidden,
            "{layout:?}: {turned_at}"
        );
        toggle(cx);
        assert_eq!(
            width(cx),
            turned_at,
            "{layout:?}: turning back mid-slide jumped"
        );
        let returning = at(cx, 20);
        assert!(
            returning >= docked && returning < turned_at,
            "{layout:?}: turning back didn't head straight home: {returning}"
        );
        assert_eq!(
            at(cx, 80),
            docked,
            "{layout:?}: turning back overran its slide"
        );
        browser
            .handle
            .update(cx, |_, window, _| window.remove_window())
            .expect("open");
    }
}
