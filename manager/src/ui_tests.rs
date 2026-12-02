//! Headless checks of the real renderer; channels have no worker or real Stack.
use super::*;
type Bounds = Vec<(&'static str, egui::Rect, egui::Rect)>;
pub fn capture(ui: &egui::Ui, name: &'static str, used: egui::Rect, allowed: egui::Rect) {
    ui.ctx().data_mut(|d| {
        let mut bounds = d
            .get_temp::<Bounds>(egui::Id::new("layout-evidence"))
            .unwrap_or_default();
        bounds.push((name, used, allowed));
        d.insert_temp(egui::Id::new("layout-evidence"), bounds);
    });
}
fn desktop(root: &std::path::Path) -> Desktop {
    let (tx, _work) = mpsc::channel();
    let (_send, rx) = mpsc::channel();
    Desktop {
        tx,
        rx,
        state: Snapshot {
            root: root.display().to_string(),
            databases: vec!["sandbox_1234567890123".into(); 50],
            versions: "PHP: 8.5.12\nMariaDB: 11.8.9\nCaddy: 2.11.9\nphpMyAdmin: 5.2.3".into(),
            updates: "Cached component update report with a deliberately long explanation. "
                .repeat(10),
            log: "Generated diagnostic line\n".repeat(200),
            message: "Generated recovery notice with a deliberately long diagnostic explanation. "
                .repeat(10),
            ..Default::default()
        },
        busy: false,
        sql: "/disposable/a very long directory/fixture.sql".repeat(4),
        backup: "/disposable/backup/".repeat(12),
        webroot: "/disposable/project/public/".repeat(8),
        selected: format!("sandbox_{}", "long_name".repeat(6)),
        tab: 0,
        credentials: false,
        close_pending: false,
        sidebar_collapsed: false,
    }
}
#[test]
fn compact_screens_fit_default_and_minimum_windows() {
    let root = std::env::temp_dir().join(format!("dammp-ui-{}", std::process::id()));
    std::fs::create_dir_all(root.join("config")).unwrap();
    core::write_private(
        &root.join("config/credentials.json"),
        r#"{"admin_password":"GENERATED-UI-TEST-ONLY-0123456789"}"#,
    )
    .unwrap();
    let mut cases = 0;
    for width in [900.0, 860.0] {
        let ctx = egui::Context::default();
        ui::configure(&ctx);
        for collapsed in [false, true] {
            for tab in 0..5 {
                for state in 0..6 {
                    for revealed in [false, true] {
                        let mut app = desktop(&root);
                        app.tab = tab;
                        app.sidebar_collapsed = collapsed;
                        app.credentials = revealed;
                        app.busy = state == 3;
                        app.state.status = match state {
                            0 => [false; 3],
                            4 => [false, true, true],
                            5 => [true, false, true],
                            _ => [true; 3],
                        };
                        app.state.health = std::array::from_fn(|_| {
                            health::Health::new(
                                match state {
                                    0 => health::State::Stopped,
                                    1 => health::State::Ready,
                                    2 => health::State::Degraded,
                                    _ => health::State::Starting,
                                },
                                "Generated test health",
                            )
                        });
                        let mut output = egui::FullOutput::default();
                        for _ in 0..3 {
                            ctx.data_mut(|d| {
                                d.insert_temp(egui::Id::new("layout-evidence"), Bounds::new())
                            });
                            output = ctx.run_ui(
                                egui::RawInput {
                                    screen_rect: Some(egui::Rect::from_min_size(
                                        egui::Pos2::ZERO,
                                        egui::vec2(width, 460.0),
                                    )),
                                    ..Default::default()
                                },
                                |ui| app.render(ui),
                            );
                            // Headless geometry checks have no GPU texture consumer.
                            output.textures_delta.clear();
                        }
                        let bounds = ctx
                            .data_mut(|d| d.get_temp::<Bounds>(egui::Id::new("layout-evidence")))
                            .unwrap();
                        assert_eq!(bounds.len(), 3);
                        for (part, used, allowed) in bounds {
                            assert!(allowed.expand(1.0).contains_rect(used),"{part} overflow: width={width}, collapsed={collapsed}, tab={tab}, state={state}, revealed={revealed}: {used:?} outside {allowed:?}");
                        }
                        let text: Vec<_> = output
                            .shapes
                            .iter()
                            .filter_map(|s| {
                                if let egui::epaint::Shape::Text(t) = &s.shape {
                                    Some(t.galley.text().to_owned())
                                } else {
                                    None
                                }
                            })
                            .collect();
                        let expected = match tab {
                            0 => "SERVICE",
                            1 => "Import SQL",
                            2 => "Save site",
                            3 => "Requests",
                            _ => "Reveal password",
                        };
                        assert!(
                            text.iter().any(|s| s.contains(expected)),
                            "Missing {expected}"
                        );
                        if tab == 4 && revealed {
                            assert!(
                                text.iter().any(|s| s.contains("GENERATED-UI-TEST-ONLY")),
                                "Revealed credential was not rendered"
                            );
                        }
                        cases += 1;
                    }
                }
            }
        }
    }
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(cases, 240);
    println!("PASS: {cases} real-renderer compact layout cases");
}

fn frame(
    app: &mut Desktop,
    ctx: &egui::Context,
    height: f32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("layout-evidence"), Bounds::new()));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(860.0, height),
            )),
            events,
            ..Default::default()
        },
        |ui| app.render(ui),
    );
    output.textures_delta.clear();
    output
}
fn click_text(app: &mut Desktop, ctx: &egui::Context, label: &str) {
    let mut output = frame(app, ctx, 460.0, vec![]);
    for _ in 0..2 {
        output = frame(app, ctx, 460.0, vec![]);
    }
    let position = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.size() / 2.0)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing clickable {label}"));
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            460.0,
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
}
#[test]
fn sidebar_navigation_and_password_toggle_respond_to_clicks() {
    let ctx = egui::Context::default();
    ui::configure(&ctx);
    let mut app = desktop(std::path::Path::new("/disposable-ui-test-no-runtime"));
    click_text(&mut app, &ctx, "☰");
    assert!(app.sidebar_collapsed);
    click_text(&mut app, &ctx, "05");
    assert_eq!(app.tab, 4);
    click_text(&mut app, &ctx, "Reveal password");
    assert!(app.credentials);
    click_text(&mut app, &ctx, "Reveal password");
    assert!(!app.credentials);
    click_text(&mut app, &ctx, "02");
    assert_eq!(app.tab, 1);
    click_text(&mut app, &ctx, "☰");
    assert!(!app.sidebar_collapsed);
}
#[test]
fn geometry_guard_detects_a_clipped_window() {
    let ctx = egui::Context::default();
    ui::configure(&ctx);
    let mut app = desktop(std::path::Path::new("/disposable-ui-test-no-runtime"));
    app.tab = 1;
    for _ in 0..3 {
        frame(&mut app, &ctx, 200.0, vec![]);
    }
    let bounds = ctx
        .data_mut(|d| d.get_temp::<Bounds>(egui::Id::new("layout-evidence")))
        .unwrap();
    assert!(
        bounds
            .iter()
            .any(|(_, used, allowed)| !allowed.expand(1.0).contains_rect(*used)),
        "Guard failed to detect clipped controls"
    );
}
