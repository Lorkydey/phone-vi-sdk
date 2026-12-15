// The same little shopping bag on the home screen and the catalog cover.
fn shop_icon() -> RbfNode {
    ui_panel(
        "PAN_ShopIcon",
        vec![
            icon_part("RECT_Base", CIVIC_BLUE, [0., 0., 128., 128.], 64.),
            icon_part("RECT_Handle", PURE_WHITE, [44., 22., 40., 52.], 20.),
            icon_part("RECT_Cut", CIVIC_BLUE, [51., 29., 26., 36.], 13.),
            icon_part("RECT_Bag", PURE_WHITE, [26., 44., 76., 59.], 12.),
            icon_part("RECT_V", CIVIC_BLUE, [60., 55., 8., 36.], 4.),
            icon_part("RECT_H", CIVIC_BLUE, [46., 69., 36., 8.], 4.),
        ],
        lp_fill(None),
        vec![],
        None,
    )
}
fn library_icon() -> RbfNode {
    let mut shapes = vec![icon_part(
        "RECT_Base",
        "COLOR_PURPLE",
        [0., 0., 128., 128.],
        64.,
    )];
    for i in 0..4 {
        shapes.push(icon_part(
            &format!("RECT_App{i}"),
            if i == 3 {
                "COLOR_VALUE_WARNING"
            } else {
                PURE_WHITE
            },
            [
                30. + 38. * (i % 2) as f64,
                30. + 38. * (i / 2) as f64,
                30.,
                30.,
            ],
            9.,
        ));
    }
    ui_panel("PAN_LibraryIcon", shapes, lp_fill(None), vec![], None)
}
fn shop_screen(seq: u32, layout: &crate::layout::Layout) -> RbfDoc {
    let at = |x, y, w, h| {
        lp(
            Some(w),
            Some(h),
            "HALIGN_LEFT",
            "VALIGN_TOP",
            Some((x, y, 0., 0.)),
        )
    };
    let label = |i, x, y, w, h, size, color: &str| {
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
    let cover = ui_panel(
        "PAN_Discover",
        vec![
            icon_part("RECT_Paper", GRAY_XDARK, [0., 0., 720., 455.], 38.),
            icon_part("RECT_Stripe", CIVIC_BLUE, [32., 35., 12., 32.], 6.),
            label(0, 62., 26., 610., 52., 27, TEXT_MED),
            ui_panel(
                "PAN_Bag",
                vec![shop_icon()],
                at(32., 108., 128., 128.),
                vec![],
                None,
            ),
            label(1, 192., 99., 492., 82., 49, PURE_WHITE),
            label(2, 194., 182., 485., 53., 30, TEXT_MED),
            label(3, 34., 266., 646., 68., 34, PURE_WHITE),
            icon_part("RECT_Pill", BG_XDARK, [25., 352., 670., 77.], 22.),
            label(4, 51., 366., 618., 52., 28, PURE_WHITE),
        ],
        lp_center(Some(720.), Some(455.), None),
        vec![],
        None,
    );
    let button = |index: usize, w: f64, h: f64, color: &str, size| {
        let event = CLIENT_ACTIONS[index];
        ui_panel(
            &format!("BTN_{event}"),
            vec![
                ui_rect(
                    "RECT_Focus",
                    None,
                    Some("WIDGET_FOCUS_ADORNMENT"),
                    Some(29.),
                    lp_fill(None),
                    Some(focus_binding()),
                ),
                ui_rect(
                    "RECT_Fill",
                    Some(color),
                    None,
                    Some(23.),
                    lp_fill(Some((6., 6., 6., 6.))),
                    None,
                ),
                ui_label(
                    &format!("TXT_Field{}", 5 + index),
                    &format!("IFRUIT_ROW_{}", 5 + index),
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
    let row = |name: &str, items| {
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
        cover,
        row("SP_Add", vec![button(0, 720., 120., CIVIC_BLUE, 38)]),
        row(
            "SP_Browse",
            vec![
                button(1, 356., 105., GRAY_XDARK, 33),
                button(2, 356., 105., GRAY_XDARK, 33),
            ],
        ),
        row(
            "SP_Manage",
            vec![
                button(3, 234., 108., GRAY_XDARK, 29),
                button(4, 236., 108., GRAY_XDARK, 29),
                button(5, 234., 108., GRAY_XDARK, 29),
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
        "App Store",
        rows,
        Some(&layout.theme),
    )
}
