// Native shapes only. The speech bubble and sunset glider share a 128-unit disc.
fn sdk_icon(game: bool) -> RbfNode {
    let mut shapes = vec![icon_part(
        "RECT_Base",
        if game { "COLOR_PURPLE" } else { CIVIC_BLUE },
        [0., 0., 128., 128.],
        64.,
    )];
    if game {
        shapes.extend([
            icon_part("RECT_Sun", "COLOR_VALUE_WARNING", [60., 18., 48., 48.], 24.),
            icon_part("RECT_Cloud", PURE_WHITE, [16., 50., 32., 6.], 3.),
            icon_part("RECT_Fin", PURE_WHITE, [28., 61., 13., 20.], 5.),
            icon_part("RECT_Wing", PURE_WHITE, [26., 71., 76., 12.], 6.),
            icon_part("RECT_Tail", PURE_WHITE, [46., 78., 29., 10.], 5.),
            icon_part("RECT_Tip", PURE_WHITE, [43., 85., 17., 10.], 5.),
            icon_part("RECT_Stream", PURE_WHITE, [16., 93., 19., 5.], 2.),
        ]);
    } else {
        shapes.extend([
            icon_part("RECT_Bubble", PURE_WHITE, [20., 28., 88., 62.], 23.),
            icon_part("RECT_Tail", PURE_WHITE, [36., 72., 16., 30.], 6.),
            icon_part("RECT_DotA", CIVIC_BLUE, [36., 53., 12., 12.], 6.),
            icon_part("RECT_DotB", CIVIC_BLUE, [58., 53., 12., 12.], 6.),
            icon_part("RECT_DotC", CIVIC_BLUE, [80., 53., 12., 12.], 6.),
        ]);
    }
    ui_panel(
        if game {
            "PAN_FlightIcon"
        } else {
            "PAN_SDKIcon"
        },
        shapes,
        lp_fill(None),
        vec![],
        None,
    )
}

fn studio_screen(seq: u32, layout: &crate::layout::Layout) -> RbfDoc {
    let theme = &layout.theme;
    let at = |x, y, w, h| {
        lp(
            Some(w),
            Some(h),
            "HALIGN_LEFT",
            "VALIGN_TOP",
            Some((x, y, 0., 0.)),
        )
    };
    let field = |i, x, y, w, h, size, color: &str| {
        ui_label(
            &format!("TXT_Field{i}"),
            &format!("IFRUIT_ROW_{i}"),
            "WIDGET_HEADER_TEXT",
            at(x, y, w, h),
            Some(color),
            Some(size),
            Some(live_hook_text_binding()),
            vec![marquee_beh()],
            Some("LEFT"),
            false,
        )
    };
    let mut layers = vec![
        icon_part("RECT_Card", GRAY_XDARK, [0., 0., 720., 488.], 36.),
        icon_part("RECT_Avatar", CIVIC_BLUE, [32., 36., 104., 104.], 52.),
        icon_part("RECT_Head", PURE_WHITE, [67., 56., 34., 34.], 17.),
        icon_part("RECT_Shoulder", PURE_WHITE, [54., 96., 60., 24.], 12.),
        field(0, 164., 38., 528., 40., 26, TEXT_MED),
        field(1, 162., 78., 518., 74., 49, PURE_WHITE),
        icon_part("RECT_Message", BG_XDARK, [26., 173., 668., 285.], 24.),
        icon_part("RECT_Rule", CIVIC_BLUE, [48., 204., 6., 220.], 3.),
        indicator_panel(
            14,
            crate::layout::Indicator::Power(true),
            at(108., 107., 32., 32.),
            vec![
                icon_part(
                    "RECT_Ringing",
                    "COLOR_VALUE_POSITIVE",
                    [0., 0., 32., 32.],
                    16.,
                ),
                icon_part("RECT_Center", PURE_WHITE, [10., 10., 12., 12.], 6.),
            ],
        ),
    ];
    for line in 0..4 {
        layers.push(field(
            2 + line,
            76.,
            201. + line as f64 * 55.,
            584.,
            52.,
            32,
            PURE_WHITE,
        ));
    }
    let button = |index: usize, w: f64, h: f64, color: &str, size| {
        let event = CLIENT_ACTIONS[index];
        ui_panel(
            &format!("BTN_{event}"),
            vec![
                ui_rect(
                    "RECT_Focus",
                    None,
                    Some("WIDGET_FOCUS_ADORNMENT"),
                    Some(26.),
                    lp_fill(None),
                    Some(focus_binding()),
                ),
                ui_rect(
                    "RECT_Body",
                    Some(color),
                    None,
                    Some(19.),
                    lp_fill(Some((7., 7., 7., 7.))),
                    None,
                ),
                ui_label(
                    &format!("TXT_Field{}", index + 6),
                    &format!("IFRUIT_ROW_{}", index + 6),
                    "WIDGET_HEADER_TEXT",
                    lp_center(Some(w - 36.), None, None),
                    Some(PURE_WHITE),
                    Some(size),
                    Some(live_hook_text_binding()),
                    vec![],
                    Some("CENTER"),
                    true,
                ),
            ],
            lp_center(Some(w), Some(h), None),
            vec![focusable_beh(), selectable_beh(event)],
            None,
        )
    };
    let group = |name: &str, items| {
        ui_stack(
            name,
            items,
            lp_center(Some(720.), None, None),
            true,
            8.,
            vec![nav_beh(Some(
                "NAV_FLAGS_WRAPPING_X NAV_FLAGS_RESTORE_FOCUS_ON_NAVIGABLE_NAV",
            ))],
        )
    };
    let rows = vec![
        ui_panel(
            "PAN_PhoneSDK",
            layers,
            lp_center(Some(720.), Some(488.), None),
            vec![],
            None,
        ),
        group("SP_Preview", vec![button(0, 720., 106., CIVIC_BLUE, 35)]),
        group(
            "SP_People",
            vec![
                button(1, 356., 96., GRAY_XDARK, 31),
                button(2, 356., 96., GRAY_XDARK, 31),
            ],
        ),
        group(
            "SP_Send",
            vec![
                button(3, 234., 128., GRAY_XDARK, 34),
                button(4, 236., 128., GRAY_XDARK, 34),
                button(5, 234., 128., GRAY_XDARK, 31),
            ],
        ),
        group(
            "SP_More",
            vec![
                button(6, 356., 94., GRAY_XDARK, 30),
                button(7, 356., 94., GRAY_XDARK, 30),
            ],
        ),
        ui_label(
            "TXT_Credit",
            "by Lorkydey",
            "WIDGET_SUBHEADER_TEXT",
            lp_center(Some(710.), Some(50.), None),
            Some(TEXT_MED),
            Some(25),
            None,
            vec![],
            Some("CENTER"),
            false,
        ),
    ];
    wrap_app_screen_shell(
        &format!("SCRN_App_Client_{seq}"),
        "PhoneSDK",
        rows,
        Some(theme),
    )
}
