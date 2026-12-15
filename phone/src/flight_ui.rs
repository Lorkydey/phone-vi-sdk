// Included in phone_edits. The scene stays mounted for the whole flight.
// Only the label values and visibility of the native indicators change.
fn flight_screen(seq: u32, layout: &crate::layout::Layout) -> RbfDoc {
    use crate::flight::{self, COLS, FRAMES, PLAYER_X, ROWS};
    use crate::layout::Indicator;

    const GOLD: &str = "COLOR_VALUE_WARNING";
    const MINT: &str = "COLOR_VALUE_POSITIVE";
    const BLACK: &str = "COLOR_PURE_BLACK";
    const VIOLET: &str = "COLOR_PURPLE";
    const WIDTH: f64 = 720.;
    const SKY: f64 = flight::WIDTH as f64;
    const LEFT: f64 = (WIDTH - SKY) / 2.;
    const TOP: f64 = 132.;
    const CELL_W: f64 = SKY / 15.;
    const HORIZON: f64 = TOP + flight::HEIGHT as f64;

    let mut theme = layout.theme.clone();
    theme.gap = 0.;
    theme.background = BG_XDARK;
    theme.header = GRAY_XDARK;
    theme.title = PURE_WHITE;

    let at = |x, y, w, h| {
        lp(
            Some(w),
            Some(h),
            "HALIGN_LEFT",
            "VALIGN_TOP",
            Some((x, y, 0., 0.)),
        )
    };
    let label = |name: &str, text: &str, color: &str, size, x, y, w, h| {
        ui_label(
            name,
            text,
            "WIDGET_HEADER_TEXT",
            at(x, y, w, h),
            Some(color),
            Some(size),
            text.starts_with("IFRUIT_ROW_").then(live_hook_text_binding),
            vec![],
            Some("CENTER"),
            true,
        )
    };
    let mut scene = Vec::with_capacity(COLS * ROWS + FRAMES + 110);
    scene.extend([
        label("TXT_Score", "SCORE", MINT, 25, 4., 2., 206., 34.),
        label(
            "TXT_Field0",
            "IFRUIT_ROW_0",
            PURE_WHITE,
            60,
            4.,
            32.,
            206.,
            77.,
        ),
        label("TXT_Best", "BEST", GOLD, 25, 510., 2., 206., 34.),
        label(
            "TXT_Field1",
            "IFRUIT_ROW_1",
            PURE_WHITE,
            51,
            510.,
            36.,
            206.,
            69.,
        ),
        icon_part("RECT_FlightState", GRAY_XDARK, [218., 23., 284., 67.], 32.),
        label(
            "TXT_Field2",
            "IFRUIT_ROW_2",
            PURE_WHITE,
            31,
            218.,
            23.,
            284.,
            67.,
        ),
        icon_part("RECT_North", VIOLET, [LEFT, TOP - 7., SKY, 4.], 2.),
        icon_part("RECT_South", MINT, [LEFT, HORIZON + 4., SKY, 4.], 2.),
    ]);

    // A cutout sun above the skyline. Keep the horizon behind all moving gates.
    scene.extend([
        icon_part("RECT_Sun", GOLD, [421., 248., 128., 128.], 64.),
        icon_part("RECT_Dusk", BG_XDARK, [420., 327., 130., 5.], 0.),
        icon_part("RECT_Dusk2", BG_XDARK, [420., 341., 130., 8.], 0.),
        icon_part("RECT_Dusk3", BG_XDARK, [420., 357., 130., 11.], 0.),
        icon_part("RECT_Dusk4", BG_XDARK, [420., 374., 130., 4.], 0.),
    ]);
    for (i, (x, y, d)) in [
        (46., 268., 4.),
        (103., 181., 5.),
        (155., 343., 4.),
        (242., 244., 6.),
        (288., 272., 3.),
        (317., 181., 5.),
        (411., 336., 3.),
        (455., 220., 4.),
        (642., 184., 5.),
        (677., 290., 4.),
        (587., 392., 4.),
        (84., 434., 3.),
        (369., 459., 4.),
        (283., 558., 3.),
        (468., 512., 5.),
        (635., 601., 3.),
    ]
    .into_iter()
    .enumerate()
    {
        scene.push(icon_part(
            &format!("Star{i}"),
            TEXT_MED,
            [x, y, d, d],
            d / 2.,
        ));
    }
    // Two layers of hand-shaped rooftops, with aerials and scattered lights.
    for (i, h) in [
        69., 140., 98., 41., 86., 64., 115., 186., 92., 56., 123., 79., 159., 109., 60.,
    ]
    .into_iter()
    .enumerate()
    {
        let x = LEFT + i as f64 * CELL_W;
        let roof = HORIZON - h;
        scene.push(icon_part(
            &format!("Roof{i}"),
            GRAY_XDARK,
            [x, roof, CELL_W, h],
            0.,
        ));
        if h > 135. {
            scene.push(icon_part(
                &format!("Cap{i}"),
                GRAY_XDARK,
                [x + 8., roof - 14., 30., 14.],
                0.,
            ));
            scene.push(icon_part(
                &format!("Mast{i}"),
                GRAY_XDARK,
                [x + 21., roof - 45., 4., 31.],
                0.,
            ));
            scene.push(icon_part(
                &format!("Tip{i}"),
                CIVIC_BLUE,
                [x + 20., roof - 49., 6., 6.],
                3.,
            ));
        }
        for j in 0..2 {
            let dx = 8. + ((i + j) % 2) as f64 * 18.;
            let dy = 12. + j as f64 * 21.;
            scene.push(icon_part(
                &format!("Lit{i}_{j}"),
                CIVIC_BLUE,
                [x + dx, roof + dy, 10., 4.],
                0.,
            ));
        }
    }
    for (i, h) in [31., 48., 23., 65., 44., 29., 69., 41., 55., 24.]
        .into_iter()
        .enumerate()
    {
        let x = LEFT + i as f64 * (SKY / 10.);
        scene.push(icon_part(
            &format!("Near{i}"),
            BLACK,
            [x, HORIZON - h, SKY / 10., h],
            0.,
        ));
    }

    // One indicator per gate position. Clip both sides at the phone edges,
    // so the glowing rails enter smoothly instead of popping in fully formed.
    for lane in 0..ROWS {
        let (upper, lower) = flight::opening(lane);
        let (a, b) = (upper as f64, lower as f64);
        for x in 0..COLS {
            let raw = flight::gate_left(x as i32);
            let left = raw.max(0);
            let width = ((raw + flight::GATE_W).min(flight::WIDTH) - left) as f64;
            let mut pieces = vec![
                icon_part("Sky", VIOLET, [0., 0., width, a], 0.),
                icon_part("Sea", MINT, [0., b, width, flight::HEIGHT as f64 - b], 0.),
            ];
            // The gold target disappears as it crosses the pilot, precisely
            // when the simulation samples the bonus. No extra live binding.
            let target = raw + flight::GATE_W / 2;
            if (PLAYER_X + 1..flight::WIDTH).contains(&target) {
                pieces.push(icon_part(
                    "Spark",
                    GOLD,
                    [(target - left) as f64 - 12., (a + b) / 2. - 12., 24., 24.],
                    12.,
                ));
            }
            let mut gate = indicator_panel(
                5 + lane,
                Indicator::Wall(x as u8),
                at(LEFT + left as f64, TOP, width, flight::HEIGHT as f64),
                pieces,
            );
            // Cover the indicator's marker with the upper beacon, keeping
            // the center of the corridor clear of single-pixel artifacts.
            if let Some(lp_node) = find_item_mut(&mut gate, "Name", "TXT_Indicator")
                .and_then(|item| find_child_mut(item, "LayoutParams"))
            {
                *lp_node = at(4., 4., 1., 1.);
            }
            scene.push(gate);
        }
    }

    // A tiny solar skimmer with articulated side fins. Lift sweeps the wings
    // back, raises the nose and extends the jet on the very first tap.
    for frame in 0..FRAMES {
        let boost = frame % 2 == 1;
        let (wing, tip, nose, jet) = if boost {
            (35., 46., 15., 26.)
        } else {
            (11., 1., 26., 11.)
        };
        scene.push(indicator_panel(
            5 + ROWS,
            Indicator::Glider(frame as u8),
            at(
                LEFT + PLAYER_X as f64 - 52.,
                TOP + flight::pilot_y(frame) as f64 - 30.,
                88.,
                60.,
            ),
            vec![
                icon_part("Jet", CIVIC_BLUE, [28. - jet, 27., jet + 5., 7.], 3.),
                icon_part("Fin", GOLD, [22., tip, 22., 13.], 4.),
                icon_part("Wing", GOLD, [33., wing, 24., 15.], 4.),
                icon_part("Hull", GOLD, [27., 19., 46., 22.], 10.),
                icon_part("Nose", GOLD, [56., nose, 27., 17.], 8.),
                icon_part("Canopy", BLACK, [54., nose + 3., 19., 10.], 5.),
                icon_part("Glass", PURE_WHITE, [62., nose + 4., 8., 4.], 2.),
            ],
        ));
    }
    let board = ui_panel(
        "PAN_Flight",
        scene,
        lp_center(Some(WIDTH), Some(932.), None),
        vec![],
        None,
    );
    let controls = ui_stack(
        "SP_Flight",
        vec![
            ui_button(
                CLIENT_ACTIONS[0],
                "IFRUIT_ROW_3",
                452.,
                128.,
                GOLD,
                BLACK,
                39,
                Some(30.),
            ),
            ui_button(
                CLIENT_ACTIONS[1],
                "IFRUIT_ROW_4",
                260.,
                128.,
                GRAY_XDARK,
                PURE_WHITE,
                32,
                Some(30.),
            ),
        ],
        lp_center(Some(WIDTH), Some(128.), None),
        true,
        8.,
        vec![nav_beh(Some(
            "NAV_FLAGS_WRAPPING_X NAV_FLAGS_RESTORE_FOCUS_ON_NAVIGABLE_NAV",
        ))],
    );
    let credit = ui_panel(
        "PAN_FlightTips",
        vec![
            icon_part("Dot", GOLD, [24., 33., 20., 20.], 10.),
            label(
                "TXT_Flow",
                "Chain gold dots for bonus points",
                PURE_WHITE,
                24,
                50.,
                17.,
                405.,
                52.,
            ),
            label(
                "TXT_Credit",
                "by Lorkydey",
                TEXT_MED,
                24,
                487.,
                17.,
                210.,
                52.,
            ),
        ],
        lp_center(Some(WIDTH), Some(90.), None),
        vec![],
        None,
    );
    wrap_app_screen_shell(
        &format!("SCRN_App_Client_{seq}"),
        "Mango Flight",
        vec![board, controls, credit],
        Some(&theme),
    )
}
